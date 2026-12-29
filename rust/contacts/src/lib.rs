//! Public cards and the account key directory. The private book, local photos, notes, account links
//! and permissions never enter this schema or any service action.
mod directory;
mod directory_query;

pub use directory::InitKeys;

pub const MAX_AVATAR_SIZE: usize = 100 * 1024;

pub use psibase::image_content_type::{
    mime as content_type_mime, parse as parse_content_type, ImgContentType,
};

#[derive(
    Debug,
    Clone,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct PublicPhoto {
    pub mime: String,
    pub bytes: Vec<u8>,
}

#[psibase::service_tables]
pub mod tables {
    use psibase::AccountNumber;

    // Keep list lookups independent of the size of an avatar.
    #[table(name = "PhotoTable", index = 2)]
    #[derive(
        Debug,
        Clone,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Photo {
        #[primary_key]
        pub account: AccountNumber,
        pub image: Vec<u8>,
    }
    #[table(name = "PhotoKindTable", index = 3)]
    #[derive(
        Debug,
        Clone,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct PhotoKind {
        #[primary_key]
        pub account: AccountNumber,
        pub kind: u8,
        pub block: u32,
    }

    #[table(name = "ProfileTable", index = 0)]
    #[derive(
        Default,
        psio::GraphqlObject,
        Debug,
        Clone,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Profile {
        #[primary_key]
        pub account: AccountNumber,

        pub display_name: String,
        pub bio: String,
    }

    /// THE ACCOUNT'S PREFERRED PROVIDER: the origin of the node at which the
    /// account can be reached (`https://node.example`: the network's root
    /// origin as that node serves it). Public, as the profile is. A TABLE OF
    /// ITS OWN, so that the stored layout of `Profile` (deployed) is what it
    /// was: no row is migrated, and an account that has said none has no row.
    #[table(name = "ProviderTable", index = 1)]
    #[derive(
        Default,
        Debug,
        Clone,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Provider {
        #[primary_key]
        pub account: AccountNumber,
        pub origin: String,
    }

    /// An account's roots as they are now. Public.
    #[table(name = "RootsTable", index = 4)]
    #[derive(
        Debug,
        Clone,
        PartialEq,
        Eq,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Roots {
        #[primary_key]
        pub account: AccountNumber,
        /// 1 for the first pair, one more with every change.
        pub version: u32,
        /// What the roots are and how keys are made from them: 1.
        pub suite: u8,
        /// What others seal to: 65 bytes.
        pub enc_root: Vec<u8>,
        /// What others check this account's signatures under: 65 bytes.
        pub sig_root: Vec<u8>,
        /// The time of the block that set them, in seconds.
        pub set_at: u32,
    }

    /// A pair that was replaced. Public; never removed.
    #[table(name = "HistoryTable", index = 5)]
    #[derive(
        Debug,
        Clone,
        PartialEq,
        Eq,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct History {
        pub account: AccountNumber,
        pub version: u32,
        pub suite: u8,
        pub enc_root: Vec<u8>,
        pub sig_root: Vec<u8>,
        pub set_at: u32,
        /// The time of the block that set the next pair, in seconds.
        pub replaced_at: u32,
    }
    impl History {
        #[primary_key]
        fn pk(&self) -> (AccountNumber, u32) {
            (self.account, self.version)
        }
    }

    /// An account's first-contact key. Public.
    #[table(name = "AccountTable", index = 6)]
    #[derive(
        Debug,
        Clone,
        PartialEq,
        Eq,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Account {
        #[primary_key]
        pub account: AccountNumber,
        /// 1. (Nothing replaces the row yet.)
        pub version: u32,
        /// 2.
        pub suite: u8,
        /// The first-contact extended public key: 65 bytes.
        pub first_contact: Vec<u8>,
        /// The account's statement key, 33 bytes, or none. THE ONE MEMBER
        /// THAT IS EVER WRITTEN AFTER THE ROW IS MADE: filled once, by
        /// the account, where it is empty (`publishStatement`); never
        /// replaced, AND NOT BY REMOVING THE ROW EITHER: a row published
        /// after `removeAccount` has the statement key the removed one
        /// had (`Removed`). The last member and optional: a row without
        /// it is packed as a row was before the member existed.
        pub statement: Option<Vec<u8>>,
    }

    /// AN ACCOUNT THAT REMOVED ITS `Account` ROW, for ever: written by
    /// `removeAccount` and never erased. Two rules rest on it.
    /// `initAccount` is refused for it (it is an account that existed
    /// before, though it has no row). And ITS STATEMENT KEY STAYS: what
    /// the removed row held is kept here and is the statement key of
    /// the row the account publishes next, so that removing a
    /// first-contact key never replaces a statement key.
    #[table(name = "RemovedTable", index = 8)]
    #[derive(
        Debug,
        Clone,
        PartialEq,
        Eq,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Removed {
        #[primary_key]
        pub account: AccountNumber,
        /// The statement key the account's row held when it was last
        /// removed, or none.
        pub statement: Option<Vec<u8>>,
    }

    /// The one key an account publishes for an app. Public.
    #[table(name = "AppKeyTable", index = 7)]
    #[derive(
        Debug,
        Clone,
        PartialEq,
        Eq,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct AppKey {
        pub account: AccountNumber,
        pub app: AccountNumber,
        /// 1: plain, 33 bytes. 2: extended, 65 bytes.
        pub kind: u8,
        pub key: Vec<u8>,
    }
    impl AppKey {
        #[primary_key]
        fn pk(&self) -> (AccountNumber, AccountNumber) {
            (self.account, self.app)
        }
    }
}

pub use profiles_core::{MAX_BIO, MAX_DISPLAY_NAME, MAX_PROVIDER};

/// Whether `origin` is the origin of a node as it is stored: `http://` or
/// `https://`, a host in lower case (letters, digits, `.`, `-`; or an IPv6
/// address in brackets), an optional port, and NOTHING after it (no path,
/// not even `/`; no query; no name or password). At most [`MAX_PROVIDER`] bytes.
pub fn valid_provider(origin: &str) -> bool {
    if origin.len() > MAX_PROVIDER {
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

#[psibase::service(
    name = "contacts",
    query = "Query",
    tables = "tables",
    ui_events = "profiles_core::ui::ProfilesUi"
)]
pub mod service {
    use crate::directory_query::{
        AccountKeys, Answer, Directory, Entry, KeyEntry, OwnKey, OwnRows, Roots,
    };
    use crate::tables::{Photo, PhotoKind, PhotoKindTable, PhotoTable};
    use crate::tables::{Profile, ProfileTable, Provider, ProviderTable};
    use crate::{content_type_mime, ImgContentType, MAX_AVATAR_SIZE};
    use crate::{directory, directory_query, InitKeys, PublicPhoto};
    use profiles_core::ui::ProfilesUi;
    use psibase::services::accounts::Wrapper as Accounts;
    use psibase::*;
    use psio::pssz::BoundedString;

    /// What `account` changed, said to everybody: a profile is public.
    /// The parts that are `Some` are their new values.
    fn changed(
        account: AccountNumber,
        words: Option<(String, String)>,
        picture: Option<bool>,
        provider: Option<String>,
    ) {
        // (Each text is within the bound its type declares: the action
        // refused a longer one before it wrote anything.)
        let (display_name, bio) = words.unzip();
        ProfilesUi::Changed {
            account,
            display_name: display_name.map(BoundedString),
            bio: bio.map(BoundedString),
            picture,
            provider: provider.map(BoundedString),
        }
        .emit_public();
    }

    /// The sender's display name (at most [`crate::MAX_DISPLAY_NAME`]
    /// characters) and words about themselves (at most
    /// [`crate::MAX_BIO`]).
    #[action]
    #[allow(non_snake_case)]
    fn setProfile(display_name: String, bio: String) {
        if let Some(why) = profiles_core::words_refused(&display_name, &bio) {
            abort_message(why);
        }
        let table = ProfileTable::new();

        let caller = get_sender();
        let new_profile = Profile {
            account: caller,
            display_name: display_name.clone(),
            bio: bio.clone(),
        };

        table.put(&new_profile).unwrap();
        changed(caller, Some((display_name, bio)), None, None);
    }

    #[action]
    #[allow(non_snake_case)]
    fn getProfile(account: AccountNumber) -> Option<Profile> {
        ProfileTable::read().get_index_pk().get(&account)
    }

    /// The sender's preferred provider: a node's origin (see
    /// [`crate::valid_provider`]). EMPTY: the sender names none any more
    /// (the row is removed). Nothing else of the profile is touched.
    #[action]
    #[allow(non_snake_case)]
    fn setProvider(origin: String) {
        let table = ProviderTable::new();
        let caller = get_sender();
        if origin.is_empty() {
            table.erase(&caller);
            changed(caller, None, None, Some(origin));
            return;
        }
        if !crate::valid_provider(&origin) {
            abort_message("not a node's origin");
        }
        table
            .put(&Provider {
                account: caller,
                origin: origin.clone(),
            })
            .unwrap();
        changed(caller, None, None, Some(origin));
    }

    /// The account's preferred provider; EMPTY: it has named none.
    #[action]
    #[allow(non_snake_case)]
    fn getProvider(account: AccountNumber) -> String {
        ProviderTable::read()
            .get_index_pk()
            .get(&account)
            .map(|row| row.origin)
            .unwrap_or_default()
    }

    #[action]
    #[allow(non_snake_case)]
    fn uploadAvatar(image: Vec<u8>, contentType: ImgContentType) {
        assert!(
            image.len() <= MAX_AVATAR_SIZE,
            "Avatar exceeds max file size of {MAX_AVATAR_SIZE} bytes"
        );
        let valid = match contentType {
            psibase::image_content_type::JPEG => image.starts_with(b"\xff\xd8\xff"),
            psibase::image_content_type::PNG => image.starts_with(b"\x89PNG\r\n\x1a\n"),
            psibase::image_content_type::GIF => {
                image.starts_with(b"GIF87a") || image.starts_with(b"GIF89a")
            }
            psibase::image_content_type::WEBP => {
                image.starts_with(b"RIFF") && image.get(8..12) == Some(b"WEBP")
            }
            _ => false,
        };
        assert!(valid, "Invalid public photo format");
        let account = get_sender();
        use psibase::BlockHeaderPsszAccessors;
        let act = psibase::services::transact::Wrapper::pack_from(get_service()).currentBlock();
        let header = call_or_abort(act.sender, act.service, act.method, &act.rawData, 0);
        let view = psio::PsszView::<BlockHeader>::trusted(&header);
        let block = u32::from_le_bytes(view.blockNum().bytes()[..4].try_into().unwrap());
        PhotoKindTable::new()
            .put(&PhotoKind {
                account,
                kind: contentType,
                block,
            })
            .unwrap();
        PhotoTable::new().put(&Photo { account, image }).unwrap();
        changed(account, None, Some(true), None);
    }

    #[action]
    #[allow(non_snake_case)]
    fn removeAvatar() {
        let account = get_sender();
        PhotoTable::new().erase(&account);
        PhotoKindTable::new().erase(&account);
        changed(account, None, Some(false), None);
    }

    #[action]
    #[allow(non_snake_case)]
    fn hasAvatar(account: AccountNumber) -> bool {
        PhotoKindTable::read()
            .get_index_pk()
            .get(&account)
            .is_some()
    }

    #[action]
    #[allow(non_snake_case)]
    fn getAvatar(account: AccountNumber) -> Option<PublicPhoto> {
        public_avatar(account)
    }

    #[action]
    #[allow(non_snake_case)]
    fn getPhotoBlock(account: AccountNumber) -> u32 {
        PhotoKindTable::read()
            .get_index_pk()
            .get(&account)
            .map_or(0, |photo| photo.block)
    }

    fn public_avatar(account: AccountNumber) -> Option<PublicPhoto> {
        let kind = PhotoKindTable::read().get_index_pk().get(&account)?.kind;
        let photo = PhotoTable::read().get_index_pk().get(&account)?;
        Some(PublicPhoto {
            mime: content_type_mime(kind)?.to_owned(),
            bytes: photo.image,
        })
    }

    fn photo(request: &HttpRequest) -> Option<HttpReply> {
        let path = request.path();
        let name = path.strip_prefix("/avatar/")?;
        let missing = || {
            Some(HttpReply {
                status: 404,
                contentType: "text/plain".into(),
                headers: vec![HttpHeader::new("Cache-Control", "no-store")],
                body: vec![],
            })
        };
        if !matches!(request.method.as_str(), "GET" | "HEAD") {
            return missing();
        }
        let Ok(account) = AccountNumber::from_exact(name) else {
            return missing();
        };
        if name.is_empty() || name != account.to_string() {
            return missing();
        }
        let Some(PublicPhoto { mime, bytes }) = public_avatar(account) else {
            return missing();
        };
        if !matches!(
            mime.as_str(),
            "image/jpeg" | "image/png" | "image/webp" | "image/gif"
        ) || bytes.is_empty()
            || bytes.len() > 100 * 1024
        {
            return missing();
        }
        let tag = format!(
            "\"{}\"",
            psibase::sha256(&bytes)
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect::<String>()
        );
        let same = request.get_header("If-None-Match").is_some_and(|h| {
            h.split(',')
                .any(|v| v.trim() == "*" || v.trim().trim_start_matches("W/") == tag)
        });
        Some(HttpReply {
            status: if same { 304 } else { 200 },
            contentType: mime,
            body: if same || request.method == "HEAD" {
                vec![]
            } else {
                bytes
            },
            headers: vec![
                HttpHeader::new("ETag", &tag),
                HttpHeader::new("Cache-Control", "public, no-cache"),
                HttpHeader::new("X-Content-Type-Options", "nosniff"),
                HttpHeader::new("Content-Security-Policy", "sandbox; default-src 'none'"),
                HttpHeader::new("Access-Control-Allow-Origin", "*"),
            ],
        })
    }

    #[action]
    #[allow(non_snake_case)]
    fn set(expectVersion: u32, suite: u8, encRoot: Vec<u8>, sigRoot: Vec<u8>) {
        directory::set(expectVersion, suite, encRoot, sigRoot)
    }

    #[action]
    #[allow(non_snake_case)]
    fn publishAccount(suite: u8, firstContact: Vec<u8>) {
        directory::publishAccount(suite, firstContact)
    }

    #[action]
    #[allow(non_snake_case)]
    fn publishStatement(statement: Vec<u8>) {
        directory::publishStatement(statement)
    }

    #[action]
    #[allow(non_snake_case)]
    fn initAccount(account: AccountNumber, init: InitKeys) {
        directory::initAccount(account, init)
    }

    #[action]
    #[allow(non_snake_case)]
    fn publishAppKey(app: AccountNumber, kind: u8, key: Vec<u8>) {
        directory::publishAppKey(app, kind, key)
    }

    #[action]
    #[allow(non_snake_case)]
    fn removeAppKey(app: AccountNumber) {
        directory::removeAppKey(app)
    }

    #[action]
    #[allow(non_snake_case)]
    fn removeAccount() {
        directory::removeAccount()
    }

    #[action]
    #[allow(non_snake_case)]
    fn verifyApp(
        account: AccountNumber,
        app: AccountNumber,
        version: u32,
        context: Vec<u8>,
        digest: [u8; 32],
        signature: Vec<u8>,
    ) -> u8 {
        directory::verify_statement(account, app, version, &context, &digest, &signature)
    }

    struct Query {
        keys: Directory,
    }

    #[psio::graphql_object]
    impl Query {
        fn roots(&self, account: String) -> Answer<Entry> {
            self.keys.roots(account)
        }
        fn rootsOf(&self, accounts: Vec<String>) -> Answer<Vec<Entry>> {
            self.keys.rootsOf(accounts)
        }
        fn account(&self, account: String) -> Answer<AccountKeys> {
            self.keys.account(account)
        }
        fn keysOf(&self, accounts: Vec<String>, app: String) -> Answer<Vec<KeyEntry>> {
            self.keys.keysOf(accounts, app)
        }
        fn myAppKeys(&self) -> Answer<Vec<OwnKey>> {
            self.keys.myAppKeys()
        }
        fn myPublishedKeys(&self) -> Answer<OwnRows> {
            self.keys.myPublishedKeys()
        }
        fn rootAt(&self, account: String, version: u32) -> Answer<Option<Roots>> {
            self.keys.rootAt(account, version)
        }

        /// Whether `account` is an account of this network.
        fn exists(&self, account: AccountNumber) -> bool {
            Accounts::call().exists(account)
        }
        fn profile(&self, account: AccountNumber) -> Option<Profile> {
            ProfileTable::read().get_index_pk().get(&account)
        }
        fn provider(&self, account: AccountNumber) -> String {
            ProviderTable::read()
                .get_index_pk()
                .get(&account)
                .map(|r| r.origin)
                .unwrap_or_default()
        }
        fn photoBlock(&self, account: AccountNumber) -> u32 {
            PhotoKindTable::read()
                .get_index_pk()
                .get(&account)
                .map_or(0, |photo| photo.block)
        }
        fn avatar(&self, account: AccountNumber) -> String {
            if PhotoKindTable::read()
                .get_index_pk()
                .get(&account)
                .is_some()
            {
                format!("/avatar/{account}")
            } else {
                String::new()
            }
        }
    }

    #[action]
    #[allow(unused_variables)]
    fn serveSys(
        request: HttpRequest,
        socket: Option<i32>,
        user: Option<AccountNumber>,
    ) -> Option<HttpReply> {
        // `POST /pql` and `GET /pql-schema` are the queries; anything else is a
        // file of the site, which is kept in Files (the folder `site`).
        photo(&request)
            .or_else(|| directory_query::binary(&request))
            .or_else(|| {
                let user = directory_query::viewer(&request, user);
                serve_pql(
                    &request,
                    &Query {
                        keys: Directory { user },
                    },
                )
            })
            .or_else(|| psibase::serve_site(&request, "site"))
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod directory_tests;
#[cfg(test)]
mod app_key_tests;
#[cfg(test)]
mod own_rows_tests;
#[cfg(test)]
mod event_tests;
