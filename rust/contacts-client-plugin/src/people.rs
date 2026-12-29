//! Public cards. One service subscription per open address book. Read
//! visible accounts in bounded batches and apply subsequent deltas locally.
use profiles_core::ui::ProfilesUi;
use psibase::{AccountNumber, UiEvents};
use psibase_client_plugin::{self as pcp, host, stamp::Stamp, Error, Result, Signal};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

/// The most accounts one query to the service names.
const READ_AT_ONCE: usize = 50;

/// An account's profile as last read.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Row {
    /// Whether the account has made a profile.
    pub found: bool,
    pub display_name: String,
    pub bio: String,
    /// Where its picture is; empty: it has none.
    pub picture: String,
    /// The block in which the picture was last seen to change (0: not
    /// since it was first read).
    pub picture_block: u32,
    /// The block this is as of: what is of an earlier block never replaces it.
    pub block: Option<Stamp>,
    /// The first block whose events are not yet in this: the block after
    /// the one it was read at; the block of the user's own change or of
    /// the last event put into it (more of that block may follow).
    pub events_from: u32,
    /// It may have missed a change: it is read before it is answered from.
    pub stale: bool,
}

/// An account's preferred provider as last read (empty: it names none).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Provider {
    pub origin: String,
    pub block: Option<Stamp>,
    /// As [`Row::events_from`].
    pub events_from: u32,
    /// As [`Row::stale`].
    pub stale: bool,
}

/// What the rows an open live query selected last time were: the
/// accounts, each by its number.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Reads {
    pub profiles: BTreeSet<AccountNumber>,
    pub providers: BTreeSet<AccountNumber>,
}

impl Reads {
    pub fn is_empty(&self) -> bool {
        self.profiles.is_empty() && self.providers.is_empty()
    }
}

/// Where the one subscription to the service's events is.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum Status {
    /// No live query is open: there is none.
    #[default]
    Idle,
    /// Asked for, and the host has not yet said how it went.
    Starting,
    /// The node sends this plugin the service's events.
    Following,
    /// It ended, and the next one has not begun to be followed.
    Ended,
}

#[derive(Default)]
struct State {
    rows: BTreeMap<AccountNumber, Row>,
    providers: BTreeMap<AccountNumber, Provider>,
    /// The open live queries, and what each selected last.
    readers: BTreeMap<u64, Reads>,
    /// What is being asked of the node now.
    reading: Reads,
    /// Of what is being asked of the node: what was asked before following
    /// began, whose answer may be of a block before it.
    asked_before: Reads,
    status: Status,
    /// While following: the block of the subscription's answer. The
    /// events of every block after it are delivered.
    follow_from: u32,
    next: u64,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::default());
    /// A read of the node ended.
    static READ: Signal = Signal::new();
}

fn with<R>(f: impl FnOnce(&mut State) -> R) -> R {
    STATE.with(|s| f(&mut s.borrow_mut()))
}

use crate::announce;

/// The latest block what is held of `selected` is as of: the block an
/// answer made from it is as of. (0: nothing of it says a block.)
fn supervised_block(selected: &Reads) -> u32 {
    let number = |block: &Option<Stamp>| block.as_ref().map_or(0, |b| b.number);
    with(|s| {
        let rows = selected
            .profiles
            .iter()
            .filter_map(|account| s.rows.get(account))
            .map(|row| number(&row.block));
        let providers = selected
            .providers
            .iter()
            .filter_map(|account| s.providers.get(account))
            .map(|held| number(&held.block));
        rows.chain(providers).max().unwrap_or(0)
    })
}

/// Whether the node sends this plugin the service's events now: what is
/// held and not stale is as the chain has it, and is answered from.
pub fn following() -> bool {
    with(|s| s.status == Status::Following)
}

/// What an answer says of itself ([`pcp::live::Live::followed`]): false
/// once a subscription has ended and until the next is followed. (Asked
/// for and not yet heard of counts as followed: what is held then was
/// read just now, and what it missed until following begins is read
/// then; if the subscription comes to nothing the answer is given again,
/// saying so.)
pub fn followed() -> bool {
    with(|s| matches!(s.status, Status::Starting | Status::Following))
}

/// The row held of `account`.
pub fn row(account: AccountNumber) -> Option<Row> {
    with(|s| s.rows.get(&account).cloned())
}

/// Of `wanted`, what is not held or may have missed a change.
pub fn to_read(wanted: &Reads) -> Reads {
    with(|s| Reads {
        profiles: wanted
            .profiles
            .iter()
            .filter(|account| !s.rows.get(*account).is_some_and(|row| !row.stale))
            .cloned()
            .collect(),
        providers: wanted
            .providers
            .iter()
            .filter(|account| !s.providers.get(*account).is_some_and(|held| !held.stale))
            .cloned()
            .collect(),
    })
}

/// What is held of `wanted` is read before it is next answered from.
pub fn stale(wanted: &Reads) {
    with(|s| {
        for account in &wanted.profiles {
            if let Some(row) = s.rows.get_mut(account) {
                row.stale = true;
            }
        }
        for account in &wanted.providers {
            if let Some(held) = s.providers.get_mut(account) {
                held.stale = true;
            }
        }
    })
}

/// What the open live queries select, all of it.
fn selected() -> Reads {
    with(|s| {
        let mut all = Reads::default();
        for reads in s.readers.values() {
            all.profiles.extend(reads.profiles.iter().cloned());
            all.providers.extend(reads.providers.iter().cloned());
        }
        all
    })
}

// ------------------------------------------------------- reading the node

/// One query for all of it: `p<i>`/`a<i>` an account's profile and where
/// its picture is, `v<i>` an account's provider. (An account is named by
/// the text of its number.)
fn text(profiles: &[AccountNumber], providers: &[AccountNumber]) -> String {
    let mut text = String::from("query {");
    for (i, name) in profiles.iter().enumerate() {
        // (Whether the account has a picture is the service's to say: the
        // address of a picture that is not there answers "not found".)
        text.push_str(&format!(
            r#" p{i}: profile(account: "{name}") {{ displayName bio }} a{i}: avatar(account: "{name}") b{i}: photoBlock(account: "{name}")"#
        ));
    }
    for (i, name) in providers.iter().enumerate() {
        text.push_str(&format!(r#" v{i}: provider(account: "{name}")"#));
    }
    text.push_str(" }");
    text
}

/// Asks the node and puts what it says into what is held. Whether anything
/// held changed.
async fn read_node(profiles: &[AccountNumber], providers: &[AccountNumber]) -> Result<bool> {
    let asked = text(profiles, providers);
    // Read with the block the answer is of. (A client without that
    // service: the plain query, whose answer says no block.)
    let read = match host::read(asked.clone()).await {
        Ok(read) => read,
        Err(_) => pcp::stamp::Stamped {
            body: host::query(asked).await?.into_bytes(),
            block: None,
        },
    };
    let answer: serde_json::Value = serde_json::from_slice(&read.body)
        .map_err(|e| Error::new(format!("the public card service's answer: {e}")))?;
    let Some(data) = answer.get("data").filter(|data| data.is_object()) else {
        return Err(Error::new(format!(
            "the public card service refused the query: {}",
            answer.get("errors").cloned().unwrap_or_default()
        )));
    };
    // An absent profile is said by an explicit null. A partial response is
    // never an empty starting point for a public edit.
    if !profiles.is_empty()
        && (answer
            .get("errors")
            .and_then(|v| v.as_array())
            .is_some_and(|e| !e.is_empty())
            || !(0..profiles.len()).all(|i| {
                data.get(format!("p{i}")).is_some_and(|p| {
                    p.is_null()
                        || (p.get("displayName").is_some_and(|v| v.is_string())
                            && p.get("bio").is_some_and(|v| v.is_string()))
                }) && data.get(format!("a{i}")).is_some_and(|v| v.is_string())
            }))
    {
        return Err(Error::new(
            "Contacts returned incomplete data. Reopen the profile to try again.",
        ));
    }
    let word = |value: Option<&serde_json::Value>| {
        value
            .and_then(|v| v.as_str())
            .unwrap_or_default()
            .to_string()
    };
    let got = read.block;
    let number = got.as_ref().map_or(0, |b| b.number);
    Ok(with(|s| {
        // An answer that was asked for before following began and is of a
        // block before the subscription's answer may have missed a change:
        // it is read once more.
        let before = got.is_some() && s.status == Status::Following && number < s.follow_from;
        let events_from = if got.is_some() { number + 1 } else { 0 };
        let mut changed = false;
        for (i, name) in profiles.iter().enumerate() {
            let missed = s.asked_before.profiles.remove(name) && before;
            let held = s.rows.get(name);
            // An answer of an earlier block than what is held (the user's
            // own change, applied since; an answer that was on its way) is
            // dropped: what is held stays.
            if held.is_some_and(|held| {
                pcp::stamp::order(held.block.as_ref(), got.as_ref()) == pcp::stamp::Order::Older
            }) {
                // (It was asked about now, and what is held is later.)
                if let Some(held) = s.rows.get_mut(name) {
                    held.stale = false;
                }
                continue;
            }
            let profile = data.get(format!("p{i}")).filter(|p| p.is_object());
            let picture = word(data.get(format!("a{i}")));
            let row = Row {
                found: profile.is_some(),
                display_name: word(profile.and_then(|p| p.get("displayName"))),
                bio: word(profile.and_then(|p| p.get("bio"))),
                picture_block: match held {
                    _ if picture.is_empty() => 0,
                    _ if data.get(format!("b{i}")).and_then(|n| n.as_u64()).is_some() => {
                        data[format!("b{i}")].as_u64().unwrap_or_default() as u32
                    }
                    Some(held) if held.picture != picture => number,
                    Some(held) => held.picture_block,
                    None if !picture.is_empty() => number,
                    None => 0,
                },
                picture,
                block: got.clone(),
                events_from,
                stale: missed,
            };
            changed |= held.is_none_or(|held| {
                (
                    held.found,
                    &held.display_name,
                    &held.bio,
                    &held.picture,
                    held.picture_block,
                ) != (
                    row.found,
                    &row.display_name,
                    &row.bio,
                    &row.picture,
                    row.picture_block,
                )
            });
            if held.is_some_and(|old| {
                (
                    old.found,
                    &old.display_name,
                    &old.bio,
                    &old.picture,
                    old.picture_block,
                ) != (
                    row.found,
                    &row.display_name,
                    &row.bio,
                    &row.picture,
                    row.picture_block,
                )
            }) {
                crate::public_profile::forget(&name.to_string(), number);
            }
            s.rows.insert(*name, row);
        }
        for (i, name) in providers.iter().enumerate() {
            let missed = s.asked_before.providers.remove(name) && before;
            let held = s.providers.get(name);
            if held.is_some_and(|held| {
                pcp::stamp::order(held.block.as_ref(), got.as_ref()) == pcp::stamp::Order::Older
            }) {
                if let Some(held) = s.providers.get_mut(name) {
                    held.stale = false;
                }
                continue;
            }
            let origin = word(data.get(format!("v{i}")));
            changed |= held.is_none_or(|held| held.origin != origin);
            s.providers.insert(
                *name,
                Provider {
                    origin,
                    block: got.clone(),
                    events_from,
                    stale: missed,
                },
            );
        }
        changed
    }))
}

/// What one task is asking the node now. When the task ends, or is
/// dropped where it waits (its query was withdrawn), these are no longer
/// being read, and whoever waits for them asks for itself.
struct Asking {
    profiles: Vec<AccountNumber>,
    providers: Vec<AccountNumber>,
}

impl Drop for Asking {
    fn drop(&mut self) {
        // (Not while the state is in use: see `Reader`'s drop.)
        let _ = STATE.try_with(|s| {
            if let Ok(mut s) = s.try_borrow_mut() {
                for name in &self.profiles {
                    s.reading.profiles.remove(name);
                    s.asked_before.profiles.remove(name);
                }
                for name in &self.providers {
                    s.reading.providers.remove(name);
                    s.asked_before.providers.remove(name);
                }
            }
        });
        let _ = READ.try_with(Signal::notify_all);
    }
}

/// Has `wanted` held and not stale, asking the node for what is not (once,
/// whoever else wants the same just now). Whether anything held changed.
pub async fn ensure(wanted: &Reads) -> Result<bool> {
    let mut changed = false;
    loop {
        let missing = to_read(wanted);
        if missing.is_empty() {
            return Ok(changed);
        }
        // What another task is reading now is waited for, not read twice.
        let read = READ.with(Signal::wait);
        let (profiles, providers) = with(|s| {
            let profiles: Vec<AccountNumber> = missing
                .profiles
                .iter()
                .filter(|name| !s.reading.profiles.contains(*name))
                .take(READ_AT_ONCE)
                .cloned()
                .collect();
            let providers: Vec<AccountNumber> = missing
                .providers
                .iter()
                .filter(|name| !s.reading.providers.contains(*name))
                .take(READ_AT_ONCE)
                .cloned()
                .collect();
            s.reading.profiles.extend(profiles.iter().cloned());
            s.reading.providers.extend(providers.iter().cloned());
            (profiles, providers)
        });
        if profiles.is_empty() && providers.is_empty() {
            read.await;
            continue;
        }
        // (Noted as no longer being read when this ends, however it ends.)
        let asking = Asking {
            profiles,
            providers,
        };
        let result = read_node(&asking.profiles, &asking.providers).await;
        drop(asking);
        changed |= result?;
    }
}

// ---------------------------------------------------- the open live queries

/// An open live query. While any is open the service's events are
/// followed. Dropped (the query was withdrawn), it is forgotten.
pub struct Reader {
    id: u64,
}

impl Reader {
    pub fn open() -> Reader {
        let (id, start) = with(|s| {
            s.next += 1;
            let id = s.next;
            s.readers.insert(id, Reads::default());
            let start = s.status == Status::Idle;
            if start {
                s.status = Status::Starting;
            }
            (id, start)
        });
        if start {
            pcp::spawn(follow());
        }
        Reader { id }
    }

    /// What the query selected this time.
    pub fn selected(&self, reads: Reads) {
        with(|s| {
            s.readers.insert(self.id, reads);
        });
    }
}

impl Drop for Reader {
    fn drop(&mut self) {
        // (Not while the state is in use: a task dropped then is dropped
        // by the runtime, never from inside the plugin's own borrow.)
        let _ = STATE.try_with(|s| {
            if let Ok(mut s) = s.try_borrow_mut() {
                s.readers.remove(&self.id);
            }
        });
    }
}

// ------------------------------------------------- the service's events

/// The subscription's query: it is there to be answered, and the least
/// the service answers. (What the open queries select is read by itself.)
pub(crate) fn subscription() -> String {
    format!(r#"query {{ provider(account: "{}") }}"#, host::service())
}

/// One event of the service, as a subscriber is sent it, of `block`: put
/// into what is held of the account it names. Whether anything held
/// changed. An event of an account of which nothing is held, an event
/// that is already in what is held, and what is no event of this service
/// change nothing.
fn fold(body: &[u8], block: u32) -> bool {
    let Some((service, index, data)) = event_wire::unpack_body(body) else {
        return false;
    };
    if index != 0
        || AccountNumber::from_exact(&host::service())
            .ok()
            .map(|s| s.value)
            != Some(service)
    {
        return false;
    }
    let Some(ProfilesUi::Changed {
        account,
        display_name,
        bio,
        picture,
        provider,
    }) = ProfilesUi::decode(1u64 << index, data)
    else {
        return false;
    };
    crate::public_profile::forget(&account.to_string(), block);
    let as_of = |held: &mut Option<Stamp>| {
        if !held.as_ref().is_some_and(|held| held.number >= block) {
            *held = Some(Stamp {
                number: block,
                id: String::new(),
            });
        }
    };
    with(|s| {
        let mut changed = false;
        if let Some(row) = s
            .rows
            .get_mut(&account)
            .filter(|row| block >= row.events_from)
        {
            let before = row.clone();
            if let Some(display_name) = display_name {
                row.found = true;
                row.display_name = display_name.into_inner();
            }
            if let Some(bio) = bio {
                row.found = true;
                row.bio = bio.into_inner();
            }
            if let Some(has) = picture {
                row.picture = if has {
                    format!("/avatar/{account}")
                } else {
                    String::new()
                };
                row.picture_block = block;
            }
            if *row != before {
                row.events_from = block;
                as_of(&mut row.block);
                changed = true;
            }
        }
        if let Some(origin) = provider.map(|origin| origin.into_inner()) {
            if let Some(held) = s
                .providers
                .get_mut(&account)
                .filter(|held| block >= held.events_from)
            {
                if held.origin != origin {
                    held.origin = origin;
                    held.events_from = block;
                    as_of(&mut held.block);
                    changed = true;
                }
            }
        }
        changed
    })
}

/// The node sends the service's events of every block after `answered`
/// from now on: what is held as of an earlier block may have missed a
/// change. Of that, what the open queries select is read, once.
async fn begin_following(answered: u32) -> bool {
    with(|s| {
        s.status = Status::Following;
        s.follow_from = answered;
        s.asked_before = s.reading.clone();
        // (Read at that block or later, it has all of the blocks before
        // the events that come. Changed by an event or by the user in a
        // block, it may lack what came later in that same block.)
        for row in s.rows.values_mut() {
            row.stale |= row.events_from <= answered;
        }
        for held in s.providers.values_mut() {
            held.stale |= held.events_from <= answered;
        }
    });
    // (The node not answering now: what is stale is read when a query is
    // next evaluated.)
    let _ = ensure(&selected()).await;
    true
}

/// Follows the service's events for as long as a live query is open: one
/// subscription, and when it ends the next, at once. THE HOST holds a
/// subscription until the node can be asked; nothing here pauses, and
/// nothing here reads because time passed.
async fn follow() -> Result<()> {
    loop {
        // The block of this subscription's answer, once it came.
        let mut answered = None;
        let mut updates = crate::feed::subscribe(crate::feed::For::Cards);
        loop {
            let update = updates.next().await;
            // No query is open any more: the subscription is let go of.
            let over = with(|s| {
                let over = s.readers.is_empty();
                if over {
                    s.status = Status::Idle;
                    s.follow_from = 0;
                }
                over
            });
            if over {
                return Ok(());
            }
            let Some(Ok(update)) = update else {
                break;
            };
            let mut changed = false;
            for body in &update.events {
                changed |= fold(body, update.block);
            }
            match (update.answer.is_some(), answered) {
                (true, _) => answered = Some(update.block),
                // The first update after the answer: the events come.
                (false, Some(from)) if !following() => changed |= begin_following(from).await,
                _ => {}
            }
            if changed {
                announce();
            }
        }
        // It ended (the node has no place, the connection was lost, the
        // chain went another way, nobody is signed in): the open queries
        // say so. What is held stays as it is and is not read.
        let was = with(|s| {
            s.follow_from = 0;
            std::mem::replace(&mut s.status, Status::Ended)
        });
        if was != Status::Ended {
            announce();
        } else {
            // A host with no subscription support may fail immediately.
            // Retry only after a timer, never spin if the timer also fails.
            if host::sleep(5_000).await.is_err() {
                with(|s| s.status = Status::Idle);
                return Ok(());
            }
            if with(|s| s.readers.is_empty()) {
                with(|s| s.status = Status::Idle);
                return Ok(());
            }
        }
    }
}

#[derive(Default, Clone, Debug)]
pub(crate) struct Seen {
    pub display_name: String,
    pub bio: String,
    pub picture: String,
    pub picture_block: u32,
}
#[derive(Default)]
struct Visible {
    accounts: Reads,
    reader: Option<Reader>,
    failed: bool,
    epoch: u64,
}
thread_local! { static VISIBLE: RefCell<Visible> = RefCell::new(Visible::default()); }

pub fn want(accounts: BTreeSet<String>, opened: bool) {
    if accounts.is_empty() {
        return close();
    }
    let wanted = Reads {
        profiles: accounts
            .iter()
            .filter_map(|a| AccountNumber::from_exact(a).ok())
            .collect(),
        ..Default::default()
    };
    let epoch = VISIBLE.with(|v| {
        let mut v = v.borrow_mut();
        if v.accounts == wanted && !(opened && (v.failed || !followed())) {
            return None;
        }
        v.reader
            .get_or_insert_with(Reader::open)
            .selected(wanted.clone());
        v.accounts = wanted.clone();
        v.epoch += 1;
        Some(v.epoch)
    });
    if let Some(epoch) = epoch {
        if !following() && opened {
            stale(&wanted);
        }
        pcp::spawn(async move {
            let result = ensure(&wanted).await;
            let changed = VISIBLE.with(|v| {
                let mut v = v.borrow_mut();
                if v.epoch != epoch {
                    return false;
                }
                let failed = result.is_err();
                std::mem::replace(&mut v.failed, failed) != failed || result.unwrap_or(false)
            });
            if changed {
                announce();
            }
            Ok(())
        });
    }
}
pub fn close() {
    let _ = VISIBLE.try_with(|cell| {
        if let Ok(mut v) = cell.try_borrow_mut() {
            *v = Visible {
                epoch: v.epoch + 1,
                ..Default::default()
            };
        }
    });
}
pub fn seen(account: &str) -> Option<Seen> {
    let row = row(AccountNumber::from_exact(account).ok()?)?;
    Some(Seen {
        display_name: row.display_name,
        bio: row.bio,
        picture: row.picture,
        picture_block: row.picture_block,
    })
}
pub fn refused() -> bool {
    VISIBLE.with(|v| v.borrow().failed)
}
pub fn as_of() -> (u32, bool, bool) {
    VISIBLE.with(|v| {
        (
            supervised_block(&v.borrow().accounts),
            false,
            followed() && !refused(),
        )
    })
}
pub(crate) fn hold(seen: &[(&str, &str)], refused: bool) {
    close();
    VISIBLE.with(|v| v.borrow_mut().failed = refused);
    with(|s| {
        s.rows.clear();
        for (name, display) in seen {
            if let Ok(account) = AccountNumber::from_exact(name) {
                s.rows.insert(
                    account,
                    Row {
                        display_name: display.to_string(),
                        found: true,
                        ..Default::default()
                    },
                );
            }
        }
    });
}

/// Forward the fixed public feed to readers. Select only the public event
/// type and omit the subscription answer's contents. No local table access.
pub async fn public_events() -> Result<host::Update> {
    if pcp::envelope::is_view(&host::sender()) || host::sender() == pcp::envelope::HOST {
        return Err(Error::new(
            "A public card subscriber must be an app plugin.",
        ));
    }
    let mut updates = crate::feed::subscribe(crate::feed::For::Cards);
    let mut started = false;
    while let Some(update) = updates.next().await {
        let mut update = update?;
        update.answer = update.answer.map(|_| vec![]);
        update.events.retain(|body| {
            event_wire::unpack_body(body).is_some_and(|(service, index, data)| {
                index == 0
                    && service == psibase::account!("contacts").value
                    && ProfilesUi::decode(1, data).is_some()
            })
        });
        if update.answer.is_some() || !started || !update.events.is_empty() {
            if update.answer.is_none() {
                started = true;
            }
            pcp::rt::next(psio::to_pssz(&update))?;
        }
    }
    Err(Error::new("Public card subscription ended."))
}
