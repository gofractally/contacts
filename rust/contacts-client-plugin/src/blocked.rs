//! Local deny list. A block is independent of address-book membership.
//! Only the owner sees the list and vault-sealed reasons. An approved app with a declared block hook can
//! enforce incoming blocks without a grant to read contact membership.
use super::*;
use api::cards::{PrivateReply, PrivateRequest, BLOCK};
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct BlockedAccount {
    pub account: String,
    pub revision: u64,
    pub reason: Vec<u8>,
}
table!(BlockedAccount as "BlockedAccount",persistent,String,|row|row.account.clone());
thread_local! {static BLOCKS: Signal=Signal::new();}
fn stale() -> Error {
    Error::new("The block list changed. Review this account again.")
}
async fn caller() -> Result<String> {
    let app = other_app()?;
    let user = signed_in()?;
    // The broker identifies the preceding plugin. No app name is accepted
    // from the request, and unsupported hosts cannot grant access.
    let approved = Remote::new(envelope::HOST)
        .call_raw("can_check_blocks", psio::to_pssz(&()))
        .await?;
    private::same(&user)?;
    if !psio::from_pssz::<bool>(&approved)? || !panel::blocks_allowed(&user, &app).await? {
        return Err(Error::new("The host did not authorize block checks."));
    }
    Ok(user)
}
fn check(user: &str, account: &str) -> Result<()> {
    if account.len() > 64 || account_name(account).as_deref() != Some(account) || account == user {
        return Err(Error::new("Enter another account's exact name."));
    }
    private::same(user)
}
pub(super) async fn contains(account: &str) -> Result<bool> {
    let user = caller().await?;
    check(&user, account)?;
    includes(&user, account).await
}
pub(super) async fn includes(user: &str, account: &str) -> Result<bool> {
    let present = host::proxy()
        .table_get("BlockedAccount".into(), psio::to_key(&account.to_string()))
        .await?
        .is_some();
    private::same(user)?;
    Ok(present)
}
pub(super) async fn active() -> Result<bool> {
    let user = caller().await?;
    let any = Table::<BlockedAccount>::new()
        .range(Page::first(1))
        .await?
        .nodes()
        .next()
        .is_some();
    private::same(&user)?;
    Ok(any)
}
fn label(account: &str) -> Result<String> {
    Ok(format!(
        "block-note-v1.{}",
        api::contact_settings::account_id(account)?
    ))
}
async fn accounts(user: &str) -> Result<Vec<String>> {
    let mut out = vec![];
    let mut page = Page::first(pcp::page::MAX_PAGE);
    loop {
        let rows = Table::<BlockedAccount>::new().range(page).await?;
        private::same(user)?;
        out.extend(rows.nodes().map(|r| r.account.clone()));
        if !rows.page_info.has_next_page || out.len() >= api::MAX_CONTACTS {
            break;
        }
        page = Page::after(pcp::page::MAX_PAGE, rows.page_info.end_cursor);
    }
    Ok(out)
}
async fn read(user: &str, account: &String) -> Result<PrivateReply> {
    check(user, account)?;
    let table = Table::<BlockedAccount>::new();
    let Some(row) = table.get(account).await? else {
        return Ok(PrivateReply::default());
    };
    private::same(user)?;
    let mut text = String::new();
    if !row.reason.is_empty() {
        let data = host::app_open(&label(account)?, row.reason.clone()).await?;
        let (who, revision, reason): (String, u64, String) = psio::from_pssz(&data)?;
        if &who != account
            || revision != row.revision
            || table.get(account).await? != Some(row.clone())
        {
            return Err(stale());
        }
        text = reason;
    }
    private::same(user)?;
    Ok(PrivateReply {
        available: true,
        revision: row.revision,
        text,
        ..Default::default()
    })
}
pub(super) async fn set(user: &str, req: PrivateRequest) -> Result<PrivateReply> {
    let account = req.account;
    check(user, &account)?;
    let table = Table::<BlockedAccount>::new();
    let before = table.get(&account).await?;
    private::same(user)?;
    if before.as_ref().map_or(0, |r| r.revision) != req.revision {
        return Err(stale());
    }
    let mut reply = PrivateReply::default();
    if req.op == BLOCK {
        if before.is_none() && accounts(user).await?.len() >= api::MAX_CONTACTS {
            return Err(Error::new("The local block list is full."));
        }
        if !private::valid(&req.text, 280, true) {
            return Err(Error::new(
                "A block note can contain up to 280 UTF-8 bytes.",
            ));
        }
        let revision = pcp::now_ms().max(req.revision.checked_add(1).ok_or_else(stale)?);
        let note = req.text.trim();
        let reason = if note.is_empty() {
            Vec::new()
        } else {
            let bytes = host::app_seal(
                &label(&account)?,
                psio::to_pssz(&(&account, revision, note)),
            )
            .await?;
            if bytes.is_empty() {
                return Err(stale());
            }
            bytes
        };
        private::same(user)?;
        let row = BlockedAccount {
            account,
            revision,
            reason,
        };
        if !table.put_if(&row, before.as_ref()).await? {
            return Err(stale());
        }
        reply.available = true;
        reply.revision = revision;
        reply.text = note.into();
    } else if !table.erase_if(&account, &before.ok_or_else(stale)?).await? {
        return Err(stale());
    }
    private::same(user)?;
    BLOCKS.with(Signal::notify_all);
    Ok(reply)
}
pub(super) async fn watch(bytes: &[u8]) -> Result<Live> {
    let user = mine()?;
    if host::sender() != envelope::view_address(api::SERVICE) || bytes.len() > 64 {
        return Err(Error::new(api::live::NOT_YOURS));
    }
    let account = std::str::from_utf8(bytes).map_err(|_| stale())?.to_string();
    let signal = BLOCKS.with(Signal::clone);
    pcp::live::serve(&signal, || async {
        private::same(&user)?;
        let answer = if account.is_empty() {
            psio::to_pssz(&accounts(&user).await?)
        } else {
            psio::to_pssz(&read(&user, &account).await?)
        };
        private::same(&user)?;
        Ok(Live {
            block: 0,
            pending: false,
            followed: true,
            answer,
        })
    })
    .await
}
