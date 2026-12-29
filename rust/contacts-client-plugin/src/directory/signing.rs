//! Public Key Directory. One in-memory working set and one event stream per
//! signed-in plugin instance. Never store a private key, message or signature.
//! A disconnected instance can attest to its last snapshot, not to changes
//! on a part of the network it cannot see.

use super::{api, picture};
use profiles_core::{ui::ProfilesUi, KIND_ROOTS};
use psibase_client_plugin::{self as pcp, host, Error, Result, Signal};
use std::{
    cell::RefCell,
    collections::{BTreeMap, BTreeSet},
    rc::Rc,
};

type Pair = (u64, u64);
type Ask = (u64, u64, u32);
type Reply = (u64, u64, u32, Vec<u8>, u32, Vec<u8>);
type Key = (u32, [u8; 33]);

const LIMIT: usize = 256;
const TYPE: &str = "application/x-psibase-signing-keys";
#[derive(Clone, Copy)]
struct Entry {
    current: Key,
    historical: Option<Key>,
    used: u64,
}

impl Entry {
    fn select(&self, version: u32) -> Option<(Key, u8)> {
        if version == 0 || version == self.current.0 {
            Some((self.current, 1))
        } else {
            self.historical.filter(|k| k.0 == version).map(|k| (k, 2))
        }
    }
}

#[derive(Default)]
struct Read {
    done: Signal,
    result: RefCell<Option<Result<Option<Entry>>>>,
}

impl Read {
    fn finish(&self, result: Result<Option<Entry>>) {
        self.result.replace(Some(result));
        self.done.notify_all();
    }
}

#[derive(Default)]
struct Directory {
    session: u64,
    // The host has exactly one service subscription slot. Keep the same
    // reader alive that the owner's Published Keys view uses.
    watch: Option<picture::Reader>,
    floor: u32,
    clock: u64,
    entries: BTreeMap<Pair, Entry>,
    pending: BTreeMap<Pair, (u32, Rc<Read>)>,
}

thread_local! {
    static DIRECTORY: RefCell<Directory> = RefCell::default();
}

fn with<T>(f: impl FnOnce(&mut Directory) -> T) -> T {
    DIRECTORY.with(|state| f(&mut state.borrow_mut()))
}

pub fn reset() {
    with(|d| {
        for (_, read) in d.pending.values() {
            read.finish(Err(Error::new("Key Directory session changed")));
        }
        *d = Directory {
            session: d.session + 1,
            ..Default::default()
        };
    });
}

fn invalid() -> Error {
    Error::new("Invalid Key Directory response")
}

fn decode(asks: &[Ask], bytes: &[u8]) -> Result<Vec<Option<Entry>>> {
    let rows: Vec<Reply> = psio::from_pssz(bytes).map_err(|_| invalid())?;
    if rows.len() != asks.len() {
        return Err(invalid());
    }
    let public = |bytes: Vec<u8>| -> Result<[u8; 33]> {
        if !matches!(bytes.first(), Some(2 | 3)) {
            return Err(invalid());
        }
        bytes.try_into().map_err(|_| invalid())
    };
    rows.into_iter()
        .zip(asks)
        .map(|((a, p, version, key, old, prior), &(who, app, want))| {
            if (a, p) != (who, app) {
                return Err(invalid());
            }
            let historical = match old {
                0 if prior.is_empty() => None,
                v if v != 0 && v == want && v < version => Some((v, public(prior)?)),
                _ => return Err(invalid()),
            };
            if version == 0 && key.is_empty() {
                return Ok(None);
            }
            if version == 0 {
                return Err(invalid());
            }
            Ok(Some(Entry {
                current: (version, public(key)?),
                historical,
                used: 0,
            }))
        })
        .collect()
}

async fn fetch(asks: &[Ask]) -> Result<Vec<Option<Entry>>> {
    let body = psio::to_pssz(&asks.to_vec());
    let floor = with(|d| d.floor);
    let bytes = if floor == 0 {
        host::query_as(TYPE, body).await?
    } else {
        // An event can arrive before its block becomes the head. Background
        // calls have no matching page whose floor can be relied upon.
        let answer = host::proxy()
            .read_at(
                host::Query {
                    content_type: TYPE.into(),
                    body,
                },
                floor,
            )
            .await?;
        if answer
            .block
            .as_ref()
            .is_some_and(|stamp| stamp.number < floor)
        {
            return Err(Error::new("Key Directory snapshot is behind the rotation"));
        }
        answer.body
    };
    decode(asks, &bytes)
}

impl Directory {
    fn begin(&mut self, ask: Ask) -> Rc<Read> {
        let read = Rc::new(Read::default());
        self.pending.insert((ask.0, ask.1), (ask.2, read.clone()));
        read
    }

    fn complete(&mut self, pair: Pair, read: &Rc<Read>, result: Result<Option<Entry>>) {
        // An event or a new session may have superseded this request.
        if !self
            .pending
            .get(&pair)
            .is_some_and(|(_, active)| Rc::ptr_eq(active, read))
        {
            return;
        }
        self.pending.remove(&pair);
        match result {
            Ok(Some(mut entry)) => {
                if self.entries.len() >= LIMIT && !self.entries.contains_key(&pair) {
                    if let Some(old) = self
                        .entries
                        .iter()
                        .min_by_key(|(_, e)| e.used)
                        .map(|(k, _)| *k)
                    {
                        self.entries.remove(&old);
                    }
                }
                self.clock += 1;
                entry.used = self.clock;
                self.entries.insert(pair, entry);
            }
            Ok(None) => {
                self.entries.remove(&pair);
            }
            Err(_) => {}
        }
        read.finish(result);
    }

    // Drop affected keys BEFORE the first await. Pending reads cannot
    // resurrect them. Ask for the former version as history, so even a
    // missed rotation over a disconnect is classified by the directory.
    fn refresh(&mut self, all: bool, changed: &BTreeSet<u64>) {
        let pairs: BTreeSet<Pair> = self
            .entries
            .keys()
            .chain(self.pending.keys())
            .filter(|pair| all || changed.contains(&pair.0))
            .copied()
            .collect();
        let mut batch = Vec::new();
        for pair in pairs {
            let pending = self.pending.remove(&pair);
            let want = self
                .entries
                .remove(&pair)
                .map(|e| e.current.0)
                .or_else(|| pending.as_ref().map(|p| p.0))
                .unwrap_or(0);
            let ask = (pair.0, pair.1, want);
            // Move waiters to the replacement request. The old task holds
            // a different token, so a late reply will be ignored.
            let read = self.begin(ask);
            if let Some((_, previous)) = pending {
                previous.finish(Err(Error::new("Key Directory snapshot changed")));
            }
            batch.push((ask, read));
        }
        if !batch.is_empty() {
            pcp::spawn(load(batch));
        }
    }
}

async fn load(batch: Vec<(Ask, Rc<Read>)>) -> Result<()> {
    for chunk in batch.chunks(api::MAX_ACCOUNTS) {
        // A shared Contacts snapshot can supersede a scheduled request
        // before its task runs. Only issue reads that still have waiters.
        let active = with(|d| {
            chunk
                .iter()
                .filter(|((a, p, _), read)| {
                    d.pending
                        .get(&(*a, *p))
                        .is_some_and(|(_, current)| Rc::ptr_eq(current, read))
                })
                .cloned()
                .collect::<Vec<_>>()
        });
        if active.is_empty() {
            continue;
        }
        let asks = active.iter().map(|(ask, _)| *ask).collect::<Vec<_>>();
        let answer = fetch(&asks).await;
        with(|d| {
            for (i, &((a, p, _), ref read)) in active.iter().enumerate() {
                d.complete(
                    (a, p),
                    read,
                    answer.as_ref().map(|rows| rows[i]).map_err(Clone::clone),
                );
            }
        });
    }
    Ok(())
}

/// The same authenticated LiveQuery serves the owner's list and signing
/// cache. The list itself is never exposed to a calling application.
pub fn update(update: &host::Update) {
    if (update.answer.is_none() && update.events.is_empty()) || with(|d| d.watch.is_none()) {
        return;
    }
    let service = api::number_of(api::SERVICE).unwrap();
    let changed = update
        .events
        .iter()
        .filter_map(|body| match picture::event(body, service)? {
            ProfilesUi::KeyPublished {
                account,
                kind: KIND_ROOTS,
                on: true,
                ..
            } => Some(account.value),
            _ => None,
        })
        .collect::<BTreeSet<_>>();
    let snapshot = update.answer.is_some();
    if snapshot || !changed.is_empty() {
        with(|d| {
            d.floor = if snapshot {
                update.block
            } else {
                d.floor.max(update.block)
            };
            d.refresh(snapshot, &changed);
        });
    }
}

pub fn fork() {
    with(|d| {
        d.entries.clear();
        d.floor = 0;
        for (_, (_, read)) in std::mem::take(&mut d.pending) {
            read.finish(Err(Error::new("Key Directory fork changed")));
        }
    });
}

async fn lookup(account: u64, app: u64, version: u32) -> Result<Option<(Key, u8)>> {
    let ask = (account, app, version);
    let pair = (account, app);
    let session = with(|d| d.session);
    // Guests have no service event stream. Never pin a key indefinitely
    // for a guest. The statement is still verified here, locally.
    if host::user().is_empty() {
        let mut rows = fetch(&[ask]).await?;
        if with(|d| d.session != session) {
            return Err(invalid());
        }
        return Ok(rows.pop().flatten().and_then(|row| row.select(version)));
    }
    // Concurrent sends and receives share a single read per account/app.
    // A superseded read or a different historical version may need a retry.
    for _ in 0..3 {
        let mut waiting = None;
        let hit = with(|d| -> Result<Option<Entry>> {
            if d.session != session {
                return Err(invalid());
            }
            if d.watch.is_none() {
                let reader = picture::Reader::open();
                reader.selects(false, true);
                d.watch = Some(reader);
            }
            if let Some(row) = d.entries.get_mut(&pair) {
                // Never let a made-up future version cause a network read.
                if version >= row.current.0 || row.select(version).is_some() {
                    d.clock += 1;
                    row.used = d.clock;
                    return Ok(Some(*row));
                }
            }
            if let Some(existing) = d.pending.get(&pair) {
                waiting = Some(existing.clone());
            } else {
                if d.pending.len() >= LIMIT {
                    return Err(Error::new("Key Directory busy"));
                }
                let read = d.begin(ask);
                waiting = Some((version, read.clone()));
                pcp::spawn(load(vec![(ask, read)]));
            }
            Ok(None)
        })?;
        if let Some(row) = hit {
            return Ok(row.select(version));
        }
        let (wanted, read) = waiting.unwrap();
        let done = read.done.wait();
        if read.result.borrow().is_none() {
            done.await;
        }
        if with(|d| d.session != session) {
            return Err(invalid());
        }
        if with(|d| d.pending.contains_key(&pair)) {
            continue;
        }
        let result = read.result.borrow().clone().ok_or_else(invalid)??;
        if result.is_none() {
            return Ok(None);
        }
        // Consult the cache again in case an event arrived with the reply.
        if wanted == version {
            return Ok(with(|d| {
                d.entries.get(&pair).and_then(|row| row.select(version))
            }));
        }
    }
    Err(Error::new("Key Directory changed while reading"))
}

pub async fn signing_key(account: String, app: String) -> Result<(u32, Vec<u8>)> {
    if host::user().is_empty() {
        return Err(Error::of(pcp::kind::NOT_SIGNED_IN, "sign in first"));
    }
    let (a, p) = api::number_of(&account)
        .zip(api::number_of(&app))
        .ok_or_else(|| Error::new("Invalid signer or application"))?;
    Ok(lookup(a, p, 0)
        .await?
        .map(|((version, key), _)| (version, key.to_vec()))
        .unwrap_or_default())
}

pub async fn verify(
    account: u64,
    app: u64,
    version: u32,
    context: &[u8],
    digest: &[u8; 32],
    signature: &[u8],
) -> Result<u8> {
    let chain_id =
        api::chain_id(&host::chain()).ok_or_else(|| Error::new("Invalid network identifier"))?;
    let scope = api::keys::Scope {
        chain_id,
        account,
        app,
    };
    let Some(((_, public), status)) = lookup(account, app, version).await? else {
        return Ok(0);
    };
    Ok(
        if api::keys::verify_for(&public, &scope, context, digest, signature) {
            status
        } else {
            0
        },
    )
}
