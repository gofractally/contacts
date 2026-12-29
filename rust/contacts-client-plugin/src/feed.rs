//! The host provides one subscription per service. Profile readers, public
//! card clients and the private key directory must share it. Each has its
//! own cursor and can be waiting for an independent read at a block.
//!
//! Keep the stream only while someone is reading. A late joiner starts
//! with a snapshot marker at the last observed block. Its own data comes
//! from a read at that block or later, never from another reader's answer.

use psibase_client_plugin::{
    host::{self, Update},
    kind, Error, Result, Stream,
};
use std::{
    cell::RefCell,
    collections::{BTreeMap, VecDeque},
    future::{poll_fn, Future},
    pin::Pin,
    rc::{Rc, Weak},
    task::{Poll, Waker},
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum For {
    Cards,
    Keys,
}

#[derive(Default)]
struct Cursor {
    pending: VecDeque<Result<Update>>,
    waiting: Option<Waker>,
    ended: bool,
}

impl Cursor {
    fn wake(&mut self) {
        if let Some(waker) = self.waiting.take() {
            waker.wake();
        }
    }

    fn push(&mut self, item: Result<Update>) {
        // Readers can be busy querying the node. Bound each backlog and
        // resync a reader that falls behind instead of losing a rotation.
        if self.ended {
            return;
        }
        if self.pending.len() >= 32 {
            self.pending.clear();
            self.ended = true;
            self.pending
                .push_back(Err(Error::of(kind::RESET, "Contacts reader fell behind")));
        } else {
            self.pending.push_back(item);
        }
        self.wake();
    }
}

struct Feed {
    stream: Stream<Update>,
    ended: bool,
    query: For,
    head: Option<(u32, Option<u32>)>,
    following: bool,
    next_id: u64,
    readers: BTreeMap<u64, Cursor>,
}

thread_local! {
    static CURRENT: RefCell<Weak<RefCell<Feed>>> = RefCell::default();
}

pub(crate) struct Subscription {
    feed: Rc<RefCell<Feed>>,
    id: u64,
}

pub(crate) fn subscribe(query: For) -> Subscription {
    CURRENT.with(|current| {
        let mut current = current.borrow_mut();
        let feed = current
            .upgrade()
            .filter(|feed| !feed.borrow().ended)
            .unwrap_or_else(|| {
                let stream = match query {
                    For::Cards => host::subscribe(crate::people::subscription()),
                    For::Keys => host::subscribe(crate::directory::picture::ASKED),
                };
                Rc::new(RefCell::new(Feed {
                    stream,
                    ended: false,
                    query,
                    head: None,
                    following: false,
                    next_id: 0,
                    readers: BTreeMap::new(),
                }))
            });
        *current = Rc::downgrade(&feed);
        let mut state = feed.borrow_mut();
        let id = state.next_id;
        state.next_id += 1;
        let mut cursor = Cursor::default();
        if let Some((block, time)) = state.head {
            cursor.push(Ok(Update {
                block,
                time,
                answer: Some(vec![]),
                events: vec![],
            }));
            if state.following {
                cursor.push(Ok(Update {
                    block,
                    time,
                    ..Default::default()
                }));
            }
        }
        state.readers.insert(id, cursor);
        drop(state);
        Subscription { feed, id }
    })
}

impl Subscription {
    pub(crate) async fn next(&mut self) -> Option<Result<Update>> {
        poll_fn(|cx| {
            let mut state = self.feed.borrow_mut();
            let cursor = state.readers.get_mut(&self.id).unwrap();
            if let Some(item) = cursor.pending.pop_front() {
                return Poll::Ready(Some(item));
            }
            if cursor.ended || state.ended {
                return Poll::Ready(None);
            }
            let item = match Pin::new(&mut state.stream.next()).poll(cx) {
                Poll::Pending => {
                    state.readers.get_mut(&self.id).unwrap().waiting = Some(cx.waker().clone());
                    return Poll::Pending;
                }
                Poll::Ready(item) => item,
            };
            let mut item = item;
            if let Some(Ok(update)) = &mut item {
                state.head = Some((update.block, update.time));
                state.following = update.answer.is_none();
                if state.query == For::Cards {
                    // Card readers use only the block of the snapshot.
                    // A directory reader will fetch its own rows at it.
                    update.answer = update.answer.take().map(|_| vec![]);
                }
            } else {
                state.ended = true;
            }
            for (&id, reader) in state.readers.iter_mut() {
                if id != self.id {
                    if let Some(item) = &item {
                        reader.push(item.clone());
                    } else {
                        reader.wake();
                    }
                }
            }
            Poll::Ready(item)
        })
        .await
    }
}

impl Drop for Subscription {
    fn drop(&mut self) {
        let mut state = self.feed.borrow_mut();
        state.readers.remove(&self.id);
        // The host stream wakes only its most recent poller. If that
        // reader went away, another one must take over the outstanding poll.
        for reader in state.readers.values_mut() {
            reader.wake();
        }
    }
}
