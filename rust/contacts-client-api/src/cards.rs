//! Version 1 of the private address-book ABI. Only Contacts' own view can
//! decode a DeviceCard. App requests receive a separate, narrower type.
use super::*;
pub const LIVE: &[u8; 4] = b"CD01";
pub fn live_query(account: &str) -> Vec<u8> {
    [LIVE.as_slice(), account.as_bytes()].concat()
}
pub const AVAILABLE: u8 = 0;
pub const MY_CARD: u8 = 1;
pub const SEARCH: u8 = 2;
pub const REFRESH: u8 = 3;
pub const IMPORT: u8 = 4;
pub const EXPORT: u8 = 5;
pub const SAVE: u8 = 6;
pub const CLEAR: u8 = 7;
pub const SAVE_FILE: u8 = 8;
pub const APPROVE: u8 = 9;
pub const READ: u8 = 10;
pub const BLOCK: u8 = 11;
pub const UNBLOCK: u8 = 12;
pub const BLOCKED: &[u8; 4] = b"CB01";
/// Empty account selects the list. One account selects its private note.
pub fn blocked_query(account: &str) -> Vec<u8> {
    [BLOCKED.as_slice(), account.as_bytes()].concat()
}

#[derive(Clone, Default, Debug, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct DeviceCard {
    pub name: String,
    pub phone: String,
    pub email: String,
    pub street: String,
    pub city: String,
    pub region: String,
    pub postal: String,
    pub country: String,
    /// Opaque reference inside the local encrypted record only.
    pub os_id: String,
}

#[derive(Clone, Default, Debug, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct PrivateRequest {
    pub op: u8,
    pub account: String,
    pub revision: u64,
    pub text: String,
    pub card: DeviceCard,
}

#[derive(Clone, Default, Debug, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct PrivateReply {
    pub revision: u64,
    pub available: bool,
    pub more: bool,
    pub cards: Vec<DeviceCard>,
    pub text: String,
}

/// A one-time grant for a subset of the user's own card. Unrequested groups
/// are empty. No device identifier, linkage, contact note or other accounts.
#[derive(Clone, Default, Debug, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct SharedDetails {
    pub name: String,
    pub phone: String,
    pub email: String,
    pub street: String,
    pub city: String,
    pub region: String,
    pub postal: String,
    pub country: String,
}
