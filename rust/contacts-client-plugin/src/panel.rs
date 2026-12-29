//! The contact card is a view, not a second settings store. The provider
//! sees just an account number spelling, never the contact record.
use super::*;
use api::contact_settings::{self as cs, Edit, Schema, Snapshot};

fn provider(app: &str) -> Result<()> {
    if app == api::SERVICE
        || app == envelope::HOST
        || app.is_empty()
        || app.len() > 24
        || app.starts_with("x-")
        || !app.as_bytes()[0].is_ascii_lowercase()
        || app.ends_with('-')
        || app.contains("--")
        || !app
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        || account_name(app).as_deref() != Some(app)
    {
        return Err(Error::new("Choose a settings provider by its app account."));
    }
    Ok(())
}
fn same(user: &str) -> Result<()> {
    if host::user() != user {
        return Err(Error::new("Account changed."));
    }
    Ok(())
}
// Discovery and membership are independent of access to an opened card.
// The immediate caller can never nominate itself for this permission.
fn key(app: &str) -> String {
    format!("{app}/{}", what::ANNOTATE)
}
async fn permission(user: &str, app: &str) -> Result<Option<Permission>> {
    provider(app)?;
    let id = key(app);
    let row = Table::<Permission>::new().get(&id).await?;
    same(user)?;
    Ok(row.filter(|p| {
        p.app == id && matches!(p.what.as_str(), what::ANNOTATE | what::ANNOTATE_BLOCKS)
    }))
}
pub(super) async fn blocks_allowed(user: &str, app: &str) -> Result<bool> {
    Ok(permission(user, app)
        .await?
        .is_some_and(|p| p.what == what::ANNOTATE_BLOCKS))
}
pub async fn access(app: &str) -> Result<bool> {
    let user = mine()?;
    let (_, checks, _) = declaration(app).await?;
    Ok(permission(&user, app)
        .await?
        .is_some_and(|p| (p.what == what::ANNOTATE_BLOCKS) == checks))
}
pub async fn allow(app: &str, enabled: bool, checks: bool) -> Result<bool> {
    let user = mine()?;
    provider(app)?;
    let id = key(app);
    let table = Table::<Permission>::new();
    let before = permission(&user, app).await?;
    let scope = if checks {
        what::ANNOTATE_BLOCKS
    } else {
        what::ANNOTATE
    };
    if enabled && declaration(app).await?.1 != checks {
        return Err(Error::new(
            "App permissions changed. Review the request again.",
        ));
    }
    same(&user)?;
    if (!enabled && before.is_none())
        || (enabled && before.as_ref().is_some_and(|p| p.what == scope))
    {
        return Ok(enabled);
    }
    let row = Permission {
        app: id.clone(),
        what: scope.into(),
        since: pcp::now_ms() / 1000,
    };
    let changed = if enabled {
        table.put_if(&row, before.as_ref()).await?
    } else {
        table
            .erase_if(
                &id,
                before
                    .as_ref()
                    .ok_or_else(|| Error::new("Missing card permission."))?,
            )
            .await?
    };
    same(&user)?;
    if !changed {
        return Err(Error::new("Card permission changed. Review it again."));
    }
    wrote(|h| {
        if enabled {
            h.permissions.insert(id, row);
        } else {
            h.permissions.remove(&id);
        }
    });
    Ok(enabled)
}
async fn authorized(user: &str, app: &str) -> Result<()> {
    if !access(app).await? {
        return Err(Error::new(
            "Card access is off. Review the app permission in Contacts.",
        ));
    }
    same(user)?;
    Ok(())
}
async fn selected(user: &str, app: &str, account: &String) -> Result<()> {
    if account_name(account).as_ref() != Some(account)
        || (account != user && Table::<Kept>::new().get(account).await?.is_none())
    {
        return Err(Error::new("Select a saved contact or My card."));
    }
    authorized(user, app).await
}
fn remote(app: &str) -> Remote {
    Remote::to(app).timeout(5000)
}
fn decode<T: psio::pssz::PsszUnpack<psio::Pssz> + psio::pssz::PsszPack<psio::Pssz>>(
    bytes: &[u8],
) -> Result<T> {
    if bytes.len() > cs::MAX_WIRE {
        return Err(Error::new("Settings response too large."));
    }
    Ok(psio::from_pssz(bytes)?)
}
pub async fn providers() -> Result<Vec<String>> {
    let user = mine()?;
    // No provider or contact is addressed while enumerating installed apps.
    let result = Remote::new(envelope::HOST)
        .call_raw("contact_providers", psio::to_pssz(&()))
        .await;
    same(&user)?;
    let mut providers = Vec::new();
    if let Ok(bytes) = result {
        for app in decode::<Vec<String>>(&bytes)? {
            if provider(&app).is_ok() && !providers.contains(&app) {
                providers.push(app);
                if providers.len() == 200 {
                    break;
                }
            }
        }
    }
    Ok(providers)
}
thread_local! { static INVENTORY: Signal = Signal::new(); }
pub(super) fn changed() {
    INVENTORY.with(Signal::notify_all);
    announce();
}
/// PSSZ metadata only. No card, address or account ID is part of discovery.
pub async fn actions() -> Result<Live> {
    let user = mine()?;
    let signal = INVENTORY.with(Signal::clone);
    loop {
        let next = signal.wait();
        let answer = Remote::new(envelope::HOST)
            .call_raw("contact_actions", psio::to_pssz(&())).await?;
        same(&user)?;
        if answer.len()>65536 {return Err(Error::new("Too many card actions."));}
        pcp::rt::next(psio::to_pssz(&Live{block:0,pending:false,followed:true,answer}))?;
        next.await;
        same(&user)?;
    }
}
pub async fn inventory() -> Result<Live> {
    let user = mine()?;
    let signal = INVENTORY.with(Signal::clone);
    loop {
        let next = signal.wait();
        let apps = providers().await?;
        same(&user)?;
        pcp::rt::next(psio::to_pssz(&Live {
            block: 0,
            pending: false,
            followed: true,
            answer: psio::to_pssz(&apps),
        }))?;
        next.await;
        same(&user)?;
    }
}
async fn declaration(app: &str) -> Result<(String, bool, Schema)> {
    let user = mine()?;
    provider(app)?;
    let bytes = Remote::new(envelope::HOST)
        .call_raw("contact_declaration", psio::to_pssz(&(app,)))
        .await?;
    same(&user)?;
    let entry: (String, bool, Schema) = decode(&bytes)?;
    entry.2.check()?;
    Ok(entry)
}
pub async fn schema(app: &str) -> Result<Schema> {
    Ok(declaration(app).await?.2)
}
// A stale client must never interpret a different version's fields.
async fn checked_schema(app: &str) -> Result<Schema> {
    let user = mine()?;
    let expected = schema(app).await?;
    let bytes = remote(app)
        .call_raw("contact_schema", psio::to_pssz(&()))
        .await?;
    same(&user)?;
    let schema: Schema = decode(&bytes)?;
    if schema != expected {
        return Err(Error::new(
            "This app has changed. Refresh it before opening its controls.",
        ));
    }
    Ok(schema)
}
pub async fn save(app: &str, edit: Edit) -> Result<Snapshot> {
    let user = mine()?;
    authorized(&user, app).await?;
    let schema = checked_schema(app).await?;
    schema.validate_edit(&edit)?;
    selected(&user, app, &edit.account).await?;
    let answer = remote(app)
        .call_raw("set_contact_setting", psio::to_pssz(&(&edit,)))
        .await?;
    selected(&user, app, &edit.account).await?;
    let state: Snapshot = decode(&answer)?;
    schema.validate(&state)?;
    Ok(state)
}
pub async fn web(request: Vec<u8>) -> Result<Vec<u8>> {
    mine()?;
    if request.len() > 1024 {
        return Err(Error::new("Settings request too large."));
    }
    match request.split_first() {
        Some((0, [])) => Ok(psio::to_pssz(&providers().await?)),
        Some((1, body)) => Ok(psio::to_pssz(
            &schema(&psio::from_pssz::<String>(body)?).await?,
        )),
        Some((2, body)) => {
            let (app, edit): (String, Edit) = psio::from_pssz(body)?;
            Ok(psio::to_pssz(&save(&app, edit).await?))
        }
        Some((3, body)) => Ok(psio::to_pssz(
            &access(&psio::from_pssz::<String>(body)?).await?,
        )),
        Some((4, body)) => {
            let (name, blocks, _) = declaration(&psio::from_pssz::<String>(body)?).await?;
            Ok(psio::to_pssz(&(name, blocks)))
        }
        _ => Err(Error::new("Unknown contact card operation.")),
    }
}
pub async fn watch(query: &[u8]) -> Result<Live> {
    use std::future::{poll_fn, Future};
    use std::pin::Pin;
    use std::task::Poll;
    let user = mine()?;
    if query.len() > 192 {
        return Err(Error::new("Invalid settings watch."));
    }
    let (app, account): (String, String) = psio::from_pssz(query)?;
    authorized(&user, &app).await?;
    let schema = checked_schema(&app).await?;
    selected(&user, &app, &account).await?;
    // This stream is owned by the caller's task. Closing the card, changing
    // users or withdrawing the query drops the provider subscription too.
    let mut stream = pcp::live::open(&app, cs::live_query(&account));
    let signal = CHANGED.with(Signal::clone);
    loop {
        let mut wake = signal.wait();
        let mut item = stream.next();
        let next = poll_fn(|cx| {
            if Pin::new(&mut wake).poll(cx).is_ready() {
                return Poll::Ready(None);
            }
            Pin::new(&mut item).poll(cx).map(Some)
        })
        .await;
        selected(&user, &app, &account).await?;
        if let Some(result) = next {
            let message = result.ok_or_else(|| Error::new("Settings stream closed."))??;
            let values: Snapshot = decode(&message.answer)?;
            schema.validate(&values)?;
            pcp::rt::next(psio::to_pssz(&Live {
                block: 0,
                pending: false,
                followed: true,
                answer: psio::to_pssz(&values),
            }))?;
        }
    }
}
