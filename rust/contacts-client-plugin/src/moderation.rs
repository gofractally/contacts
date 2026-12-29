//! Use the local text policy before publishing public words. The host routes
//! the request. An address book entry is never sent to a text service.
use psibase_client_plugin::{envelope, host, Error, Remote, Result};

#[derive(psio::PsszUnpack, psio::PsszPack)]
struct Decision {
    action: u8,
    categories: u32,
    scores: Vec<u8>,
    policy_version: u32,
    model_version: u32,
}

pub async fn before(scope: &str, text: &str) -> Result<()> {
    if text.trim().is_empty() { return Ok(()); }
    let user = host::user();
    let result = Remote::new(envelope::HOST).timeout(120_000)
        .call_raw("check_public_text", psio::to_pssz(&(text, &user, scope, "", true))).await;
    if user != host::user() { return Err(Error::new("The signed-in account changed.")); }
    match result.as_deref().ok().and_then(|r| psio::from_pssz::<Decision>(r).ok()).map(|d| d.action) {
        Some(2 | 3) => Err(Error::new("Your text filter stopped this change. Check your name and bio.")),
        Some(0 | 1) => Ok(()),
        _ => Err(Error::new("The local text filter is unavailable. Try again before publishing.")),
    }
}
