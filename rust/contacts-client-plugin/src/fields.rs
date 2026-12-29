//! Direct, revocable, read-only grants for a specific field on a specific
//! saved contact. No field permission implies membership or nickname search
//! rights elsewhere. Never expose the local row, other apps' values, or a list.
use super::*;
fn key(app: &str, account: &str, field: &str) -> Result<String> {
    if !matches!(field, "nickname" | "note" | "added_at")
        || account.len() > 64
        || account_name(account).as_deref() != Some(account)
        || account_name(app).as_deref() != Some(app)
    {
        return Err(Error::new("Choose one supported contact field."));
    }
    Ok(format!("{app}/field/{account}/{field}"))
}
fn caller() -> Result<(String, String)> {
    let app = other_app()?;
    if host::origin() != app {
        return Err(Error::new("Open this permission from the requesting app."));
    }
    Ok((app, signed_in()?))
}
fn same(user: &str) -> Result<()> {
    if user != host::user() {
        return Err(Error::new("Account changed."));
    }
    Ok(())
}
async fn grant(k: &String) -> Result<Option<Permission>> {
    Ok(Table::<Permission>::new()
        .get(k)
        .await?
        .filter(|p| p.app == *k && p.what == what::FIELD))
}
pub async fn allowed(account: &str, field: &str) -> Result<bool> {
    let (app, user) = caller()?;
    let permission = grant(&key(&app, account, field)?).await?;
    same(&user)?;
    Ok(permission.is_some())
}
pub async fn read(account: String, field: String) -> Result<Option<String>> {
    let (app, user) = caller()?;
    let k = key(&app, &account, &field)?;
    let Some(before) = grant(&k).await? else {
        same(&user)?;
        if state(|s| s.refused.contains(&k)) {
            return Err(Error::of(
                kind::DECLINED,
                "Contact field access was declined.",
            ));
        }
        // Do not reveal whether the record exists before consent.
        return Err(ask_user(
            &app,
            what::FIELD,
            &format!("{account}\n{field}"),
            &format!("whether {app} may read {field} for @{account} is yours to decide"),
        )
        .await?);
    };
    same(&user)?;
    let contact = Table::<Kept>::new().get(&account).await?;
    if grant(&k).await?.as_ref() != Some(&before) {
        return Err(Error::new("Permission was revoked."));
    }
    same(&user)?;
    Ok(contact.map(|row| match field.as_str() {
        "nickname" => row.nickname,
        "note" => row.note,
        _ => row.added_at.to_string(),
    }))
}
pub async fn decide(row: Asked, allow: bool) -> Result<()> {
    let user = mine()?;
    let (account, field) = row
        .text
        .split_once('\n')
        .ok_or_else(|| Error::new("Invalid field request."))?;
    let k = key(&row.app, account, field)?;
    if row.origin != row.app || row.what != what::FIELD {
        return Err(Error::new("Invalid field request."));
    }
    if allow && held(|h| h.row(account).is_none()) {
        return Err(Error::new("No saved contact. Decline this request."));
    }
    let mut erase = Table::<Asked>::new().erasure(&row.id);
    erase.check = true;
    erase.expect = Some(psio::to_pssz(&row));
    let mut changes = vec![erase];
    let permission = Permission {
        app: k.clone(),
        what: what::FIELD.to_string(),
        since: pcp::now_ms() / 1000,
    };
    if allow {
        let contact = Table::<Kept>::new()
            .get(&account.to_string())
            .await?
            .ok_or_else(|| Error::new("Contact removed."))?;
        let mut guard = Table::<Kept>::new().write(&contact);
        guard.check = true;
        guard.expect = guard.value.clone();
        let mut put = Table::<Permission>::new().write(&permission);
        put.check = true;
        changes.extend([guard, put]);
    }
    same(&user)?;
    if !host::proxy().table_apply(changes).await? {
        return Err(Error::new(
            "The contact, request or permission changed. Ask again.",
        ));
    }
    same(&user)?;
    state(|s| {
        if allow {
            s.refused.remove(&k)
        } else {
            s.refused.insert(k.clone())
        }
    });
    wrote(|h| {
        h.asked.remove(&row.id);
        if allow {
            h.permissions.insert(k, permission);
        }
    });
    host::dismiss(row.id).await
}
pub fn belongs(permission: &Permission, account: &str) -> bool {
    permission.what == what::FIELD && permission.app.split('/').nth(2) == Some(account)
}
