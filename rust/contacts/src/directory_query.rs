//! Account directory reads. Authentication for PQL comes only from
//! HTTP on the Contacts origin. Public binary reads expose app-specific
//! signing keys and verification results without revealing the roots.
#![allow(non_snake_case)]
use crate::tables::{AccountTable, AppKeyTable, HistoryTable, RootsTable};
use psibase::services::{accounts, http_server};
use psibase::*;

const CONTACTS: AccountNumber = crate::SERVICE;

/// The most accounts one `rootsOf` asks about.
pub const MAX_ACCOUNTS: usize = 64;
pub const SIGN_IN: &str = "permission denied: the key roots are read by a signed-in account";

pub const STATE_ROOTS: &str = "roots";
pub const STATE_NO_ROOTS: &str = "no-roots";
pub const STATE_NO_ACCOUNT: &str = "no-account";
pub const STATE_KEY: &str = "key";
pub const STATE_FIRST_CONTACT: &str = "first-contact";
pub const STATE_NO_KEYS: &str = "no-keys";

pub(crate) type Answer<T> = Result<T, String>;

/// A pair of roots. A root is 65 bytes, as hex: a compressed point of
/// secp256k1, then its chain code. `replaced_at`: 0 for the pair the
/// account has now.
#[derive(psio::GraphqlObject)]
pub struct Roots {
    pub account: String,
    pub version: u32,
    pub suite: u32,
    pub enc_root: String,
    pub sig_root: String,
    pub set_at: u32,
    pub replaced_at: u32,
}

/// What the directory says of an account name. `state`: `roots`,
/// `no-roots` or `no-account` (above); `roots` is there for the first
/// only.
#[derive(psio::GraphqlObject)]
pub struct Entry {
    pub account: String,
    pub state: String,
    pub roots: Option<Roots>,
}

/// An account's first-contact key. `state`: `first-contact` (it has
/// one: `version`, `suite` and `first_contact`, 65 bytes as hex),
/// `no-keys` or `no-account` (then 0, 0 and no text).
#[derive(psio::GraphqlObject)]
pub struct AccountKeys {
    pub account: String,
    pub state: String,
    pub version: u32,
    pub suite: u32,
    pub first_contact: String,
    /// The account's statement key (hex, 33 bytes), or no text: none
    /// is published.
    pub statement: String,
}

/// What to seal to for an account in one app. `state`: above. `kind`
/// and `key` (hex) are the app's published key, 1 a plain key of 33
/// bytes, 2 an extended one of 65; 0 and no text where there is none.
/// `first_contact` (hex, 65 bytes): the account's, where it has one.
#[derive(psio::GraphqlObject)]
pub struct KeyEntry {
    pub account: String,
    pub state: String,
    pub kind: u32,
    pub key: String,
    pub first_contact: String,
}

/// One of the asking account's own published keys.
#[derive(psio::GraphqlObject)]
pub struct OwnKey {
    pub app: String,
    pub kind: u32,
    pub key: String,
}

/// The most rows `myAppKeys` answers, and the most app keys
/// `myPublishedKeys` does.
pub const MAX_OWN_KEYS: usize = 256;

/// One of the asking account's own published key rows, as its panel
/// lists it: `kind` 1 or 2, its key for `app`; `kind` 3, its own row
/// (its first-contact key), and `kind` 4, its key roots, both with no
/// app (`app` is empty).
#[derive(psio::GraphqlObject)]
pub struct OwnRow {
    pub app: String,
    pub kind: u32,
}

/// What `myPublishedKeys` answers.
#[derive(psio::GraphqlObject)]
pub struct OwnRows {
    pub rows: Vec<OwnRow>,
    /// The account has more app keys than the 256 that are listed.
    pub more: bool,
}

pub(crate) struct Directory {
    pub(crate) user: Option<AccountNumber>,
}

// The client checks that each returned name matches its request exactly.
// Protect that check by comparing hashes to their registered spelling.
// Missing accounts still echo the requested name with `no-account`.
fn checked_name(name: &str) -> Answer<AccountNumber> {
    let id = AccountNumber::from_exact(name).map_err(|_| "invalid account name")?;
    if id.is_hashed() {
        if name.starts_with('#') {
            return Err("expected a full account name".into());
        }
        if let Some(row) = accounts::Wrapper::call().getAccount(id) {
            if row.display_name() != name {
                return Err("account name does not match the registry".into());
            }
        }
    }
    Ok(id)
}

/// `no-keys` or `no-account`: what is said of a name with no row.
fn without(account: AccountNumber) -> &'static str {
    if account.value != 0 && accounts::Wrapper::call().exists(account) {
        STATE_NO_KEYS
    } else {
        STATE_NO_ACCOUNT
    }
}

impl Directory {
    fn signed_in(&self) -> Answer<()> {
        self.user.map(|_| ()).ok_or_else(|| SIGN_IN.to_string())
    }

    fn entry(&self, table: &RootsTable, name: String, account: AccountNumber) -> Entry {
        let roots = table.get_index_pk().get(&account).map(|row| Roots {
            account: name.clone(),
            version: row.version,
            suite: row.suite as u32,
            enc_root: psio::hex::to_hex_lower(&row.enc_root),
            sig_root: psio::hex::to_hex_lower(&row.sig_root),
            set_at: row.set_at,
            replaced_at: 0,
        });
        // (A row is set by a transaction the account signed: it exists.)
        let state = if roots.is_some() {
            STATE_ROOTS
        } else if account.value != 0 && accounts::Wrapper::call().exists(account) {
            STATE_NO_ROOTS
        } else {
            STATE_NO_ACCOUNT
        };
        Entry {
            account: name,
            state: state.to_string(),
            roots,
        }
    }
}

impl Directory {
    /// What the directory says of one account.
    pub(crate) fn roots(&self, account: String) -> Answer<Entry> {
        self.signed_in()?;
        let id = checked_name(&account)?;
        Ok(self.entry(&RootsTable::with_service(CONTACTS), account, id))
    }

    /// The same of up to 64 accounts, in the order asked.
    pub(crate) fn rootsOf(&self, accounts: Vec<String>) -> Answer<Vec<Entry>> {
        self.signed_in()?;
        if accounts.len() > MAX_ACCOUNTS {
            return Err("at most 64 accounts".to_string());
        }
        let table = RootsTable::with_service(CONTACTS);
        accounts
            .into_iter()
            .map(|name| {
                let id = checked_name(&name)?;
                Ok(self.entry(&table, name, id))
            })
            .collect()
    }

    /// An account's first-contact key.
    pub(crate) fn account(&self, account: String) -> Answer<AccountKeys> {
        self.signed_in()?;
        let id = checked_name(&account)?;
        let row = AccountTable::with_service(CONTACTS).get_index_pk().get(&id);
        Ok(match row {
            Some(row) => AccountKeys {
                account,
                state: STATE_FIRST_CONTACT.to_string(),
                version: row.version,
                suite: row.suite as u32,
                first_contact: psio::hex::to_hex_lower(&row.first_contact),
                statement: row
                    .statement
                    .as_deref()
                    .map_or(String::new(), psio::hex::to_hex_lower),
            },
            None => AccountKeys {
                account,
                state: without(id).to_string(),
                version: 0,
                suite: 0,
                first_contact: String::new(),
                statement: String::new(),
            },
        })
    }

    /// What to seal to, in `app`, for each of up to 64 accounts, in
    /// the order asked.
    pub(crate) fn keysOf(&self, accounts: Vec<String>, app: String) -> Answer<Vec<KeyEntry>> {
        self.signed_in()?;
        if accounts.len() > MAX_ACCOUNTS {
            return Err("at most 64 accounts".to_string());
        }
        let app = checked_name(&app)?;
        let firsts = AccountTable::with_service(CONTACTS);
        let keys = AppKeyTable::with_service(CONTACTS);
        accounts
            .into_iter()
            .map(|account| {
                let id = checked_name(&account)?;
                let first = firsts.get_index_pk().get(&id);
                let key = keys.get_index_pk().get(&(id, app));
                let state = match (&key, &first) {
                    (Some(_), _) => STATE_KEY,
                    (None, Some(_)) => STATE_FIRST_CONTACT,
                    (None, None) => without(id),
                };
                Ok(KeyEntry {
                    account,
                    state: state.to_string(),
                    kind: key.as_ref().map_or(0, |row| row.kind as u32),
                    key: key.map_or(String::new(), |row| psio::hex::to_hex_lower(&row.key)),
                    first_contact: first.map_or(String::new(), |row| {
                        psio::hex::to_hex_lower(&row.first_contact)
                    }),
                })
            })
            .collect()
    }

    /// THE ASKING ACCOUNT'S OWN published keys, an app each, in the
    /// order of the apps' numbers: what its account panel lists and
    /// offers to remove. Nobody is told another account's list (one
    /// account's key for one app is asked with `keysOf`). At most 256.
    pub(crate) fn myAppKeys(&self) -> Answer<Vec<OwnKey>> {
        let Some(user) = self.user else {
            return Err(SIGN_IN.to_string());
        };
        let table = AppKeyTable::with_service(CONTACTS);
        Ok(table
            .get_index_pk()
            .range((user, AccountNumber::new(0))..=(user, AccountNumber::new(u64::MAX)))
            .take(MAX_OWN_KEYS)
            .map(|row| OwnKey {
                app: if row.app.is_hashed() {
                    accounts::Wrapper::call()
                        .getAccount(row.app)
                        .map(|row| row.display_name())
                        .unwrap_or_default()
                } else {
                    row.app.to_string()
                },
                kind: row.kind as u32,
                key: psio::hex::to_hex_lower(&row.key),
            })
            .collect())
    }

    /// EVERY PUBLISHED KEY ROW OF THE ASKING ACCOUNT, without the
    /// keys: its own row if it has one (kind 3), its roots if it has
    /// set any (kind 4), then its key for each app (kind 1 or 2) in
    /// the order of the apps' numbers, at most 256 of them. `more`:
    /// it has more app keys than that. Nobody is told another
    /// account's list.
    ///
    /// What it reads: the account's row of `Account` and of `Roots`
    /// by their primary key (the account), and one range of
    /// `AppKey`'s primary key (the account, then the app), ONE ROW
    /// PAST what is listed, so that `more` is known and not guessed:
    /// at most 259 rows.
    pub(crate) fn myPublishedKeys(&self) -> Answer<OwnRows> {
        let Some(user) = self.user else {
            return Err(SIGN_IN.to_string());
        };
        let mut rows = Vec::new();
        if AccountTable::with_service(CONTACTS)
            .get_index_pk()
            .get(&user)
            .is_some()
        {
            rows.push(OwnRow {
                app: String::new(),
                kind: crate::directory::KIND_ACCOUNT as u32,
            });
        }
        if RootsTable::with_service(CONTACTS)
            .get_index_pk()
            .get(&user)
            .is_some()
        {
            rows.push(OwnRow {
                app: String::new(),
                kind: crate::directory::KIND_ROOTS as u32,
            });
        }
        let index = AppKeyTable::with_service(CONTACTS).get_index_pk();
        let mut keys =
            index.range((user, AccountNumber::new(0))..=(user, AccountNumber::new(u64::MAX)));
        rows.extend(keys.by_ref().take(MAX_OWN_KEYS).map(|row| OwnRow {
            app: row.app.to_string(),
            kind: row.kind as u32,
        }));
        Ok(OwnRows {
            rows,
            more: keys.next().is_some(),
        })
    }

    /// The pair an account had at `version`: the one it has now, or
    /// one that was replaced. None: it never had that version.
    pub(crate) fn rootAt(&self, account: String, version: u32) -> Answer<Option<Roots>> {
        self.signed_in()?;
        let id = checked_name(&account)?;
        if let Some(now) = self
            .entry(&RootsTable::with_service(CONTACTS), account.clone(), id)
            .roots
        {
            if now.version == version {
                return Ok(Some(now));
            }
        }
        Ok(HistoryTable::with_service(CONTACTS)
            .get_index_pk()
            .get(&(id, version))
            .map(|row| Roots {
                account,
                version: row.version,
                suite: row.suite as u32,
                enc_root: psio::hex::to_hex_lower(&row.enc_root),
                sig_root: psio::hex::to_hex_lower(&row.sig_root),
                set_at: row.set_at,
                replaced_at: row.replaced_at,
            }))
    }
}

// One output per input, in the same order. A version of zero in
// the request asks for just the current key. Each absent key has
// version zero and an empty byte vector. An empty list is valid and
// can start a public event stream without disclosing any lookups.
type KeyRequest = (u64, u64, u32);
type KeyReply = (u64, u64, u32, Vec<u8>, u32, Vec<u8>);

fn signing_keys(body: &[u8]) -> Option<Vec<KeyReply>> {
    // Bound decoding as well as work. Each tuple has 20 bytes of
    // integers plus its PSSZ record framing and list offset.
    if body.len() > MAX_ACCOUNTS * 32 {
        return None;
    }
    let requests = psio::from_pssz::<Vec<KeyRequest>>(body).ok()?;
    if requests.len() > MAX_ACCOUNTS {
        return None;
    }
    if requests.is_empty() {
        return Some(Vec::new());
    }
    let roots = RootsTable::with_service(CONTACTS).get_index_pk();
    let history = HistoryTable::with_service(CONTACTS).get_index_pk();
    // Several messages can cite the same key or different versions
    // of it. Derive a key once per request, never cache across blocks.
    let mut cache = std::collections::BTreeMap::new();
    let mut lookup = |account: u64, app: u64, version: u32| {
        cache
            .entry((account, app, version))
            .or_insert_with(|| {
                if account == 0 || app == 0 {
                    return None;
                }
                let id = AccountNumber::new(account);
                let (v, suite, root) = if version == 0 {
                    let row = roots.get(&id)?;
                    (row.version, row.suite, row.sig_root)
                } else {
                    let row = history.get(&(id, version))?;
                    (row.version, row.suite, row.sig_root)
                };
                let key = crate::directory::app_signing_key(suite, &root, app)?;
                Some((v, key))
            })
            .map(|(v, key)| (v, key.to_vec()))
            .unwrap_or_default()
    };
    let mut out = Vec::with_capacity(requests.len());
    for (who, app, requested) in requests {
        let (current, key) = lookup(who, app, 0);
        let (old, previous) = if requested > 0 && requested < current {
            lookup(who, app, requested)
        } else {
            (0, Vec::new())
        };
        out.push((who, app, current, key, old, previous));
    }
    Some(out)
}

fn public_reply(status: u16, body: Vec<u8>) -> HttpReply {
    // Supervisor reads these public results across application origins.
    let mut headers = allow_cors_with_origin("*");
    headers.push(HttpHeader::new("Cache-Control", "no-store"));
    HttpReply {
        status,
        contentType: "application/octet-stream".into(),
        body,
        headers,
    }
}

pub(crate) fn binary(request: &HttpRequest) -> Option<HttpReply> {
    // The supervisor uses /graphql with a binary media type. Native clients
    // may also use the same PSSZ bytes on the dedicated routes.
    if request.method == "POST"
        && (request.path() == "/signing-keys"
            || (request.path() == "/graphql"
                && request.contentType == "application/x-psibase-signing-keys"))
    {
        return Some(match signing_keys(&request.body) {
            Some(rows) => public_reply(200, psio::to_pssz(&rows)),
            None => public_reply(400, Vec::new()),
        });
    }
    if request.method == "POST"
        && (request.path() == "/verify-app"
            || (request.path() == "/graphql"
                && request.contentType == "application/x-psibase-verify-app"))
    {
        type Check = (
            AccountNumber,
            AccountNumber,
            u32,
            Vec<u8>,
            [u8; 32],
            Vec<u8>,
        );
        let status = if request.body.len() <= 400 {
            match psio::from_pssz::<Check>(&request.body) {
                Ok((who, app, v, context, digest, sig)) => {
                    crate::directory::verify_statement(who, app, v, &context, &digest, &sig)
                }
                Err(_) => 0,
            }
        } else {
            0
        };
        return Some(public_reply(200, psio::to_pssz(&status)));
    }
    None
}

/// A request routed through another app cannot assume this account.
pub(crate) fn viewer(request: &HttpRequest, user: Option<AccountNumber>) -> Option<AccountNumber> {
    let user = user?;
    if get_sender() != http_server::SERVICE
        || request.headers.iter().any(|h| h.matches("X-Psibase-Via"))
    {
        return None;
    }
    let root = http_server::Wrapper::call().rootHost(request.host.clone());
    request
        .host
        .eq_ignore_ascii_case(&format!("contacts.{}", root.to_string_lossy()))
        .then_some(user)
}
