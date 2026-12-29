//! One decision releases one projection of the signed-in user's own card.
//! Never call app_open on another app's behalf. Prepare the selected values
//! only while the Contacts view is foregrounded. A direct retry can consume
//! this in-memory result once. A host restart loses the grant.
use super::*;
use api::cards::{DeviceCard, SharedDetails};

const TTL: u32 = 60_000;
struct Once {
    text: String,
    user: String,
    chain: String,
    at: u64,
    answer: Option<(u64, SharedDetails)>,
}
thread_local! {static ONCE:RefCell<BTreeMap<String,Once>>=RefCell::new(BTreeMap::new());}
pub(super) fn forget() {
    ONCE.with(|o| o.borrow_mut().clear());
}
fn bad() -> Error {
    Error::new("Choose name, phone, email or address and give a short purpose.")
}
fn signature(fields: &[String], purpose: &str) -> Result<String> {
    if fields.is_empty()
        || fields.len() > 4
        || !private::valid(purpose, 160, false)
        || purpose.trim().is_empty()
    {
        return Err(bad());
    }
    let mut keys = vec![];
    for key in ["name", "phone", "email", "address"] {
        if fields.iter().any(|s| s == key) {
            keys.push(key)
        }
    }
    if keys.len() != fields.len() {
        return Err(bad());
    }
    Ok(format!("{}\n{}", keys.join(","), purpose.trim()))
}
fn project(text: &str, c: &DeviceCard) -> Result<SharedDetails> {
    let (groups, purpose) = text.split_once('\n').ok_or_else(bad)?;
    let fields: Vec<_> = groups.split(',').map(str::to_string).collect();
    if signature(&fields, purpose)? != text {
        return Err(bad());
    }
    let mut out = SharedDetails::default();
    for field in fields {
        match field.as_str() {
            "name" if !c.name.is_empty() => out.name = c.name.clone(),
            "email" if !c.email.is_empty() => out.email = c.email.clone(),
            "phone" if !c.phone.is_empty() => out.phone = c.phone.clone(),
            "address" if !c.street.is_empty() => {
                out.street = c.street.clone();
                out.city = c.city.clone();
                out.region = c.region.clone();
                out.postal = c.postal.clone();
                out.country = c.country.clone();
            }
            _ => {
                return Err(Error::new(
                    "Fill in the requested details on My card before sharing.",
                ))
            }
        }
    }
    Ok(out)
}
pub(super) async fn request(fields: Vec<String>, purpose: String) -> Result<SharedDetails> {
    let app = other_app()?;
    if host::origin() != app || account_name(&app).as_ref() != Some(&app) {
        return Err(Error::new(
            "Request your customer's details directly from your app.",
        ));
    }
    let user = signed_in()?;
    let text = signature(&fields, &purpose)?;
    let chain = host::chain();
    let now = pcp::now_ms();
    let grant = ONCE.with(|cache| {
        let mut cache = cache.borrow_mut();
        cache.retain(|_, g| {
            g.user == user && g.chain == chain && g.at <= now && now - g.at < u64::from(TTL)
        });
        // A changed purpose or selection cannot substitute for the user's decision.
        cache.remove(&app).filter(|g| g.text == text)
    });
    if let Some(decision) = grant {
        let Some((revision, answer)) = decision.answer else {
            return Err(Error::of(
                kind::DECLINED,
                "Contact details were not shared.",
            ));
        };
        // Check for a deletion, edit or account change between approval and retry.
        let row = private::row(&user, &user).await?;
        if row.is_some_and(|r| r.revision == revision && !r.sealed.is_empty())
            && now <= pcp::now_ms()
            && pcp::now_ms().saturating_sub(decision.at) < u64::from(TTL)
            && host::chain() == chain
        {
            return Ok(answer);
        }
        return Err(Error::new(
            "The approval expired or My card changed. Ask again.",
        ));
    }
    Err(ask_user(
        &app,
        what::DETAILS,
        &text,
        &format!("Review the details requested by {app}"),
    )
    .await?)
}
fn waiting() -> Error {
    Error::new("That request is no longer waiting.")
}
pub(super) async fn approve(user: &str, id: &str, revision: u64) -> Result<()> {
    let row = Table::<Asked>::new()
        .get(&id.to_string())
        .await?
        .ok_or_else(waiting)?;
    if row.id != id || row.what != what::DETAILS || row.origin != row.app {
        return Err(waiting());
    }
    let current = private::snapshot(user, &user.to_string()).await?;
    if current.revision != revision {
        return Err(Error::new("Review your updated details before approving."));
    }
    let answer = project(
        &row.text,
        current
            .cards
            .first()
            .ok_or_else(|| Error::new("Complete My card first."))?,
    )?;
    finish(user, row, Some((revision, answer))).await
}
pub(super) async fn decline(row: Asked) -> Result<()> {
    let user = mine()?;
    finish(&user, row, None).await
}
async fn finish(user: &str, row: Asked, answer: Option<(u64, SharedDetails)>) -> Result<()> {
    private::same(user)?;
    if row.what != what::DETAILS
        || row.origin != row.app
        || !Table::<Asked>::new().erase_if(&row.id, &row).await?
    {
        return Err(waiting());
    }
    private::same(user)?;
    let at = pcp::now_ms();
    let app = row.app;
    ONCE.with(|cache| {
        let mut cache = cache.borrow_mut();
        if cache.len() >= 32 {
            cache.clear();
        }
        cache.insert(
            app.clone(),
            Once {
                text: row.text,
                user: user.to_string(),
                chain: host::chain(),
                at,
                answer,
            },
        );
    });
    // Discard even if a recipient never retries. Consumption also checks the
    // timestamp independently so a sleeping tab cannot extend the window.
    pcp::spawn(async move {
        if host::sleep(TTL).await.is_ok() {
            ONCE.with(|cache| cache.borrow_mut().retain(|k, v| k != &app || v.at != at));
        }
        Ok(())
    });
    wrote(|h| {
        h.asked.remove(&row.id);
    });
    host::dismiss(row.id).await
}
