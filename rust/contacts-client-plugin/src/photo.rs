//! Local JPEG overrides use their own vault record, revision and stream.
//! No public profile, sharing, export or address-book import path reads it.
use super::*;
use private::{own, same, selected};

const PREFER_ROBOT: &str = "prefer-robot-over-public-photo";
const LIMIT: usize = 64 * 1024;
pub const PREFIX: &[u8] = b"CP01";

#[derive(Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct SealedPhoto {
    pub account: String,
    pub revision: u64,
    pub sealed: Vec<u8>,
}
table!(SealedPhoto as "PrivatePhoto",persistent,String,|row|row.account.clone());

thread_local! {
    static WATCHES: RefCell<BTreeMap<String, (Signal, usize)>> = RefCell::new(BTreeMap::new());
}
struct Watch(String);
impl Drop for Watch {
    fn drop(&mut self) {
        let _ = WATCHES.try_with(|all| {
            let mut all = all.borrow_mut();
            if let Some((_, count)) = all.get_mut(&self.0) {
                *count -= 1;
                if *count == 0 {
                    all.remove(&self.0);
                }
            }
        });
    }
}

pub fn changed(account: &str) {
    let signal = WATCHES.with(|all| all.borrow().get(account).map(|(s, _)| s.clone()));
    if let Some(signal) = signal {
        signal.notify_all();
    }
}

fn stale() -> Error {
    Error::new("The private photo changed. Reopen the card and try again.")
}
fn invalid() -> Error {
    Error::new("Invalid private photo. Choose a JPEG of at most 64 KiB.")
}
fn name(account: &str) -> Result<String> {
    Ok(format!(
        "private-photo-v1.{}",
        api::contact_settings::account_id(account)?
    ))
}
fn jpeg(image: &[u8]) -> bool {
    image.len() <= LIMIT && image.starts_with(&[255, 216, 255]) && image.ends_with(&[255, 217])
}
async fn row(user: &str, account: &String) -> Result<Option<SealedPhoto>> {
    let row = Table::<SealedPhoto>::new().get(account).await?;
    same(user)?;
    if row.as_ref().is_some_and(|r| &r.account != account) {
        return Err(invalid());
    }
    Ok(row)
}

async fn read(user: &str, account: &String) -> Result<(u64, Vec<u8>)> {
    if account.is_empty() {
        let pref = Table::<Setting>::new()
            .get(&PREFER_ROBOT.to_string())
            .await?;
        same(user)?;
        return Ok((
            u64::from(pref.is_some_and(|setting| setting.on)),
            Vec::new(),
        ));
    }
    selected(user, account).await?;
    let Some(photo) = row(user, account).await? else {
        return Ok((0, Vec::new()));
    };
    if photo.sealed.is_empty() {
        return Ok((photo.revision, Vec::new()));
    }
    let opened = host::app_open(&name(account)?, photo.sealed.clone()).await?;
    same(user)?;
    let (version, owner, bound, revision, image): (u8, String, String, u64, Vec<u8>) =
        psio::from_pssz(&opened)?;
    if version != 1
        || owner != user
        || &bound != account
        || revision != photo.revision
        || !jpeg(&image)
    {
        return Err(invalid());
    }
    if row(user, account).await?.as_ref() != Some(&photo) {
        return Err(stale());
    }
    Ok((revision, image))
}

pub async fn request(bytes: &[u8]) -> Result<Vec<u8>> {
    let user = own()?;
    if bytes.len() > LIMIT + 128 {
        return Err(invalid());
    }
    let (account, expected, op, image): (String, u64, u8, Vec<u8>) = psio::from_pssz(bytes)?;
    match op {
        0 if image.is_empty() => return Ok(psio::to_pssz(&read(&user, &account).await?)),
        3 | 4 if account.is_empty() && image.is_empty() => {
            let on = op == 3;
            Table::<Setting>::new()
                .put(&Setting {
                    name: PREFER_ROBOT.into(),
                    on,
                })
                .await?;
            same(&user)?;
            changed("");
            return Ok(psio::to_pssz(&(u64::from(on), image)));
        }
        1 if !account.is_empty() && jpeg(&image) => {}
        2 if !account.is_empty() && image.is_empty() => {}
        _ => return Err(invalid()),
    }
    let contact = selected(&user, &account).await?;
    let before = row(&user, &account).await?;
    if expected != before.as_ref().map_or(0, |r| r.revision) {
        return Err(stale());
    }
    let revision = expected
        .checked_add(1)
        .ok_or_else(stale)?
        .max(pcp::now_ms());
    let sealed = if op == 1 {
        let data = psio::to_pssz(&(1u8, &user, &account, revision, &image));
        let sealed = host::app_seal(&name(&account)?, data).await?;
        same(&user)?;
        if sealed.is_empty() {
            return Err(invalid());
        }
        sealed
    } else {
        if before.as_ref().is_none_or(|r| r.sealed.is_empty()) {
            return Err(Error::new("This card has no private photo."));
        }
        // Keep the revision so an older editor cannot restore a cleared photo.
        Vec::new()
    };
    let mut batch = Batch::new();
    if let Some(kept) = contact.as_ref() {
        batch = batch.put_if(kept, Some(kept));
    }
    let updated = SealedPhoto {
        account,
        revision,
        sealed,
    };
    same(&user)?;
    if !batch.put_if(&updated, before.as_ref()).commit().await? {
        return Err(stale());
    }
    same(&user)?;
    changed(&updated.account);
    Ok(psio::to_pssz(&(revision, image)))
}

pub async fn watch(bytes: &[u8]) -> Result<Live> {
    let user = own()?;
    if bytes.len() > 64 {
        return Err(invalid());
    }
    let account = std::str::from_utf8(bytes)
        .map_err(|_| invalid())?
        .to_string();
    let signal = WATCHES.with(|all| {
        let mut all = all.borrow_mut();
        let (signal, count) = all
            .entry(account.clone())
            .or_insert_with(|| (Signal::new(), 0));
        *count += 1;
        signal.clone()
    });
    let _watch = Watch(account.clone());
    pcp::live::serve(&signal, || async {
        let current = read(&user, &account).await?;
        Ok(Live {
            block: 0,
            pending: false,
            followed: true,
            answer: psio::to_pssz(&current),
        })
    })
    .await
}
