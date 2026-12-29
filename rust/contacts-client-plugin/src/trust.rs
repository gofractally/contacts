//! Contacts holds this device-local choice separately from nickname resolution.
//! A granted plugin gets one yes/no answer, never the list or the underlying row.
use super::*;

fn caller(nested: bool) -> Result<(String, String)> {
    let app = other_app()?;
    if account_name(&app).as_ref() != Some(&app) || (!nested && host::origin() != app) {
        return Err(Error::new("Open the permission from the requesting app."));
    }
    Ok((app, signed_in()?))
}

// A slash cannot occur in an account, so this grant cannot authorize resolve().
fn key(app: &str) -> String {
    format!("{app}/trust")
}

pub(super) fn is_request(id: &str) -> bool {
    id.rsplit_once("-trust-").is_some_and(|(app, time)| {
        account_name(app).as_deref() == Some(app) && time.parse::<u64>().is_ok()
    })
}

async fn grant(app: &str) -> Result<Option<Permission>> {
    let k = key(app);
    Ok(Table::<Permission>::new()
        .get(&k)
        .await?
        .filter(|row| row.app == k && row.what == what::TRUST))
}

pub(super) async fn allowed() -> Result<bool> {
    // Read-only status checks may be part of moderation in another app.
    let (app, user) = caller(true)?;
    Ok(grant(&app).await?.is_some() && user == host::user())
}

pub(super) async fn contains(account: String) -> Result<bool> {
    let (app, user) = caller(true)?;
    if account.len() > 64 || account_name(&account).as_deref() != Some(account.as_str()) {
        return Ok(false);
    }
    let Some(before) = grant(&app).await? else {
        return Ok(false);
    };
    // Exact primary-key presence only. Do not decode the private contents,
    // search nicknames, enumerate contacts or contact the network.
    let present = host::proxy()
        .table_get("Contact".to_string(), psio::to_key(&account))
        .await?
        .is_some();
    // Handle a revocation while the lookup was outstanding.
    Ok(present
        && !blocked::includes(&user, &account).await?
        && grant(&app).await?.as_ref() == Some(&before)
        && user == host::user())
}

pub(super) async fn request() -> Result<bool> {
    // A nested moderation call must never prompt or consume a refusal.
    let (app, user) = caller(false)?;
    let current = grant(&app).await?;
    if user != host::user() {
        return Err(Error::new("Account changed."));
    }
    if current.is_some() {
        return Ok(true);
    }
    // A resumed request after "Not now" must finish without opening a new prompt.
    if state(|s| s.refused.remove(&key(&app))) {
        return Ok(false);
    }
    Err(ask_user(&app, what::TRUST, "", "Review contact membership access").await?)
}

pub(super) async fn decide(id: String, allow: bool) -> Result<()> {
    let user = mine()?;
    let requests = Table::<Asked>::new();
    let missing = || Error::new("This request is no longer waiting.");
    let row = requests
        .get(&id)
        .await?
        .filter(|r| {
            r.id == id
                && r.app == r.origin
                && r.what == what::TRUST
                && account_name(&r.app).as_ref() == Some(&r.app)
                && r.id.starts_with(&format!("{}-trust-", r.app))
        })
        .ok_or_else(missing)?;
    if user != host::user() || !requests.erase_if(&id, &row).await? {
        return Err(missing());
    }
    wrote(|h| {
        h.asked.remove(&id);
    });
    if allow {
        let permission = Permission {
            app: key(&row.app),
            what: what::TRUST.to_string(),
            since: pcp::now_ms() / 1000,
        };
        if user != host::user() {
            return Err(missing());
        }
        Table::<Permission>::new().put(&permission).await?;
        state(|s| s.refused.remove(&key(&row.app)));
        wrote(|h| {
            h.permissions.insert(permission.app.clone(), permission);
        });
    } else {
        state(|s| s.refused.insert(key(&row.app)));
    }
    host::dismiss(id.clone()).await?;
    // A standalone approval page returns to the requesting app. Home resumes the caller itself.
    let _ = host::dismiss_to(id, row.app, "/".to_string()).await;
    Ok(())
}
