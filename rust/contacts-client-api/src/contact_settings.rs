//! Optional client-plugin convention for local, per-person controls.
//! This single portable module works in pinned PsiDE projects. Provider
//! methods are exported with a normal interface tag and the contract-2
//! live method. UI and CLI consume the very same PSSZ snapshots.
#![allow(dead_code)]
use psibase_client_plugin::{
    self as pcp, envelope, host, live::Live, Error, Result, Signal, Table,
};
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};
use std::collections::{BTreeMap, BTreeSet};
use std::future::Future;

pub const VERSION: u32 = 1;
pub const TOGGLE: u8 = 1;
pub const SLIDER: u8 = 2;
pub const TEXT: u8 = 3;
pub const CHOICE: u8 = 4;
pub const STATUS: u8 = 5;
pub const METRIC: u8 = 6;
pub const LINK: u8 = 7;
pub const LIVE: &[u8; 4] = b"CS01";
pub const PANEL: &[u8; 4] = b"CA01";
pub const MAX_WIRE: usize = 32 * 1024;
macro_rules! record { ($name:ident{$($k:ident:$t:ty),*$(,)?})=>{
    #[derive(Clone,Default,Debug,PartialEq,Eq,PsszPack,PsszUnpack,ToPsszSchema,JsonText)]
    pub struct $name { $(pub $k:$t),* }
}}
pub use ContactSettingField as Field;
record!(ContactSettingField {id:u32,kind:u8,label:String,help:String,min:i32,max:i32,step:u32,choices:Vec<String>});
pub use ContactSettingSchema as Schema;
record!(ContactSettingSchema {version:u32,fields:Vec<Field>});
pub use ContactSettingValue as Value;
record!(ContactSettingValue {
    id: u32,
    inherited: bool,
    number: i32,
    text: String
});
pub use ContactSettingSnapshot as Snapshot;
record!(ContactSettingSnapshot {revision:u64,values:Vec<Value>});
pub use ContactSettingEdit as Edit;
record!(ContactSettingEdit {
    account: String,
    revision: u64,
    value: Value
});
impl Value {
    pub fn number(id: u32, number: i32) -> Self {
        Self {
            id,
            number,
            inherited: true,
            ..Default::default()
        }
    }
    pub fn text(id: u32, text: impl Into<String>) -> Self {
        Self {
            id,
            text: text.into(),
            inherited: true,
            ..Default::default()
        }
    }
}
impl Snapshot {
    pub fn number(&self, id: u32) -> i32 {
        self.values
            .iter()
            .find(|x| x.id == id)
            .map_or(0, |v| v.number)
    }
    pub fn text(&self, id: u32) -> &str {
        self.values
            .iter()
            .find(|x| x.id == id)
            .map_or("", |v| v.text.as_str())
    }
}
pcp::interface! {
    pub trait Api = "contact.settings" {
        fn contact_schema()->Schema;
        fn contact_settings(account:String)->Snapshot;
        fn set_contact_setting(edit:Edit)->Snapshot;
    }
}

pub fn watch_query(app: &str, account: &str) -> Vec<u8> {
    [PANEL.as_slice(), &psio::to_pssz(&(app, account))].concat()
}
pub fn live_query(account: &str) -> Vec<u8> {
    [LIVE.as_slice(), account.as_bytes()].concat()
}
pub fn handles(method: &str, body: &[u8]) -> bool {
    matches!(
        method,
        "contact_schema" | "contact_settings" | "set_contact_setting"
    ) || (method == "live"
        && body.len() <= 96
        && psio::from_pssz::<(Vec<u8>,)>(body).is_ok_and(|(q,)| q.starts_with(LIVE)))
}
fn invalid() -> Error {
    Error::new("Invalid contact setting or unsupported control.")
}
pub fn stale() -> Error {
    Error::new("This setting changed. Review the latest value and try again.")
}
pub fn account_id(name: &str) -> Result<u64> {
    pcp::AccountNumber::from_text(name)
        .map(|a| a.value)
        .ok_or_else(invalid)
}
fn plain(text: &str, limit: usize) -> bool {
    text.len() <= limit
        && !text.chars().any(|c| {
            c.is_control()
                || matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}'|'\u{2028}'|'\u{2029}')
        })
}
pub fn valid_path(s: &str) -> bool {
    s.starts_with('/')
        && !s.starts_with("//")
        && s.len() <= 256
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"/_.#?&=+-".contains(&b))
        && !s.split('/').any(|x| x == ".." || x == ".")
}
impl Schema {
    pub fn check(&self) -> Result<()> {
        let mut seen = BTreeSet::new();
        if self.version != VERSION
            || self.fields.is_empty()
            || self.fields.len() > 16
            || psio::to_pssz(self).len() > MAX_WIRE
        {
            return Err(invalid());
        }
        for f in &self.fields {
            if f.id == 0
                || !seen.insert(f.id)
                || !plain(&f.label, 80)
                || f.label.trim().is_empty()
                || !plain(&f.help, 280)
                || (f.kind != CHOICE && !f.choices.is_empty())
            {
                return Err(invalid());
            }
            match f.kind {
                TOGGLE | STATUS | LINK => {}
                SLIDER | METRIC
                    if f.min < f.max
                        && (f.kind == METRIC
                            || (f.step > 0
                                && (i64::from(f.max) - i64::from(f.min)) % i64::from(f.step)
                                    == 0)) => {}
                TEXT if (1..=280).contains(&f.max) => {}
                CHOICE
                    if (2..=16).contains(&f.choices.len())
                        && f.choices
                            .iter()
                            .all(|x| !x.trim().is_empty() && plain(x, 80)) => {}
                _ => return Err(invalid()),
            }
        }
        Ok(())
    }
    fn check_value(&self, v: &Value, edit: bool) -> Result<()> {
        let f = self
            .fields
            .iter()
            .find(|x| x.id == v.id)
            .ok_or_else(invalid)?;
        if edit && !matches!(f.kind, TOGGLE | SLIDER | TEXT | CHOICE) {
            return Err(Error::new("This field is read only."));
        }
        if edit && v.inherited {
            return if v.number == 0 && v.text.is_empty() {
                Ok(())
            } else {
                Err(invalid())
            };
        }
        let n = v.number;
        if match f.kind {
            TEXT => n == 0 && plain(&v.text, f.max as usize),
            STATUS => n == 0 && plain(&v.text, 280),
            LINK => n == 0 && valid_path(&v.text),
            TOGGLE => v.text.is_empty() && (0..=1).contains(&n),
            SLIDER => {
                v.text.is_empty()
                    && (f.min..=f.max).contains(&n)
                    && f.step != 0
                    && (i64::from(n) - i64::from(f.min)) % i64::from(f.step) == 0
            }
            METRIC => v.text.is_empty() && (f.min..=f.max).contains(&n),
            CHOICE => v.text.is_empty() && (n as usize) < f.choices.len(),
            _ => false,
        } {
            Ok(())
        } else {
            Err(invalid())
        }
    }
    pub fn validate(&self, s: &Snapshot) -> Result<()> {
        if s.values.len() != self.fields.len() {
            return Err(invalid());
        }
        let mut ids = BTreeSet::new();
        for v in &s.values {
            if !ids.insert(v.id) {
                return Err(invalid());
            }
            self.check_value(v, false)?;
        }
        Ok(())
    }
    pub fn validate_edit(&self, e: &Edit) -> Result<()> {
        account_id(&e.account)?;
        self.check_value(&e.value, true)
    }
}

thread_local! {static CHANGED:Signal=Signal::new();}
/// Use also when an app-native edit or derived status changes.
pub fn changed() {
    CHANGED.with(Signal::notify_all)
}
fn session() -> Result<(String, String)> {
    let user = host::user();
    if user.is_empty() {
        return Err(Error::new("Sign in first."));
    }
    Ok((host::chain(), user))
}
fn current(owner: &(String, String)) -> Result<()> {
    if &session()? != owner {
        return Err(Error::new("Account changed."));
    }
    Ok(())
}
fn allowed(service: &str, origin: &str, sender: &str) -> bool {
    (origin == "contacts" && sender == "contacts")
        || (origin == service && sender == envelope::view_address(service))
}

/// Dispatch before the application's normal methods, leaving other live
/// queries untouched. Callbacks must only inspect this app's local state.
pub async fn dispatch<R, W>(
    method: &str,
    body: &[u8],
    schema: fn() -> Schema,
    read: fn(String) -> R,
    write: fn(Edit) -> W,
) -> Result<Vec<u8>>
where
    R: Future<Output = Result<Snapshot>>,
    W: Future<Output = Result<Snapshot>>,
{
    if !allowed(&host::service(), &host::origin(), &host::sender()) {
        return Err(Error::new(
            "Open this setting in Contacts or in its own app.",
        ));
    }
    let owner = session()?;
    if body.len() > 1024 {
        return Err(invalid());
    }
    let schema = schema();
    schema.check()?;
    let state = match method {
        "contact_schema" => {
            let (): () = psio::from_pssz(body)?;
            return Ok(psio::to_pssz(&schema));
        }
        "contact_settings" => {
            let (account,): (String,) = psio::from_pssz(body)?;
            account_id(&account)?;
            read(account).await?
        }
        "set_contact_setting" => {
            let (edit,): (Edit,) = psio::from_pssz(body)?;
            schema.validate_edit(&edit)?;
            let answer = write(edit).await?;
            changed();
            answer
        }
        "live" => {
            let (q,): (Vec<u8>,) = psio::from_pssz(body)?;
            let account = std::str::from_utf8(q.strip_prefix(LIVE).ok_or_else(invalid)?)
                .map_err(|_| invalid())?
                .to_string();
            account_id(&account)?;
            let signal = CHANGED.with(Signal::clone);
            let result: Live = pcp::live::serve(&signal, || async {
                current(&owner)?;
                let s = read(account.clone()).await?;
                current(&owner)?;
                schema.validate(&s)?;
                Ok(Live {
                    block: 0,
                    pending: false,
                    followed: true,
                    answer: psio::to_pssz(&s),
                })
            })
            .await?;
            return Ok(psio::to_pssz(&result));
        }
        _ => return Err(invalid()),
    };
    current(&owner)?;
    schema.validate(&state)?;
    Ok(psio::to_pssz(&state))
}

// Optional storage helper. Each application owns the same table name in
// its own (chain, user, service) namespace. Only overrides are persisted.
// Reset retains a revision so a stale write cannot resurrect an old row.
record!(Stored{account:u64,revision:u64,values:Vec<Value>});
pcp::table!(Stored as "ContactSettings",persistent,u64,|row|row.account);
fn effective(row: Option<&Stored>, mut defaults: Vec<Value>) -> Snapshot {
    if let Some(r) = row {
        for v in &mut defaults {
            if let Some(x) = r.values.iter().find(|x| x.id == v.id) {
                *v = x.clone();
            }
        }
    }
    Snapshot {
        revision: row.map_or(0, |r| r.revision),
        values: defaults,
    }
}
pub async fn load_local(account: &str, defaults: Vec<Value>) -> Result<Snapshot> {
    let owner = session()?;
    let row = Table::<Stored>::new().get(&account_id(account)?).await?;
    current(&owner)?;
    Ok(effective(row.as_ref(), defaults))
}
pub async fn save_local(edit: Edit, defaults: Vec<Value>) -> Result<Snapshot> {
    let owner = session()?;
    let account = account_id(&edit.account)?;
    let table = Table::<Stored>::new();
    let old = table.get(&account).await?;
    current(&owner)?;
    let mut row = old.clone().unwrap_or(Stored {
        account,
        ..Default::default()
    });
    if row.revision != edit.revision {
        return Err(stale());
    }
    row.values.retain(|v| v.id != edit.value.id);
    if !edit.value.inherited {
        row.values.push(edit.value);
    }
    row.revision = row.revision.checked_add(1).ok_or_else(stale)?;
    if !table.put_if(&row, old.as_ref()).await? {
        return Err(stale());
    }
    current(&owner)?;
    Ok(effective(Some(&row), defaults))
}
/// Bulk reads for a provider's own inbox or notification renderer.
pub async fn all_local() -> Result<BTreeMap<u64, Snapshot>> {
    let owner = session()?;
    let mut out = BTreeMap::new();
    let mut page = pcp::Page::first(pcp::page::MAX_PAGE);
    loop {
        let rows = Table::<Stored>::new().range(page).await?;
        current(&owner)?;
        for row in rows.nodes() {
            if !row.values.is_empty() {
                out.insert(
                    row.account,
                    Snapshot {
                        revision: row.revision,
                        values: row.values.clone(),
                    },
                );
            }
        }
        if !rows.page_info.has_next_page {
            break;
        }
        page = pcp::Page::after(pcp::page::MAX_PAGE, rows.page_info.end_cursor);
    }
    Ok(out)
}
