//! **An identity's conversations at rest** (`light-client-requirements.md`
//! §9, APP-015) [author, 2026-11-14]: sealed files in the identity's own
//! storage, under a key no shell holds. One file per thread, each message
//! appended as it accumulates rather than the history resealed whole; an
//! index naming the threads for the list screen, rewritten when a thread is
//! added or renamed and never on a message; and a thread read **lazily**,
//! backwards, a page at a time, so nothing of a thread not opened is
//! decrypted at start. Nothing here has a retention window
//! (`network-design.md` §7.5.1).
//!
//! A record is `[len][sealed][len]`, the trailing length so the file is
//! walked backwards; the label a record is sealed under names the identity,
//! the thread and the record's own offset, so a record cannot be moved from
//! one place to another. A record's offset is the message's id: unique in
//! its thread, monotonic, and what a delivery change names.
//!
//! **This was each shell's own**, written once in Kotlin and once in the
//! desktop's Rust over the kernel's sealing, and is the kernel's since
//! 2026-11-29 [author: "Now"]: §9 has the threads among what the kernel
//! persists, and a store kept above the boundary is a store a third shell
//! writes again. The phone's is the one carried where the two differed
//! [author, 2026-11-29: "Android wins"], so the bytes a phone already holds
//! read on.

use crate::device::Storage;
use std::collections::HashMap;

/// How many messages a page holds.
pub const PAGE: u32 = 50;

const INDEX: &str = "dm/index";
const PEOPLE: &str = "dm/people";

/// The file a thread with `peer` is kept in.
fn file_of(peer: &str) -> String {
    format!("dm/{peer}")
}

/// Where a message's sending stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum Delivery {
    /// Handed to the kernel and not yet answered for.
    Sending,
    /// Taken by the path it went on.
    Sent,
    /// Refused, or given up on.
    Unsent,
}

impl Delivery {
    /// As a record names it.
    fn name(self) -> &'static str {
        match self {
            Delivery::Sending => "SENDING",
            Delivery::Sent => "SENT",
            Delivery::Unsent => "UNSENT",
        }
    }

    fn of(name: &str) -> Option<Delivery> {
        [Delivery::Sending, Delivery::Sent, Delivery::Unsent]
            .into_iter()
            .find(|d| d.name() == name)
    }
}

/// A thread as the index lists it: enough for the list screen, nothing of
/// what was said.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ThreadEntry {
    /// The other party's keyhash, as hex.
    pub peer: String,
    /// What they are called there.
    pub name: String,
    /// Whether the last word went by a direct path.
    pub direct: bool,
}

/// A delivery change to one message.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ThreadSettled {
    /// The message, by its id.
    pub id: i64,
    /// Where its sending now stands.
    pub delivery: Delivery,
    /// Why, where it was refused.
    pub reason: Option<String>,
}

/// One record of a thread file: a message, or a delivery change to one.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum ThreadRecord {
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
        /// Unix seconds when the message was sent or received (0 when absent on legacy records).
        at: i64,
    },
    /// A delivery change to a message written earlier.
    Settled {
        /// The change.
        settled: ThreadSettled,
    },
}

/// One message of a page.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ThreadMessage {
    /// Its id: where its record starts in the thread's file.
    pub id: i64,
    /// Whether this identity said it.
    pub mine: bool,
    /// Who said it.
    pub who: String,
    /// What was said.
    pub text: String,
    /// Where its sending stands, every change met folded in.
    pub delivery: Delivery,
    /// Why, where it was refused.
    pub reason: Option<String>,
    /// Unix seconds when the message was sent or received (0 when absent on legacy records).
    pub at: i64,
}

/// **A page read backwards**: the messages in file order, where the page
/// before it ends (nothing: the file's start was reached), delivery changes
/// met whose message lies earlier still, and whether a record refused to
/// open — the walk stops there and what opened is returned.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ThreadPage {
    /// The messages, oldest first.
    pub messages: Vec<ThreadMessage>,
    /// Where the page before this one ends.
    pub before: Option<i64>,
    /// Changes met for messages that lie earlier.
    pub pending: Vec<ThreadSettled>,
    /// Whether a record did not open.
    pub broken: bool,
}

/// **What this identity chose about somebody it talks to, and the thread's
/// unread count** [author, 2026-11-23].
#[derive(Debug, Clone, PartialEq, Eq, Default, uniffi::Record)]
pub struct ThreadPerson {
    /// The colour chosen for them, where one was.
    pub colour: Option<String>,
    /// Whether they are muted.
    pub muted: bool,
    /// Whether what they send raises no notice.
    pub silent: bool,
    /// Whether what they send is dropped as it comes.
    pub blocked: bool,
    /// How many of their messages are unread.
    pub unread: u32,
}

/// A string as JSON writes one.
fn quote(s: &str) -> String {
    serde_json::Value::String(s.to_string()).to_string()
}

fn quoted(s: &Option<String>) -> String {
    s.as_deref().map_or_else(|| "null".to_string(), quote)
}

fn text(v: Option<&serde_json::Value>) -> Option<String> {
    v.and_then(|v| v.as_str()).map(str::to_owned)
}

fn flag(v: Option<&serde_json::Value>) -> bool {
    v.and_then(|v| v.as_bool()).unwrap_or(false)
}

/// A record as its line of JSON, the fields in the order the phone wrote
/// them.
pub(crate) fn encode(r: &ThreadRecord) -> String {
    match r {
        ThreadRecord::Said {
            mine,
            who,
            text,
            delivery,
            reason,
            at,
        } => {
            if *at > 0 {
                format!(
                    "{{\"mine\":{mine},\"who\":{},\"text\":{},\"delivery\":{},\"reason\":{},\"at\":{at}}}",
                    quote(who),
                    quote(text),
                    quote(delivery.name()),
                    quoted(reason),
                )
            } else {
                format!(
                    "{{\"mine\":{mine},\"who\":{},\"text\":{},\"delivery\":{},\"reason\":{}}}",
                    quote(who),
                    quote(text),
                    quote(delivery.name()),
                    quoted(reason),
                )
            }
        }
        ThreadRecord::Settled { settled } => format!(
            "{{\"settle\":{},\"delivery\":{},\"reason\":{}}}",
            settled.id,
            quote(settled.delivery.name()),
            quoted(&settled.reason),
        ),
    }
}

/// A record out of its line, or nothing where the line is not one: a
/// delivery it does not name among them.
pub(crate) fn decode(line: &str) -> Option<ThreadRecord> {
    let v: serde_json::Value = serde_json::from_str(line).ok()?;
    let o = v.as_object()?;
    let delivery = Delivery::of(o.get("delivery")?.as_str()?)?;
    let reason = text(o.get("reason"));
    // a number, whole or not: a fraction is cut off, as the phone read it
    let settle = o
        .get("settle")
        .and_then(|s| s.as_i64().or_else(|| s.as_f64().map(|f| f as i64)));
    Some(match settle {
        Some(id) => ThreadRecord::Settled {
            settled: ThreadSettled {
                id,
                delivery,
                reason,
            },
        },
        None => ThreadRecord::Said {
            mine: flag(o.get("mine")),
            who: text(o.get("who")).unwrap_or_default(),
            text: text(o.get("text")).unwrap_or_default(),
            delivery,
            reason,
            at: o
                .get("at")
                .and_then(|t| t.as_i64().or_else(|| t.as_f64().map(|f| f as i64)))
                .unwrap_or(0),
        },
    })
}

/// A length as a frame carries it, or -1 where four bytes are not there.
fn length(b: &[u8]) -> i64 {
    match <[u8; 4]>::try_from(b) {
        Ok(four) => i64::from(i32::from_be_bytes(four)),
        Err(_) => -1,
    }
}

/// Seal bytes under a label.
pub(crate) type Seal<'a> = &'a dyn Fn(&str, &[u8]) -> Vec<u8>;

/// Open what was sealed under a label, or refuse.
pub(crate) type Unseal<'a> = &'a dyn Fn(&str, &[u8]) -> Option<Vec<u8>>;

/// **One identity's store**, over its own storage and its own sealing.
pub(crate) struct Threads<'a> {
    /// Where the files are.
    pub files: &'a dyn Storage,
    /// Seal bytes under a label.
    pub seal: Seal<'a>,
    /// Open them, or refuse.
    pub unseal: Unseal<'a>,
    /// The identity, as hex: the first part of every label.
    pub by: String,
}

impl Threads<'_> {
    fn label(&self, peer: &str, at: i64) -> String {
        format!("{}/{}/@{at}", self.by, file_of(peer))
    }

    fn opened(&self, name: &str) -> Option<serde_json::Value> {
        let bytes = self.files.read(name.to_string())?;
        let open = (self.unseal)(&format!("{}/{name}", self.by), &bytes)?;
        serde_json::from_str(&String::from_utf8_lossy(&open)).ok()
    }

    fn written(&self, name: &str, json: String) -> bool {
        let sealed = (self.seal)(&format!("{}/{name}", self.by), json.as_bytes());
        self.files.write(name.to_string(), sealed)
    }

    /// The threads the index names; none where there is no index or it does
    /// not open.
    pub fn index(&self) -> Vec<ThreadEntry> {
        let Some(v) = self.opened(INDEX) else {
            return Vec::new();
        };
        v.as_array()
            .map(Vec::as_slice)
            .unwrap_or_default()
            .iter()
            .filter_map(|e| {
                let peer = text(e.get("peer"))?;
                Some(ThreadEntry {
                    name: text(e.get("name")).unwrap_or_else(|| peer.clone()),
                    direct: flag(e.get("direct")),
                    peer,
                })
            })
            .collect()
    }

    /// Write the whole index; false where it did not land.
    pub fn write_index(&self, entries: &[ThreadEntry]) -> bool {
        let each: Vec<String> = entries
            .iter()
            .map(|e| {
                format!(
                    "{{\"peer\":{},\"name\":{},\"direct\":{}}}",
                    quote(&e.peer),
                    quote(&e.name),
                    e.direct
                )
            })
            .collect();
        self.written(INDEX, format!("[{}]", each.join(",")))
    }

    /// **What this identity chose about the people it talks to, and each
    /// thread's unread count**: one sealed file beside the index, so the
    /// index is still written only when a thread is added or renamed. None
    /// where there is none or it does not open.
    pub fn people(&self) -> HashMap<String, ThreadPerson> {
        let Some(v) = self.opened(PEOPLE) else {
            return HashMap::new();
        };
        let Some(o) = v.as_object() else {
            return HashMap::new();
        };
        o.iter()
            .map(|(peer, e)| {
                let unread = e
                    .get("unread")
                    .and_then(|n| n.as_f64())
                    .map_or(0, |n| (n as i32).max(0) as u32);
                (
                    peer.clone(),
                    ThreadPerson {
                        colour: text(e.get("colour")),
                        muted: flag(e.get("muted")),
                        silent: flag(e.get("silent")),
                        blocked: flag(e.get("blocked")),
                        unread,
                    },
                )
            })
            .collect()
    }

    /// Write everybody's; false where it did not land.
    pub fn write_people(&self, people: &HashMap<String, ThreadPerson>) -> bool {
        // in a settled order, so the same choices are the same bytes sealed
        let mut each: Vec<(&String, &ThreadPerson)> = people.iter().collect();
        each.sort_by(|a, b| a.0.cmp(b.0));
        let each: Vec<String> = each
            .into_iter()
            .map(|(peer, p)| {
                format!(
                    "{}:{{\"colour\":{},\"muted\":{},\"silent\":{},\"blocked\":{},\"unread\":{}}}",
                    quote(peer),
                    quoted(&p.colour),
                    p.muted,
                    p.silent,
                    p.blocked,
                    p.unread
                )
            })
            .collect();
        self.written(PEOPLE, format!("{{{}}}", each.join(",")))
    }

    /// Append one record to the thread with `peer`; the record's id (its
    /// offset), or nothing where the file did not take it.
    pub fn append(&self, peer: &str, record: &ThreadRecord) -> Option<i64> {
        let name = file_of(peer);
        let at = i64::try_from(self.files.size(name.clone())).ok()?;
        let sealed = (self.seal)(&self.label(peer, at), encode(record).as_bytes());
        let len = i32::try_from(sealed.len()).ok()?.to_be_bytes();
        let mut framed = Vec::with_capacity(sealed.len() + 8);
        framed.extend_from_slice(&len);
        framed.extend_from_slice(&sealed);
        framed.extend_from_slice(&len);
        self.files.append(name, framed).then_some(at)
    }

    /// The newest `n` messages before `before` (the file's end where
    /// nothing), delivery changes folded in — `pending` carries the ones an
    /// earlier page met for messages that lie here.
    pub fn page(
        &self,
        peer: &str,
        before: Option<i64>,
        n: u32,
        pending: Vec<ThreadSettled>,
    ) -> ThreadPage {
        let name = file_of(peer);
        let read = |at: i64, len: i64| -> Option<Vec<u8>> {
            let at = u64::try_from(at).ok()?;
            let len = u32::try_from(len).ok()?;
            self.files.read_at(name.clone(), at, len)
        };
        let mut at =
            before.unwrap_or_else(|| i64::try_from(self.files.size(name.clone())).unwrap_or(0));
        let mut settles: HashMap<i64, ThreadSettled> =
            pending.into_iter().map(|s| (s.id, s)).collect();
        let mut out: Vec<ThreadMessage> = Vec::new();
        let mut broken = false;
        while (out.len() as u32) < n && at >= 8 {
            let len = read(at - 4, 4).map_or(-1, |tail| length(&tail));
            let start = at - 4 - len - 4;
            if len < 0 || start < 0 {
                broken = true;
                break;
            }
            let (Some(sealed), Some(head)) = (read(start + 4, len), read(start, 4)) else {
                broken = true;
                break;
            };
            if length(&head) != len {
                broken = true;
                break;
            }
            let record = (self.unseal)(&self.label(peer, start), &sealed)
                .and_then(|open| decode(&String::from_utf8_lossy(&open)));
            match record {
                None => {
                    broken = true;
                    break;
                }
                // walking backwards, the older change to one message is the
                // one met last, and it is the one kept
                Some(ThreadRecord::Settled { settled }) => {
                    settles.insert(settled.id, settled);
                }
                Some(ThreadRecord::Said {
                    mine,
                    who,
                    text,
                    delivery,
                    reason,
                    at: msg_at,
                }) => {
                    let settled = settles.remove(&start);
                    // a change that gives no reason leaves the message's own
                    let (delivery, reason) = match settled {
                        Some(s) => (s.delivery, s.reason.or(reason)),
                        None => (delivery, reason),
                    };
                    out.push(ThreadMessage {
                        id: start,
                        mine,
                        who,
                        text,
                        delivery,
                        reason,
                        at: msg_at,
                    });
                }
            }
            at = start;
        }
        out.reverse();
        let mut pending: Vec<ThreadSettled> = settles.into_values().collect();
        pending.sort_by_key(|s| s.id);
        ThreadPage {
            messages: out,
            before: (at > 0 && !broken).then_some(at),
            pending,
            broken,
        }
    }

    /// **Export every sealed thread file as plaintext `(path, bytes)`** for
    /// inclusion inside the identity-encrypted backup envelope [bench,
    /// 2026-11-30]. Each thread file (`dm/<peer>`) is walked forward from
    /// offset 0 and emitted as `<old_offset>\t<json_record>\n` lines so
    /// [`Self::import_snapshot`] can re-seal under a new device's storage
    /// key and remap `Settled.id` offsets exactly.
    pub fn export_snapshot(&self) -> Vec<(String, Vec<u8>)> {
        let mut out = Vec::new();
        for meta in [INDEX, PEOPLE] {
            if let Some(bytes) = self.files.read(meta.to_string())
                && let Some(plain) = (self.unseal)(&format!("{}/{meta}", self.by), &bytes)
            {
                out.push((meta.to_string(), plain));
            }
        }
        for entry in self.index() {
            let name = file_of(&entry.peer);
            let total = i64::try_from(self.files.size(name.clone())).unwrap_or(0);
            if total <= 0 {
                continue;
            }
            let mut at: i64 = 0;
            let mut lines = String::new();
            while at + 8 <= total {
                let Some(head) = self.files.read_at(name.clone(), at as u64, 4) else {
                    break;
                };
                let n = length(&head);
                if n <= 0 || at + 8 + n > total {
                    break;
                }
                let Some(sealed) = self.files.read_at(name.clone(), (at + 4) as u64, n as u32)
                else {
                    break;
                };
                let Some(plain) = (self.unseal)(&self.label(&entry.peer, at), &sealed) else {
                    break;
                };
                let Ok(line) = std::str::from_utf8(&plain) else {
                    break;
                };
                lines.push_str(&at.to_string());
                lines.push('\t');
                lines.push_str(line);
                lines.push('\n');
                at += 8 + n;
            }
            if !lines.is_empty() {
                out.push((name, lines.into_bytes()));
            }
        }
        out
    }

    /// **Restore a plaintext snapshot from a backup**, re-sealing `dm/index`,
    /// `dm/people`, and every `dm/<peer>` record under this device's own
    /// storage key and remapping `Settled.id` offsets [bench, 2026-11-30].
    pub fn import_snapshot(&self, snapshot: &[(String, Vec<u8>)]) -> usize {
        let mut restored_records = 0usize;
        for (name, plain) in snapshot {
            if name == INDEX || name == PEOPLE {
                if let Ok(json) = std::str::from_utf8(plain) {
                    self.written(name, json.to_string());
                }
                continue;
            }
            let Some(peer) = name.strip_prefix("dm/") else {
                continue;
            };
            if peer.is_empty() || peer.contains('/') {
                continue;
            }
            // Start cleanly on a fresh/restored thread file so offsets are
            // deterministic and duplicates are not appended twice.
            if self.files.size(name.clone()) > 0 {
                continue;
            }
            let Ok(text) = std::str::from_utf8(plain) else {
                continue;
            };
            let mut map: HashMap<i64, i64> = HashMap::new();
            for row in text.lines() {
                let Some((old_str, json_line)) = row.split_once('\t') else {
                    continue;
                };
                let Ok(old_id) = old_str.parse::<i64>() else {
                    continue;
                };
                let Some(mut rec) = decode(json_line) else {
                    continue;
                };
                if let ThreadRecord::Settled { ref mut settled } = rec
                    && let Some(&mapped) = map.get(&settled.id)
                {
                    settled.id = mapped;
                }
                if let Some(new_id) = self.append(peer, &rec) {
                    map.insert(old_id, new_id);
                    restored_records += 1;
                }
            }
        }
        restored_records
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    /// Files in memory, appended and read in ranges as a platform's are.
    #[derive(Default)]
    struct Files(Mutex<HashMap<String, Vec<u8>>>);

    impl Storage for Files {
        fn read(&self, name: String) -> Option<Vec<u8>> {
            self.0.lock().unwrap().get(&name).cloned()
        }
        fn write(&self, name: String, bytes: Vec<u8>) -> bool {
            self.0.lock().unwrap().insert(name, bytes);
            true
        }
        fn append(&self, name: String, bytes: Vec<u8>) -> bool {
            self.0
                .lock()
                .unwrap()
                .entry(name)
                .or_default()
                .extend_from_slice(&bytes);
            true
        }
        fn size(&self, name: String) -> u64 {
            self.0
                .lock()
                .unwrap()
                .get(&name)
                .map_or(0, |f| f.len() as u64)
        }
        fn read_at(&self, name: String, at: u64, len: u32) -> Option<Vec<u8>> {
            let all = self.0.lock().unwrap();
            let f = all.get(&name)?;
            let (at, len) = (at as usize, len as usize);
            (at + len <= f.len()).then(|| f[at..at + len].to_vec())
        }
    }

    /// A stand-in for the kernel's sealing that keeps what the real one
    /// promises here: the label is bound, and the plaintext is not in the
    /// bytes.
    fn seal(label: &str, bytes: &[u8]) -> Vec<u8> {
        let mut out = format!("{}:", label.len()).into_bytes();
        out.extend_from_slice(label.as_bytes());
        out.extend(bytes.iter().map(|b| b ^ 0x5a));
        out
    }

    fn unseal(label: &str, bytes: &[u8]) -> Option<Vec<u8>> {
        let head = format!("{}:{label}", label.len()).into_bytes();
        let rest = bytes.strip_prefix(head.as_slice())?;
        Some(rest.iter().map(|b| b ^ 0x5a).collect())
    }

    fn store<'a>(files: &'a Files, by: &str) -> Threads<'a> {
        Threads {
            files,
            seal: &seal,
            unseal: &unseal,
            by: by.into(),
        }
    }

    fn said(text: &str, delivery: Delivery) -> ThreadRecord {
        ThreadRecord::Said {
            mine: true,
            who: "me".into(),
            text: text.into(),
            delivery,
            reason: None,
            at: 0,
        }
    }

    fn settled(id: i64, delivery: Delivery, reason: Option<&str>) -> ThreadSettled {
        ThreadSettled {
            id,
            delivery,
            reason: reason.map(str::to_owned),
        }
    }

    // functional: APP-015
    #[test]
    fn a_thread_is_appended_sealed_and_read_backwards_a_page_at_a_time() {
        let files = Files::default();
        let s = store(&files, "me");
        let a = s.append("peer", &said("one", Delivery::Sending)).unwrap();
        let b = s
            .append("peer", &said("two \"quoted\"\nline", Delivery::Sending))
            .unwrap();
        let c = s.append("peer", &said("three", Delivery::Sending)).unwrap();
        assert!(a < b && b < c, "ids rise");
        // delivery changes are records of their own, written after
        s.append(
            "peer",
            &ThreadRecord::Settled {
                settled: settled(c, Delivery::Unsent, Some("refused")),
            },
        )
        .unwrap();
        s.append(
            "peer",
            &ThreadRecord::Settled {
                settled: settled(a, Delivery::Sent, None),
            },
        )
        .unwrap();
        // nothing said is in the file as it was said
        let raw = files.read("dm/peer".into()).unwrap();
        let hay = String::from_utf8_lossy(&raw).into_owned();
        assert!(!hay.contains("one") && !hay.contains("three"));
        // the newest two, with the change to the third folded in and the
        // change to the first carried for the page before
        let page = s.page("peer", None, 2, vec![]);
        let texts: Vec<&str> = page.messages.iter().map(|m| m.text.as_str()).collect();
        assert_eq!(texts, ["two \"quoted\"\nline", "three"]);
        assert_eq!(page.messages[1].delivery, Delivery::Unsent);
        assert_eq!(page.messages[1].reason.as_deref(), Some("refused"));
        assert_eq!(page.messages[1].id, c);
        assert_eq!(page.pending, [settled(a, Delivery::Sent, None)]);
        assert!(!page.broken);
        assert_eq!(page.before, Some(b));
        // the page before folds what was carried, and reaches the start
        let earlier = s.page("peer", page.before, 2, page.pending);
        assert_eq!(earlier.messages.len(), 1);
        assert_eq!(earlier.messages[0].text, "one");
        assert_eq!(earlier.messages[0].delivery, Delivery::Sent);
        assert_eq!(earlier.before, None);
        assert!(earlier.pending.is_empty());
    }

    // functional: APP-015
    #[test]
    fn a_change_that_gives_no_reason_leaves_the_messages_own() {
        let files = Files::default();
        let s = store(&files, "me");
        let a = s
            .append(
                "peer",
                &ThreadRecord::Said {
                    mine: true,
                    who: "me".into(),
                    text: "one".into(),
                    delivery: Delivery::Unsent,
                    reason: Some("no route".into()),
                    at: 0,
                },
            )
            .unwrap();
        s.append(
            "peer",
            &ThreadRecord::Settled {
                settled: settled(a, Delivery::Sent, None),
            },
        )
        .unwrap();
        let page = s.page("peer", None, PAGE, vec![]);
        assert_eq!(page.messages[0].delivery, Delivery::Sent);
        assert_eq!(page.messages[0].reason.as_deref(), Some("no route"));
    }

    // functional: APP-015
    #[test]
    fn a_record_that_does_not_open_stops_the_walk_and_a_missing_file_is_empty() {
        let files = Files::default();
        let s = store(&files, "me");
        s.append("peer", &said("one", Delivery::Sent)).unwrap();
        let two = s.append("peer", &said("two", Delivery::Sent)).unwrap();
        // a byte of the last record changed, where its label is
        {
            let mut all = files.0.lock().unwrap();
            let f = all.get_mut("dm/peer").unwrap();
            f[two as usize + 4] ^= 1;
        }
        let page = s.page("peer", None, PAGE, vec![]);
        assert!(page.broken);
        assert_eq!(page.before, None);
        // a thread with no file is empty, and not broken
        let none = s.page("nobody", None, PAGE, vec![]);
        assert!(none.messages.is_empty() && !none.broken && none.before.is_none());
        // a file moved under another thread's name does not open there: the
        // label names the thread
        let moved = files.read("dm/peer".into()).unwrap();
        files.write("dm/other".into(), moved);
        assert!(s.page("other", None, PAGE, vec![]).broken);
        // and a place past the end of the file is a page that does not read
        assert!(s.page("peer", Some(1 << 20), PAGE, vec![]).broken);
    }

    // functional: APP-015
    #[test]
    fn the_index_and_the_choices_are_sealed_whole_and_another_identitys_do_not_open() {
        let files = Files::default();
        let s = store(&files, "me");
        assert!(s.index().is_empty());
        let entries = vec![
            ThreadEntry {
                peer: "aa".into(),
                name: "Dana \"D\"".into(),
                direct: true,
            },
            ThreadEntry {
                peer: "bb".into(),
                name: "bb".into(),
                direct: false,
            },
        ];
        assert!(s.write_index(&entries));
        assert_eq!(s.index(), entries);
        let raw = String::from_utf8_lossy(&files.read("dm/index".into()).unwrap()).into_owned();
        assert!(!raw.contains("Dana"));
        // another identity's store over the same files reads none of it
        assert!(store(&files, "them").index().is_empty());
        // what does not open as an index is no index
        files.write("dm/index".into(), b"junk".to_vec());
        assert!(s.index().is_empty());
        // the choices, and the unread count
        assert!(s.people().is_empty());
        let mut people = HashMap::new();
        people.insert(
            "aa".to_string(),
            ThreadPerson {
                colour: Some("#aabbcc".into()),
                muted: true,
                silent: false,
                blocked: false,
                unread: 3,
            },
        );
        people.insert("bb".to_string(), ThreadPerson::default());
        assert!(s.write_people(&people));
        assert_eq!(s.people(), people);
        assert!(store(&files, "them").people().is_empty());
    }

    #[test]
    fn a_record_is_the_line_the_phone_wrote_and_reads_what_either_shell_wrote() {
        // the phone's own lines, as they are on a device today
        let line = encode(&said("hi", Delivery::Sending));
        assert_eq!(
            line,
            r#"{"mine":true,"who":"me","text":"hi","delivery":"SENDING","reason":null}"#
        );
        assert_eq!(
            encode(&ThreadRecord::Settled {
                settled: settled(40, Delivery::Unsent, Some("refused"))
            }),
            r#"{"settle":40,"delivery":"UNSENT","reason":"refused"}"#
        );
        assert_eq!(decode(&line), Some(said("hi", Delivery::Sending)));
        // the desktop's, whose keys came out in another order
        assert_eq!(
            decode(r#"{"delivery":"SENT","mine":false,"reason":null,"text":"yo","who":"Sam"}"#),
            Some(ThreadRecord::Said {
                mine: false,
                who: "Sam".into(),
                text: "yo".into(),
                delivery: Delivery::Sent,
                reason: None,
                at: 0,
            })
        );
        // timestamps round-trip when present
        let timed = ThreadRecord::Said {
            mine: true,
            who: "me".into(),
            text: "now".into(),
            delivery: Delivery::Sent,
            reason: None,
            at: 1_796_300_000,
        };
        assert_eq!(decode(&encode(&timed)), Some(timed));
        // a delivery nobody names is no record, and neither is what is not JSON
        assert_eq!(decode(r#"{"mine":true,"delivery":"LOST"}"#), None);
        assert_eq!(decode("not this"), None);
    }

    #[test]
    fn snapshot_export_and_import_reseals_under_a_new_key_and_remaps_settled_offsets() {
        let src_files = Files::default();
        let src = store(&src_files, "me");
        assert!(src.write_index(&[ThreadEntry {
            peer: "peer1".into(),
            name: "Peer One".into(),
            direct: true,
        }]));
        let mut ppl = HashMap::new();
        ppl.insert(
            "peer1".into(),
            ThreadPerson {
                colour: Some("#112233".into()),
                muted: false,
                silent: false,
                blocked: false,
                unread: 2,
            },
        );
        assert!(src.write_people(&ppl));
        let id1 = src
            .append("peer1", &said("first", Delivery::Sending))
            .unwrap();
        let _id2 = src
            .append(
                "peer1",
                &ThreadRecord::Settled {
                    settled: settled(id1, Delivery::Sent, None),
                },
            )
            .unwrap();
        let snap = src.export_snapshot();
        assert_eq!(snap.len(), 3, "index, people, and dm/peer1 exported");

        // Import into a fresh storage sealed under a completely different key.
        let dst_files = Files::default();
        let seal2 = |label: &str, bytes: &[u8]| -> Vec<u8> {
            let mut out = format!("k2:{}:{label}", label.len()).into_bytes();
            out.extend(bytes.iter().map(|b| b ^ 0xa5));
            out
        };
        let unseal2 = |label: &str, bytes: &[u8]| -> Option<Vec<u8>> {
            let head = format!("k2:{}:{label}", label.len()).into_bytes();
            let rest = bytes.strip_prefix(head.as_slice())?;
            Some(rest.iter().map(|b| b ^ 0xa5).collect())
        };
        let dst = Threads {
            files: &dst_files,
            seal: &seal2,
            unseal: &unseal2,
            by: "me".into(),
        };
        assert_eq!(dst.import_snapshot(&snap), 2);
        assert_eq!(dst.index().len(), 1);
        assert_eq!(dst.people().get("peer1").map(|p| p.unread), Some(2));
        let page = dst.page("peer1", None, 10, Vec::new());
        assert_eq!(page.messages.len(), 1);
        assert_eq!(page.messages[0].text, "first");
        assert_eq!(page.messages[0].delivery, Delivery::Sent);
    }
}
