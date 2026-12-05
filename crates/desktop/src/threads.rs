//! **An identity's conversations, as this window asks the kernel for them**
//! (`light-client-requirements.md` §9, APP-015; `rhtn_ffi::threads`).
//!
//! The store is the kernel's since 2026-11-29 [author: "Now"]: the files,
//! their sealing, the framing of a record and the walk of a page were
//! written here once and in the phone's Kotlin once, and are written once
//! now, behind the boundary, where each identity keeps its own in its own
//! storage. What is left here is this window's use of it: a thread named
//! in the index as a message comes or goes, what is chosen about a party
//! changed and kept, and the newest pages read together, since this window
//! draws a thread from what is kept each time and holds none of it between.
//!
//! **The phone's rules are the rules** [author, 2026-11-29: "Android
//! wins"]: a choice is written whenever it is made, and whether a party's
//! last arrival went unattributed is held while this window runs and not
//! across a restart.

use rhtn_ffi::threads::{ThreadEntry, ThreadPage, ThreadPerson, ThreadRecord, ThreadSettled};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::{Arc, Mutex};

pub use rhtn_ffi::threads::Delivery;

/// How many messages a page holds.
pub const PAGE: usize = rhtn_ffi::threads::PAGE as usize;

/// **What the kernel keeps of an identity's threads**, as this window
/// reaches it: the participant's own calls, named so a test stands in for
/// them.
pub trait Kept: Send + Sync {
    /// The threads the index names.
    fn index(&self) -> Vec<ThreadEntry>;
    /// Write the whole index; false where it did not land.
    fn write_index(&self, entries: Vec<ThreadEntry>) -> bool;
    /// What is chosen about each party, and each thread's unread count.
    fn people(&self) -> HashMap<String, ThreadPerson>;
    /// Write everybody's; false where it did not land.
    fn write_people(&self, people: HashMap<String, ThreadPerson>) -> bool;
    /// Append one record; its id, or nothing where it was not taken.
    fn append(&self, peer: String, record: ThreadRecord) -> Option<i64>;
    /// The newest `n` messages before `before`.
    fn page(
        &self,
        peer: String,
        before: Option<i64>,
        n: u32,
        pending: Vec<ThreadSettled>,
    ) -> ThreadPage;
}

impl Kept for rhtn_ffi::client::Participant {
    fn index(&self) -> Vec<ThreadEntry> {
        self.thread_index()
    }
    fn write_index(&self, entries: Vec<ThreadEntry>) -> bool {
        self.thread_write_index(entries)
    }
    fn people(&self) -> HashMap<String, ThreadPerson> {
        self.thread_people()
    }
    fn write_people(&self, people: HashMap<String, ThreadPerson>) -> bool {
        self.thread_write_people(people)
    }
    fn append(&self, peer: String, record: ThreadRecord) -> Option<i64> {
        self.thread_append(peer, record)
    }
    fn page(
        &self,
        peer: String,
        before: Option<i64>,
        n: u32,
        pending: Vec<ThreadSettled>,
    ) -> ThreadPage {
        self.thread_page(peer, before, n, pending)
    }
}

/// One record of a thread: a message, or a delivery change to one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Record {
    /// Something said.
    Said {
        /// Whether this identity said it.
        mine: bool,
        /// Who said it, as the thread shows them.
        who: String,
        /// What was said.
        text: String,
        /// Where its sending stood as it was written.
        delivery: Delivery,
        /// Why, where it was refused.
        reason: Option<String>,
    },
    /// A delivery change to a message written earlier.
    Settled {
        /// The message, by its id.
        id: u64,
        /// Where its sending now stands.
        delivery: Delivery,
        /// Why, where it was refused.
        reason: Option<String>,
    },
}

/// One message, as a thread shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Message {
    /// Its id: where its record starts in the thread's file.
    pub id: u64,
    /// Whether this identity said it.
    pub mine: bool,
    /// Who said it.
    pub who: String,
    /// What was said.
    pub text: String,
    /// Where its sending stands.
    pub delivery: Delivery,
    /// Why, where it was refused.
    pub reason: Option<String>,
    /// Unix timestamp in seconds when this message was sent or received (`0` for legacy records).
    pub at: i64,
}

/// A thread as the index lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// The other party's keyhash, as hex.
    pub peer: String,
    /// What they are called there.
    pub name: String,
    /// Whether the last word went by a direct path.
    pub direct: bool,
    /// The identity that holds the thread, as hex.
    pub by: String,
}

/// A page read backwards: the messages oldest first, where the page before
/// it ends, the delivery changes met for messages earlier still, and
/// whether a record did not open.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Page {
    /// The messages, oldest first.
    pub messages: Vec<Message>,
    /// Where the page before this one ends.
    pub before: Option<u64>,
    /// Changes met for messages that lie earlier.
    pub pending: HashMap<u64, (Delivery, Option<String>)>,
    /// Whether a record did not open.
    pub broken: bool,
}

/// **What this person has chosen about one party** [author, 2026-11-23],
/// and the thread's unread count with it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Chosen {
    /// **The colour they are shown in**, by the palette's name; none for
    /// the one their key gives them.
    pub colour: Option<String>,
    /// **Muted**: arrivals are kept and counted on the thread's card, and
    /// do not raise the direct-message orb.
    pub muted: bool,
    /// **Notifications muted**: arrivals count as any do, and are not told.
    pub silent: bool,
    /// **Blocked**: arrivals are dropped as they come, never kept or shown.
    pub blocked: bool,
    /// What arrived since the thread was last on screen.
    pub unread: u32,
    /// **Its last arrival could not be attributed** [author, 2026-11-19]:
    /// the thread is shown under the alias it carried, marked unverified,
    /// and not answered from here [author, 2026-11-20], until a message
    /// from them is attributed. Not a choice, and **held while this window
    /// runs and no longer**, as the phone holds it.
    pub unverified: bool,
}

impl Chosen {
    fn of(p: ThreadPerson, unverified: bool) -> Chosen {
        Chosen {
            colour: p.colour,
            muted: p.muted,
            silent: p.silent,
            blocked: p.blocked,
            unread: p.unread,
            unverified,
        }
    }

    fn kept(&self) -> ThreadPerson {
        ThreadPerson {
            colour: self.colour.clone(),
            muted: self.muted,
            silent: self.silent,
            blocked: self.blocked,
            unread: self.unread,
        }
    }
}

/// One identity's threads, as the kernel keeps them.
pub struct Threads {
    kept: Arc<dyn Kept>,
    by: String,
    /// One change to the choices at a time: each is a read, a change and a
    /// write of the whole.
    people: Mutex<()>,
    /// The parties whose last arrival went unattributed, while this runs.
    unverified: Mutex<BTreeSet<String>>,
}

impl Threads {
    /// The threads `kept` holds for the identity `by`, its keyhash in hex.
    #[must_use]
    pub fn new(kept: Arc<dyn Kept>, by: &str) -> Threads {
        Threads {
            kept,
            by: by.to_string(),
            people: Mutex::new(()),
            unverified: Mutex::new(BTreeSet::new()),
        }
    }

    fn unverified(&self) -> BTreeSet<String> {
        self.unverified
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    /// What is chosen about each party, and what is held of them besides.
    #[must_use]
    pub fn people(&self) -> BTreeMap<String, Chosen> {
        let unverified = self.unverified();
        let mut all: BTreeMap<String, Chosen> = self
            .kept
            .people()
            .into_iter()
            .map(|(peer, p)| {
                let marked = unverified.contains(&peer);
                (peer, Chosen::of(p, marked))
            })
            .collect();
        for peer in unverified {
            all.entry(peer).or_insert_with(|| Chosen {
                unverified: true,
                ..Chosen::default()
            });
        }
        all
    }

    /// **Change what is chosen about `peer`**, and keep it; what it is now.
    /// A party about whom nothing is chosen is not written at all.
    pub fn choose(&self, peer: &str, change: impl FnOnce(&mut Chosen)) -> Result<Chosen, String> {
        let _held = self
            .people
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let mut all = self.people();
        let mut c = all.get(peer).cloned().unwrap_or_default();
        change(&mut c);
        {
            let mut marked = self
                .unverified
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if c.unverified {
                marked.insert(peer.to_string());
            } else {
                marked.remove(peer);
            }
        }
        all.insert(peer.to_string(), c.clone());
        let written: HashMap<String, ThreadPerson> = all
            .into_iter()
            .map(|(peer, c)| (peer, c.kept()))
            .filter(|(_, p)| *p != ThreadPerson::default())
            .collect();
        if self.kept.write_people(written) {
            Ok(c)
        } else {
            Err("the storage did not take it".into())
        }
    }

    /// The threads the index names, each with the identity that holds it.
    #[must_use]
    pub fn index(&self) -> Vec<Entry> {
        self.kept
            .index()
            .into_iter()
            .map(|e| Entry {
                peer: e.peer,
                name: e.name,
                direct: e.direct,
                by: self.by.clone(),
            })
            .collect()
    }

    /// Write the whole index.
    pub fn write_index(&self, entries: &[Entry]) -> Result<(), String> {
        let entries = entries
            .iter()
            .map(|e| ThreadEntry {
                peer: e.peer.clone(),
                name: e.name.clone(),
                direct: e.direct,
            })
            .collect();
        if self.kept.write_index(entries) {
            Ok(())
        } else {
            Err("the storage did not take the index".into())
        }
    }

    /// **Name a thread in the index**, adding it or renaming it; the index
    /// is untouched where it already says so.
    pub fn list(&self, peer: &str, name: &str) -> Result<(), String> {
        let mut all = self.index();
        match all.iter_mut().find(|e| e.peer == peer) {
            Some(e) if e.name == name => return Ok(()),
            Some(e) => e.name = name.to_string(),
            None => all.push(Entry {
                peer: peer.to_string(),
                name: name.to_string(),
                // this window follows no path, so it claims none
                direct: false,
                by: self.by.clone(),
            }),
        }
        self.write_index(&all)
    }

    /// **Append one record to the thread with `peer`**: its id, or that the
    /// storage did not take it.
    pub fn append(&self, peer: &str, record: &Record) -> Result<u64, String> {
        let record = match record.clone() {
            Record::Said {
                mine,
                who,
                text,
                delivery,
                reason,
            } => ThreadRecord::Said {
                mine,
                who,
                text,
                delivery,
                reason,
                at: std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(0)),
            },
            Record::Settled {
                id,
                delivery,
                reason,
            } => ThreadRecord::Settled {
                settled: ThreadSettled {
                    id: i64::try_from(id).map_err(|_| "no such message")?,
                    delivery,
                    reason,
                },
            },
        };
        self.kept
            .append(peer.to_string(), record)
            .and_then(|id| u64::try_from(id).ok())
            .ok_or_else(|| "the storage did not take it".to_string())
    }

    /// **The newest page with `peer`, and `earlier` pages before it**, as
    /// the phone's "earlier messages" asks for them one at a time: each
    /// read before the one after it, oldest first, the walk stopping at
    /// the file's start.
    #[must_use]
    pub fn newest(&self, peer: &str, earlier: usize) -> Page {
        let mut page = self.page(peer, None, PAGE, HashMap::new());
        for _ in 0..earlier {
            let Some(before) = page.before else { break };
            let older = self.page(peer, Some(before), PAGE, page.pending.clone());
            let mut messages = older.messages;
            messages.extend(page.messages);
            page = Page {
                messages,
                before: older.before,
                pending: older.pending,
                broken: page.broken || older.broken,
            };
        }
        page
    }

    /// **The newest `n` messages before `before`** (the file's end where
    /// none), delivery changes folded in — `pending` carries the ones an
    /// earlier page met for messages that lie here.
    #[must_use]
    pub fn page(
        &self,
        peer: &str,
        before: Option<u64>,
        n: usize,
        pending: HashMap<u64, (Delivery, Option<String>)>,
    ) -> Page {
        let pending = pending
            .into_iter()
            .filter_map(|(id, (delivery, reason))| {
                Some(ThreadSettled {
                    id: i64::try_from(id).ok()?,
                    delivery,
                    reason,
                })
            })
            .collect();
        let page = self.kept.page(
            peer.to_string(),
            before.and_then(|b| i64::try_from(b).ok()),
            u32::try_from(n).unwrap_or(u32::MAX),
            pending,
        );
        Page {
            messages: page
                .messages
                .into_iter()
                .filter_map(|m| {
                    Some(Message {
                        id: u64::try_from(m.id).ok()?,
                        mine: m.mine,
                        who: m.who,
                        text: m.text,
                        delivery: m.delivery,
                        reason: m.reason,
                        at: m.at,
                    })
                })
                .collect(),
            before: page.before.and_then(|b| u64::try_from(b).ok()),
            pending: page
                .pending
                .into_iter()
                .filter_map(|s| Some((u64::try_from(s.id).ok()?, (s.delivery, s.reason))))
                .collect(),
            broken: page.broken,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What a kernel would keep, held in memory: messages by the order
    /// they came, their ids ten apart, and no record that is not a message.
    #[derive(Default)]
    struct Held {
        index: Mutex<Vec<ThreadEntry>>,
        people: Mutex<HashMap<String, ThreadPerson>>,
        said: Mutex<HashMap<String, Vec<rhtn_ffi::threads::ThreadMessage>>>,
        writes: Mutex<u32>,
    }

    impl Kept for Held {
        fn index(&self) -> Vec<ThreadEntry> {
            self.index.lock().unwrap().clone()
        }
        fn write_index(&self, entries: Vec<ThreadEntry>) -> bool {
            *self.index.lock().unwrap() = entries;
            true
        }
        fn people(&self) -> HashMap<String, ThreadPerson> {
            self.people.lock().unwrap().clone()
        }
        fn write_people(&self, people: HashMap<String, ThreadPerson>) -> bool {
            *self.people.lock().unwrap() = people;
            *self.writes.lock().unwrap() += 1;
            true
        }
        fn append(&self, peer: String, record: ThreadRecord) -> Option<i64> {
            let ThreadRecord::Said {
                mine,
                who,
                text,
                delivery,
                reason,
                at,
            } = record
            else {
                return Some(-1);
            };
            let mut all = self.said.lock().unwrap();
            let thread = all.entry(peer).or_default();
            let id = thread.len() as i64 * 10;
            thread.push(rhtn_ffi::threads::ThreadMessage {
                id,
                mine,
                who,
                text,
                delivery,
                reason,
                at,
            });
            Some(id)
        }
        fn page(
            &self,
            peer: String,
            before: Option<i64>,
            n: u32,
            _pending: Vec<ThreadSettled>,
        ) -> ThreadPage {
            let all = self.said.lock().unwrap();
            let thread = all.get(&peer).cloned().unwrap_or_default();
            let upto = before.map_or(thread.len(), |b| (b / 10) as usize);
            let from = upto.saturating_sub(n as usize);
            ThreadPage {
                messages: thread[from..upto].to_vec(),
                before: (from > 0).then(|| from as i64 * 10),
                pending: vec![],
                broken: false,
            }
        }
    }

    fn threads() -> (Arc<Held>, Threads) {
        let held = Arc::new(Held::default());
        (held.clone(), Threads::new(held, "me"))
    }

    fn said(n: usize) -> Record {
        Record::Said {
            mine: n.is_multiple_of(2),
            who: "me".into(),
            text: format!("message {n}"),
            delivery: Delivery::Sent,
            reason: None,
        }
    }

    // functional: APP-015
    #[test]
    fn the_newest_pages_are_read_together_oldest_first() {
        let (_, t) = threads();
        for n in 0..120 {
            t.append("peer", &said(n)).unwrap();
        }
        let newest = t.newest("peer", 0);
        assert_eq!(newest.messages.len(), PAGE);
        assert_eq!(newest.messages[0].text, "message 70");
        assert!(newest.before.is_some());
        let two = t.newest("peer", 1);
        assert_eq!(two.messages.len(), 2 * PAGE);
        assert_eq!(two.messages[0].text, "message 20");
        assert_eq!(two.messages.last().unwrap().text, "message 119");
        // more pages asked for than there are stops at the thread's start
        let all = t.newest("peer", 9);
        assert_eq!(all.messages.len(), 120);
        assert_eq!(all.before, None);
        // a thread nobody has is an empty page
        assert_eq!(t.newest("nobody", 3), Page::default());
    }

    // functional: APP-015
    #[test]
    fn a_thread_is_listed_once_and_renamed_in_place() {
        let (held, t) = threads();
        t.list("aa", "aa").unwrap();
        t.list("bb", "Sam").unwrap();
        t.list("aa", "Dana").unwrap();
        t.list("aa", "Dana").unwrap();
        let listed: Vec<(String, String)> =
            t.index().into_iter().map(|e| (e.peer, e.name)).collect();
        assert_eq!(
            listed,
            [("aa".into(), "Dana".into()), ("bb".into(), "Sam".into())]
        );
        assert!(t.index().iter().all(|e| e.by == "me" && !e.direct));
        assert_eq!(held.index.lock().unwrap().len(), 2);
    }

    #[test]
    fn a_choice_is_kept_when_it_is_made_and_nothing_chosen_is_not_written() {
        let (held, t) = threads();
        let c = t.choose("aa", |c| c.muted = true).unwrap();
        assert!(c.muted);
        assert_eq!(t.people().get("aa"), Some(&c));
        // a count beside it, kept with it
        t.choose("aa", |c| c.unread += 2).unwrap();
        assert_eq!(held.people.lock().unwrap()["aa"].unread, 2);
        // back to nothing chosen is nothing written of them
        t.choose("aa", |c| *c = Chosen::default()).unwrap();
        assert!(held.people.lock().unwrap().is_empty());
        assert!(t.people().is_empty());
        // **written whenever it is made**, changed or not, as the phone does
        let before = *held.writes.lock().unwrap();
        t.choose("aa", |_| {}).unwrap();
        assert_eq!(*held.writes.lock().unwrap(), before + 1);
    }

    #[test]
    fn an_unattributed_arrival_is_held_while_this_runs_and_is_not_written() {
        let (held, t) = threads();
        t.choose("aa", |c| {
            c.unverified = true;
            c.unread += 1;
        })
        .unwrap();
        assert!(t.people()["aa"].unverified);
        // what the kernel was handed says nothing of it
        assert_eq!(
            held.people.lock().unwrap()["aa"],
            ThreadPerson {
                unread: 1,
                ..ThreadPerson::default()
            }
        );
        // seen, with nothing else chosen: still marked, though nothing is kept
        t.choose("aa", |c| c.unread = 0).unwrap();
        assert!(held.people.lock().unwrap().is_empty());
        assert!(t.people()["aa"].unverified);
        // and a window opened afresh over the same store does not have it
        let again = Threads::new(held, "me");
        assert!(again.people().is_empty());
        // an attributed arrival clears it
        t.choose("aa", |c| c.unverified = false).unwrap();
        assert!(t.people().is_empty());
    }
}
