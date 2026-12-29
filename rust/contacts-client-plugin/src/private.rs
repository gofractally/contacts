//! Private address data is an independent, opt-in vault record. Never attach
//! it to the contact list, public query, automatic export, or a badge.
use super::*;
use api::cards::*;

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct SealedCard {
    pub account: String,
    pub revision: u64,
    pub sealed: Vec<u8>,
}
table!(SealedCard as "PrivateCard",persistent,String,|row|row.account.clone());
thread_local! {static CHANGED:Signal=Signal::new();}
pub(super) fn changed() {
    CHANGED.with(Signal::notify_all);
}
fn stale() -> Error {
    Error::new("This card has changed. Reopen it and review the latest details.")
}
fn missing() -> Error {
    Error::new("Save private details on this card first.")
}
fn invalid() -> Error {
    Error::new("Invalid private contact request.")
}
pub(super) fn valid(s: &str, limit: usize, lines: bool) -> bool {
    s.len() <= limit
        && !s.chars().any(|c| {
            (c.is_control() && !(lines && c == '\n'))
                || matches!(c,'\u{2028}'..='\u{202e}'|'\u{2066}'..='\u{2069}')
        })
}
pub(super) fn clean(mut card: DeviceCard) -> Result<DeviceCard> {
    card.street = card.street.replace("\r\n", "\n");
    for (label, s, limit) in [
        ("name", &mut card.name, 254),
        ("phone", &mut card.phone, 64),
        ("email", &mut card.email, 254),
        ("street", &mut card.street, 512),
        ("city", &mut card.city, 120),
        ("region", &mut card.region, 120),
        ("postal code", &mut card.postal, 32),
        ("country", &mut card.country, 120),
        ("contact reference", &mut card.os_id, 256),
    ] {
        if !valid(s, limit, label == "street") {
            return Err(Error::new(format!(
                "Check {label}. Maximum {limit} UTF-8 bytes and no control characters."
            )));
        }
        *s = s.trim().to_string();
    }
    if [
        &card.name,
        &card.phone,
        &card.email,
        &card.street,
        &card.city,
        &card.region,
        &card.postal,
        &card.country,
    ]
    .iter()
    .all(|s| s.is_empty())
    {
        return Err(Error::new(
            "Add a name, phone, email or postal details, or clear this card.",
        ));
    }
    Ok(card)
}
pub(super) fn same(user: &str) -> Result<()> {
    if host::user() != user {
        return Err(Error::new("The signed-in account changed."));
    }
    Ok(())
}
pub(super) fn own() -> Result<String> {
    let u = mine()?;
    if host::sender() != envelope::view_address(api::SERVICE) {
        return Err(invalid());
    }
    Ok(u)
}
fn name(account: &str) -> Result<String> {
    Ok(format!(
        "private-card-v1.{}",
        api::contact_settings::account_id(account)?
    ))
}
pub(super) async fn selected(user: &str, account: &String) -> Result<Option<Kept>> {
    same(user)?;
    if account.len() > 64 || account_name(account).as_ref() != Some(account) {
        return Err(invalid());
    }
    if account == user {
        return Ok(None);
    }
    let row = Table::<Kept>::new().get(account).await?;
    same(user)?;
    if row.is_none() {
        return Err(Error::new("Select a saved contact or My card."));
    }
    Ok(row)
}
pub(super) async fn row(user: &str, account: &String) -> Result<Option<SealedCard>> {
    let result = Table::<SealedCard>::new().get(account).await?;
    same(user)?;
    if result.as_ref().is_some_and(|c| &c.account != account) {
        return Err(invalid());
    }
    Ok(result)
}
pub(super) async fn snapshot(user: &str, account: &String) -> Result<PrivateReply> {
    selected(user, account).await?;
    let Some(before) = row(user, account).await? else {
        return Ok(PrivateReply::default());
    };
    let mut out = PrivateReply {
        revision: before.revision,
        ..Default::default()
    };
    if !before.sealed.is_empty() {
        let bytes = host::app_open(&name(account)?, before.sealed.clone()).await?;
        same(user)?;
        let (version, bound, rev, card): (u8, String, u64, DeviceCard) = psio::from_pssz(&bytes)?;
        if version != 1 || bound != *account || rev != before.revision {
            return Err(invalid());
        }
        if row(user, account).await?.as_ref() != Some(&before) {
            return Err(stale());
        }
        out.cards.push(clean(card)?);
    }
    Ok(out)
}
async fn update(user: &str, req: PrivateRequest) -> Result<PrivateReply> {
    let kept = selected(user, &req.account).await?;
    let old = row(user, &req.account).await?;
    if req.revision != old.as_ref().map_or(0, |r| r.revision) {
        return Err(stale());
    }
    let revision = req
        .revision
        .checked_add(1)
        .ok_or_else(stale)?
        .max(pcp::now_ms());
    let mut out = PrivateReply {
        revision,
        ..Default::default()
    };
    let sealed = if req.op == CLEAR {
        if old.as_ref().is_none_or(|r| r.sealed.is_empty()) {
            return Err(missing());
        }
        Vec::new()
    } else {
        let card = clean(req.card)?;
        let data = psio::to_pssz(&(1u8, &req.account, revision, &card));
        let bytes = host::app_seal(&name(&req.account)?, data).await?;
        same(user)?;
        if bytes.is_empty() {
            return Err(invalid());
        }
        out.cards.push(card);
        bytes
    };
    // Recheck the selected row in the same local transaction. A deletion
    // during vault unlock must not create an orphaned link.
    let mut batch = Batch::new();
    if let Some(contact) = kept.as_ref() {
        batch = batch.put_if(contact, Some(contact));
    }
    let row = SealedCard {
        account: req.account,
        revision,
        sealed,
    };
    same(user)?;
    if !batch.put_if(&row, old.as_ref()).commit().await? {
        return Err(stale());
    }
    same(user)?;
    if row.account == user {
        disclosure::forget();
    }
    changed();
    Ok(out)
}
async fn device(req: PrivateRequest) -> Result<PrivateReply> {
    let mut ids = vec![];
    let query = if req.op == SEARCH {
        if !valid(&req.text, 120, false) || req.text.trim().is_empty() {
            return Err(Error::new("Enter part of a name to search."));
        }
        req.text.trim().to_string()
    } else {
        String::new()
    };
    if req.op == REFRESH {
        if !valid(&req.card.os_id, 256, false) || req.card.os_id.trim().is_empty() {
            return Err(invalid());
        }
        ids.push(req.card.os_id.clone());
    }
    let answer = Remote::new(envelope::HOST)
        .timeout(if req.op == AVAILABLE { 3000 } else { 0 })
        .call_raw("device_contacts", psio::to_pssz(&(req.op, query, ids)))
        .await;
    if req.op == AVAILABLE && answer.is_err() {
        return Ok(PrivateReply::default());
    }
    let bytes = answer?;
    if bytes.len() > 128 * 1024 {
        return Err(invalid());
    }
    let (available, more, cards): (bool, bool, Vec<DeviceCard>) = psio::from_pssz(&bytes)?;
    if cards.len() > 32
        || (req.op == AVAILABLE && !cards.is_empty())
        || (req.op == MY_CARD && cards.len() > 1)
        || (req.op == REFRESH
            && (cards.len() > 1 || cards.iter().any(|c| c.os_id != req.card.os_id)))
    {
        return Err(invalid());
    }
    let cards = cards.into_iter().map(clean).collect::<Result<Vec<_>>>()?;
    Ok(PrivateReply {
        available,
        more,
        cards,
        ..Default::default()
    })
}
pub(super) async fn request(bytes: Vec<u8>) -> Result<Vec<u8>> {
    let user = own()?;
    if bytes.len() > api::MAX_IMPORT + 8192 {
        return Err(invalid());
    }
    let req: PrivateRequest = psio::from_pssz(&bytes)?;
    let mut out = PrivateReply::default();
    match req.op {
        AVAILABLE | MY_CARD | SEARCH | REFRESH => out = device(req).await?,
        IMPORT => (out.cards, out.more) = vcard::parse(&req.text)?,
        BLOCK | UNBLOCK => out = blocked::set(&user, req).await?,
        READ => out = snapshot(&user, &req.account).await?,
        SAVE | CLEAR => out = update(&user, req).await?,
        EXPORT | SAVE_FILE => {
            let data = snapshot(&user, &req.account).await?;
            if req.revision != data.revision {
                return Err(stale());
            }
            let text = vcard::format(data.cards.first().ok_or_else(missing)?);
            if req.op == EXPORT {
                out.text = text;
            } else {
                let Some(file) = host::save_file("Contact.vcf").await? else {
                    return Err(Error::new("Export cancelled."));
                };
                same(&user)?;
                host::write_file(file.handle, 0, text.into_bytes()).await?;
                host::finish_file(file.handle).await?;
            }
        }
        APPROVE => disclosure::approve(&user, &req.text, req.revision).await?,
        _ => return Err(invalid()),
    }
    same(&user)?;
    Ok(psio::to_pssz(&out))
}
pub(super) async fn watch(bytes: &[u8]) -> Result<Live> {
    let user = own()?;
    if bytes.len() > 64 {
        return Err(invalid());
    }
    let account = std::str::from_utf8(bytes)
        .map_err(|_| invalid())?
        .to_string();
    let signal = CHANGED.with(Signal::clone);
    pcp::live::serve(&signal, || async {
        let current = snapshot(&user, &account).await?;
        same(&user)?;
        Ok(Live {
            block: 0,
            pending: false,
            followed: true,
            answer: psio::to_pssz(&current),
        })
    })
    .await
}
