//! What a live query of the Contacts plugin selects from (`live(query)`).
//!
//! The plugin publishes ONE schema ([`SCHEMA`], the file `schema.bin`
//! beside this crate's manifest; its descriptions as text beside it,
//! `schema.graphql`). A view prepares its queries against it when it is
//! built (psio's `pql_query!`; a page: psio's `prepareArtifact`), sends the
//! prepared bytes and reads each answer with the reader made for that
//! query. Nothing is compiled when it runs.
//!
//! ```graphql
//! type Query {
//!   contacts(skip: Int!, first: Int!, prefix: String): ContactPage  # a window of the list, in the order shown
//!   contact(account: String!): Contact      # null: it is not in the list
//!   status: Status
//!   permissions: [Granted!]                 # the apps that may look up names
//!   requests: [Asking!]                     # what waits for the user's decision
//!   request(id: String!): Asking            # null: it is not waiting (any more)
//! }
//! ```
//!
//! (Every field of `Query` can be null: a field that failed is.)
//!
//! Only the Contacts app's own view opens a live query. WHAT IT SELECTS
//! FROM IS ON THIS DEVICE: the user's list, the permissions they gave and
//! the requests that wait are this plugin's own rows, which no chain and
//! no service says. The plugin holds them in memory, in the order the list
//! is shown in and by nickname, and answers from that; every change of
//! them is made by this plugin and said to every open query as it is
//! written.
//!
//! Public names, biographies and picture paths come from the Contacts
//! service. The plugin answers immediately using local data, batches
//! requests for visible accounts and sends another answer as public
//! information arrives. The open views share one service subscription.
//! Local rows are independent of the last public block and any failures.

use psio::{GraphqlObject, PsszPack, PsszUnpack, ToPsszSchema};

/// The schema the plugin publishes: what queries are prepared against.
/// (Kept the plugin's own by a test of the plugin's crate.)
pub const SCHEMA: &[u8] = include_bytes!("../schema.bin");

/// The most rows one `contacts` window has. More is that field's failure,
/// not a shorter answer.
pub const MAX_WINDOW: u32 = 200;

/// A field of this app's own view, asked by another.
pub const NOT_YOURS: &str = "this is for the Contacts app's own view";
/// Nobody is signed in.
pub const NOT_SIGNED_IN: &str = "not-signed-in";

// THE `///` LINES FROM HERE ON ARE PUBLISHED: each is the description of
// its type or field for whoever reads this plugin's query schema.

/// A contact: an account the user gave a name of their own, with what the
/// account says of itself where that is shown.
#[derive(
    Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, GraphqlObject,
)]
pub struct Contact {
    /// The account's name.
    pub account: String,
    /// The user's own name for it; empty if they gave none.
    pub nickname: String,
    /// The user's note about it; empty if none.
    pub note: String,
    /// When it was added, in seconds since 1970.
    pub added_at: u64,
    /// The public display name. Empty when hidden, absent or still loading.
    pub display_name: String,
    /// The public biography. Empty when hidden, absent or still loading.
    pub bio: String,
    /// The public photo path on the Contacts site. Local overrides are private.
    pub picture: String,
    /// The block in which the picture was last seen to change; 0 if it has
    /// not changed since it was first read. The picture's path stays the
    /// same when the picture changes: fetch it again when this number changes.
    pub picture_block: u32,
}

/// A window of the user's list.
#[derive(
    Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, GraphqlObject,
)]
pub struct ContactPage {
    /// The contacts of the window, in the order the list is shown in: by
    /// the name shown (the nickname, or the account's name where there is
    /// none), then by account.
    pub rows: Vec<Contact>,
    /// How many contacts the list (or what was found of it) has in all:
    /// there are more after the window while `skip` plus the rows is less.
    pub total: u32,
}

/// What the list's view says above and below the list.
#[derive(
    Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, GraphqlObject,
)]
pub struct Status {
    /// How many contacts there are.
    pub contacts: u32,
    /// Whether to show other accounts' public details in the contact list.
    pub profiles_on: bool,
    /// Public details are enabled but the Contacts service could not supply them.
    pub profiles_refused: bool,
    /// How many requests of other apps wait for the user's decision.
    pub waiting: u32,
}

/// An app the user let ask which account a name stands for.
#[derive(
    Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, GraphqlObject,
)]
pub struct Granted {
    /// The app's account name.
    pub app: String,
    /// What it may do: `resolve`.
    pub what: String,
    /// Since when, in seconds since 1970.
    pub since: u64,
}

/// Another app's request that waits for the user's decision.
// (Everything in it is what the plugin recorded when the app asked: the app
// by the broker's word.)
#[derive(
    Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, GraphqlObject,
)]
pub struct Asking {
    /// The request's id: what `request(id)` finds it by, and what the
    /// user's decision names.
    pub id: String,
    /// The app that asks.
    pub app: String,
    /// The app the user was in when it asked.
    pub origin: String,
    /// What it asks for: `pick` (the user chooses one contact for it),
    /// `resolve` (it may ask which account a name stands for, from now
    /// on) or `add` (it suggests an account for the list).
    pub what: String,
    /// For `resolve`: the name it wanted resolved first. For `add`: the
    /// account suggested, a line break, the nickname offered (which may be
    /// empty), a line break, and the path of the asking app's site to
    /// return to (which may be empty). Empty for `pick`.
    pub text: String,
    /// When it asked, in seconds since 1970.
    pub asked_at: u64,
}
