//! The signed-in user's public profile. This path reads only the Contacts
//! query service, independently of private cards or app permissions.
use super::{announce, mine, moderation, people};
use psibase::AccountNumber;
use psibase_client_plugin::{self as pcp, envelope, host, method, Error, Remote, Result};
use std::{cell::RefCell, collections::VecDeque};

const MAX_PICTURE: usize = 100 * 1024;
const LIFETIME_MS: u64 = 15 * 60 * 1000;

#[derive(Clone, PartialEq, Eq)]
struct Snapshot {
    user: String,
    found: bool,
    display_name: String,
    bio: String,
    picture: String,
    photo_block: u32,
    provider: String,
}

struct Edit {
    token: String,
    at: u64,
    original: Snapshot,
}

#[derive(Default)]
struct State {
    edits: VecDeque<Edit>,
    published: Option<(Snapshot, u32)>,
    pending: bool,
    revision: u64,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::default());
}

pub(crate) fn reset() {
    STATE.with(|state| {
        let mut state = state.borrow_mut();
        *state = State {
            revision: state.revision.wrapping_add(1),
            ..State::default()
        };
    });
}

/// Live reads of My card should immediately reflect an applied transaction.
pub(crate) fn seen(account: &str) -> Option<people::Seen> {
    STATE.with(|state| {
        let state = state.borrow();
        let (public, block) = state.published.as_ref()?;
        (public.user == account).then(|| people::Seen {
            display_name: public.display_name.clone(),
            bio: public.bio.clone(),
            picture: public.picture.clone(),
            picture_block: if public.photo_block > 0 {
                public.photo_block
            } else {
                *block
            },
        })
    })
}

/// The service's subscription has newer data. The subscriber will notify
/// watchers after it folds in the update. Do not race an older reply.
pub(crate) fn forget(account: &str, block: u32) {
    STATE.with(|state| {
        let mut state = state.borrow_mut();
        if state
            .published
            .as_ref()
            .is_some_and(|(row, at)| row.user == account && (block > *at || *at == 0))
        {
            state.published = None;
            state.edits.clear();
            state.revision = state.revision.wrapping_add(1);
        }
    });
}

fn confirmed(public: Snapshot, block: u32) {
    STATE.with(|state| {
        let mut state = state.borrow_mut();
        state.published = Some((public, block));
        state.edits.clear();
        state.revision = state.revision.wrapping_add(1);
    });
    announce();
}

fn check_owner(account: &str) -> Result<AccountNumber> {
    if host::sender() != envelope::view_address(&host::service()) || mine()? != account {
        return Err(Error::new("Open My card for the signed-in account."));
    }
    AccountNumber::from_exact(account)
        .ok()
        .filter(|n| n.value != 0)
        .ok_or_else(|| Error::new("Invalid profile account."))
}

fn stale() -> Error {
    Error::new("The public profile changed or this edit expired. Reopen the editor and try again.")
}

fn incomplete() -> Error {
    Error::new(
        "Contacts could not load the complete public profile. Reopen the editor to try again.",
    )
}

fn validate_owner(user: &str) -> Result<u64> {
    check_owner(user)?;
    STATE.with(|state| {
        let state = state.borrow();
        if state.pending {
            return Err(Error::new(
                "A profile change is still awaiting confirmation.",
            ));
        }
        Ok(state.revision)
    })
}

async fn snapshot(user: &str) -> Result<(Snapshot, u32)> {
    let revision = validate_owner(user)?;
    let account = check_owner(user)?;
    let query = format!(
        r#"query {{ p0: profile(account: "{account}") {{ displayName bio }} a0: avatar(account: "{account}") b0: photoBlock(account: "{account}") v0: provider(account: "{account}") }}"#
    );
    let (bytes, block) = match host::read(query.clone()).await {
        Ok(read) => (read.body, read.block.map_or(0, |stamp| stamp.number)),
        Err(_) => (host::query(query).await?.into_bytes(), 0),
    };
    if validate_owner(user)? != revision {
        return Err(stale());
    }
    let answer: serde_json::Value = serde_json::from_slice(&bytes).map_err(|_| incomplete())?;
    if answer.get("errors").is_some_and(|errors| {
        !errors.is_null() && !errors.as_array().is_some_and(|errors| errors.is_empty())
    }) {
        return Err(incomplete());
    }
    let data = answer.get("data").ok_or_else(incomplete)?;
    // A profile is absent only when p0 is explicitly null. Never treat a
    // partial or failed read as permission to overwrite the account's words.
    let profile = data.get("p0").ok_or_else(incomplete)?;
    let (display_name, bio) = if profile.is_null() {
        ("", "")
    } else {
        (
            profile["displayName"].as_str().ok_or_else(incomplete)?,
            profile["bio"].as_str().ok_or_else(incomplete)?,
        )
    };
    let picture = data["a0"].as_str().ok_or_else(incomplete)?;
    let provider = data["v0"].as_str().ok_or_else(incomplete)?;
    if profiles_core::words_refused(display_name, bio).is_some()
        || (!picture.is_empty() && picture != format!("/avatar/{account}"))
        || provider.len() > profiles_core::MAX_PROVIDER
    {
        return Err(incomplete());
    }
    let result = Snapshot {
        user: user.into(),
        found: !profile.is_null(),
        display_name: display_name.into(),
        bio: bio.into(),
        picture: picture.into(),
        photo_block: data["b0"].as_u64().unwrap_or_default() as u32,
        provider: provider.into(),
    };
    if STATE.with(|state| {
        state
            .borrow()
            .published
            .as_ref()
            .is_some_and(|(known, at)| known.user == user && block != 0 && block < *at)
    }) {
        return Err(stale());
    }
    Ok((result, block))
}

/// The host owns the picker and grants only the selected file handle.
/// Reads never publish. The editor must still explicitly submit the draft.
pub async fn choose(account: &str) -> Result<Vec<u8>> {
    let revision = validate_owner(account)?;
    let chain = host::chain();
    let current = || -> Result<()> {
        if host::chain() != chain || validate_owner(account)? != revision {
            return Err(stale());
        }
        Ok(())
    };
    let selected = host::pick_files(host::PickOptions {
        title: "Choose a public profile photo (JPEG, up to 100 KiB)".into(),
        multiple: false,
        files: true,
        folders: false,
    })
    .await?;
    current()?;
    let Some(file) = selected.into_iter().next() else {
        return Ok(Vec::new());
    };
    let bad_photo = || Error::new("Choose a JPEG of at most 100 KiB.");
    if !(5..=MAX_PICTURE as u64).contains(&file.size) {
        return Err(bad_photo());
    }
    let mut image = Vec::with_capacity(file.size as usize);
    while image.len() < file.size as usize {
        let length = (file.size as u32 - image.len() as u32).min(host::MAX_READ);
        let bytes = host::read_file(file.handle, image.len() as u64, length).await?;
        current()?;
        if bytes.is_empty() || bytes.len() > length as usize {
            return Err(Error::new("Could not read the entire photo."));
        }
        image.extend_from_slice(&bytes);
    }
    if !image.starts_with(&[255, 216, 255]) || !image.ends_with(&[255, 217]) {
        return Err(bad_photo());
    }
    Ok(image)
}

pub async fn open(request: Vec<u8>) -> Result<Vec<u8>> {
    if request.is_empty() || request.len() > 64 {
        return Err(Error::new("Invalid profile account."));
    }
    let user = psio::from_pssz::<String>(&request)?;
    let (original, block) = snapshot(&user).await?;
    let version = if original.photo_block > 0 {
        original.photo_block
    } else {
        block
    };
    let picture = if original.picture.is_empty() || version == 0 {
        original.picture.clone()
    } else {
        format!("{}?v={version}", original.picture)
    };
    let token = new_id()?;
    let response = psio::to_pssz(&(
        original.display_name.clone(),
        original.bio.clone(),
        picture,
        token.clone(),
        original.provider.clone(),
    ));
    STATE.with(|state| {
        let mut state = state.borrow_mut();
        if state.edits.len() >= 8 {
            state.edits.pop_front();
        }
        state.published = Some((original.clone(), block));
        state.edits.push_back(Edit {
            token,
            at: pcp::now_ms(),
            original,
        });
    });
    announce();
    Ok(response)
}

fn matches(token: &str, user: &str, actual: Option<&Snapshot>) -> bool {
    STATE.with(|state| {
        state.borrow().edits.iter().any(|edit| {
            edit.token == token
                && edit.original.user == user
                && pcp::now_ms().saturating_sub(edit.at) < LIFETIME_MS
                && actual.is_none_or(|current| *current == edit.original)
        })
    })
}

struct Pending;
impl Drop for Pending {
    fn drop(&mut self) {
        STATE.with(|state| state.borrow_mut().pending = false);
    }
}

async fn check_image(bytes: &[u8]) -> Result<()> {
    let refused = || Error::new("Veil could not check this image. The image was not sent.");
    let verdict = Remote::new("veil")
        .call_raw("check", bytes.to_vec())
        .await
        .map_err(|_| refused())?;
    match verdict.as_slice() {
        [1] => Ok(()),
        [0] => Err(Error::new(
            "Veil blocked this image. Choose a different image.",
        )),
        _ => Err(refused()),
    }
}

pub async fn save(
    user: String,
    change_words: bool,
    display_name: String,
    bio: String,
    picture: u8,
    image: Vec<u8>,
    token: String,
    change_provider: bool,
    provider: String,
) -> Result<String> {
    let revision = validate_owner(&user)?;
    if token.len() != 32 || !matches(&token, &user, None) {
        return Err(stale());
    }
    if !change_words && !change_provider && picture == 0 {
        return Err(Error::new("No public profile changes selected."));
    }
    if !change_words && (!display_name.is_empty() || !bio.is_empty()) {
        return Err(Error::new("Unchanged profile text must be omitted."));
    }
    if let Some(why) = profiles_core::words_refused(&display_name, &bio) {
        return Err(Error::new(why));
    }
    if !provider.is_empty() && (!change_provider || !valid_provider(&provider)) {
        return Err(Error::new(
            "Use a provider origin such as https://node.example or clear the provider.",
        ));
    }
    match picture {
        0 | 2 if image.is_empty() => {}
        1 if image.len() <= MAX_PICTURE && image.starts_with(&[255, 216, 255]) => {}
        _ => return Err(Error::new("Select a JPEG of at most 100 KiB.")),
    }
    if change_words {
        moderation::before("profile", &format!("{display_name}\n{bio}")).await?;
    }
    if picture == 1 {
        check_image(&image).await?;
    }
    // Recheck identity, permissions and the current public values after
    // all asynchronous checks. Nothing was submitted or shown before this.
    let (mut current, _) = snapshot(&user).await?;
    if validate_owner(&user)? != revision || !matches(&token, &user, Some(&current)) {
        return Err(stale());
    }
    let mut transaction = host::transaction();
    // Public profiles show avatars through a profile row. Create a missing
    // row on the first photo, but never overwrite existing words.
    if change_words || (picture == 1 && !current.found) {
        transaction.add(
            method!("setProfile"),
            psio::to_pssz(&(display_name.clone(), bio.clone())),
        );
        current.found = true;
        current.display_name = display_name;
        current.bio = bio;
    }
    if picture == 1 {
        transaction.add(
            method!("uploadAvatar"),
            psio::to_pssz(&(image, psibase::image_content_type::JPEG)),
        );
        current.picture = format!("/avatar/{}", check_owner(&user)?);
    } else if picture == 2 {
        transaction.add(method!("removeAvatar"), psio::to_pssz(&()));
        current.picture.clear();
    }
    if change_provider {
        transaction.add(method!("setProvider"), psio::to_pssz(&(provider.clone(),)));
        current.provider = provider;
    }
    STATE.with(|state| state.borrow_mut().pending = true);
    let pending = Pending;
    let applied = transaction.submit().await?;
    drop(pending);
    check_owner(&user)?;
    let block = applied.block.map_or(0, |stamp| stamp.number);
    if picture == 1 {
        current.photo_block = block;
    } else if picture == 2 {
        current.photo_block = 0;
    }
    confirmed(current, block);
    Ok(applied.id.map(psio::to_hex_lower).unwrap_or_default())
}

/// 16 bytes of the host's randomness (WASI `random_get`, which every host
/// of client plugins gives).
#[cfg(target_arch = "wasm32")]
fn random_bytes() -> Result<[u8; 16]> {
    #[link(wasm_import_module = "wasi_snapshot_preview1")]
    extern "C" {
        fn random_get(buffer: *mut u8, length: usize) -> i32;
    }
    let mut bytes = [0u8; 16];
    if unsafe { random_get(bytes.as_mut_ptr(), bytes.len()) } != 0 {
        return Err(Error::new("the host gave no randomness"));
    }
    Ok(bytes)
}

#[cfg(not(target_arch = "wasm32"))]
fn random_bytes() -> Result<[u8; 16]> {
    use std::io::Read;
    let mut bytes = [0u8; 16];
    std::fs::File::open("/dev/urandom")
        .and_then(|mut f| f.read_exact(&mut bytes))
        .map_err(|_| Error::new("no randomness"))?;
    Ok(bytes)
}

/// A new request's id: 128 random bits as 32 hex digits. It grants
/// nothing: it names a record on this device.
fn new_id() -> Result<String> {
    Ok(random_bytes()?.iter().map(|b| format!("{b:02x}")).collect())
}

/// Whether `origin` is the origin of a node as it is stored: `http://` or
/// `https://`, a host in lower case (letters, digits, `.`, `-`; or an IPv6
/// address in brackets), an optional port, and NOTHING after it (no path,
/// not even `/`; no query; no name or password). At most [`profiles_core::MAX_PROVIDER`] bytes.
fn valid_provider(origin: &str) -> bool {
    if origin.len() > profiles_core::MAX_PROVIDER {
        return false;
    }
    let Some(rest) = origin
        .strip_prefix("https://")
        .or_else(|| origin.strip_prefix("http://"))
    else {
        return false;
    };
    let (host, port) = match rest.strip_prefix('[') {
        Some(v6) => match v6.split_once(']') {
            Some((address, after))
                if !address.is_empty()
                    && address
                        .bytes()
                        .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase() || c == b':') =>
            {
                (
                    None,
                    match after.strip_prefix(':') {
                        Some(port) => Some(port),
                        None if after.is_empty() => None,
                        None => return false,
                    },
                )
            }
            _ => return false,
        },
        None => match rest.split_once(':') {
            Some((host, port)) => (Some(host), Some(port)),
            None => (Some(rest), None),
        },
    };
    if let Some(host) = host {
        let label = |l: &str| {
            !l.is_empty()
                && !l.starts_with('-')
                && !l.ends_with('-')
                && l.bytes()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
        };
        if host.is_empty() || !host.split('.').all(label) {
            return false;
        }
    }
    match port {
        Some(port) => {
            !port.is_empty()
                && port.len() <= 5
                && !port.starts_with('0')
                && port.bytes().all(|c| c.is_ascii_digit())
                && port.parse::<u32>().is_ok_and(|p| p <= 65535)
        }
        None => true,
    }
}
