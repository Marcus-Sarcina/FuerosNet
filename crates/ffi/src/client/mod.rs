//! What a shell asks of the client.
//!
//! `rhtn-adaptors` already binds a client to a node and a socket and runs
//! it on a thread of its own. This is that handle with the Rust taken off:
//! no generics, no borrows across the boundary, and every answer a value.
//!
//! **The shell keeps no protocol state.** A shell that kept its own copy
//! of a ceremony's progress would disagree with the client about what was
//! signed, and the client is the one whose bytes are on the wire. What
//! crosses outward is what to draw; what crosses inward is what the person
//! or the hardware did.

use crate::device::Platform;
use crate::net::{Agreed, Attached, Event, Net, Status, Wake, pins_for};
use crate::types::{Answer, Id, Refused, id_of, keyhash};
use rhtn_adaptors::actor::Handle;
use rhtn_archive::Keyhash;
use rhtn_client::ceremony::Client;
use rhtn_client::device::DirectPath;
use rhtn_transport::tls::Party;
use std::net::SocketAddr;
use std::sync::Arc;

impl Drop for Participant {
    /// The seeds go with the participant [2026-09-30]. They are held for
    /// the backup alone (design §13.7.1) and only on the ceremony device;
    /// on the way out they are wiped, for the reason every holder of key
    /// material in the client wipes: freed memory keeps no keys (design
    /// §3).
    fn drop(&mut self) {
        use zeroize::Zeroize;
        if let Some(seeds) = &mut self.seeds {
            for s in seeds {
                s.zeroize();
            }
        }
        // the application's sealing key goes the same way
        self.app_key = None;
    }
}

/// **The ceremony device's end of the session a device with no camera
/// opens** (`wire-format.md` §14.3.3): read from the offer that device
/// shows, and holding the run its credential will carry.  The shell moves
/// what it seals and opens on the bearer the offer names, and reads none of
/// it.
#[derive(uniffi::Object)]
pub struct DeviceLink {
    session: rhtn_client::local::DeviceSession,
    reach: String,
    run: std::sync::Mutex<Vec<Vec<u8>>>,
    /// **Every key this link has delegated to**, so a key offered for a
    /// second identity is never one already given to a first.
    introduced: std::sync::Mutex<Vec<[u8; 32]>>,
}

#[uniffi::export]
impl DeviceLink {
    /// Read the offer a device with no camera shows.
    #[uniffi::constructor]
    pub fn read(offer: Vec<u8>) -> Result<Arc<DeviceLink>, Refused> {
        let o = rhtn_client::local::DeviceOffer::decode(&offer).map_err(Refused::new)?;
        Ok(Arc::new(DeviceLink {
            session: o.session(),
            reach: o.reach,
            run: std::sync::Mutex::new(Vec::new()),
            introduced: std::sync::Mutex::new(Vec::new()),
        }))
    }

    /// Where the device is reached, in the form of the bearer it chose.
    #[must_use]
    pub fn reach(&self) -> String {
        self.reach.clone()
    }

    /// One carriage for the device, sealed: a dataset contribution or the
    /// hand-over (`wire-format.md` §14.3.3).
    #[must_use]
    pub fn seal(&self, plain: Vec<u8>) -> Vec<u8> {
        self.session.seal(&plain)
    }

    /// One carriage from the device, opened; refused where it does not
    /// open under this offer.
    pub fn open(&self, sealed: Vec<u8>) -> Result<Vec<u8>, Refused> {
        self.session
            .open(&sealed)
            .map(|p| p.to_vec())
            .ok_or_else(|| Refused::new("the carriage does not open under this offer"))
    }
}

/// A participant client, running on a thread of its own.
///
/// Every method is blocking and short: the work happens on the client's
/// thread and the answer comes back. A shell calls these from wherever it
/// likes.
#[derive(uniffi::Object)]
pub struct Participant {
    handle: Handle,
    net: Net,
    /// **The ssh sessions kept to the machines this identity's instances
    /// run on** (`rhtn_reach::Sessions`): the one an exchange just used,
    /// for the exchange that follows it, closed thirty seconds after the
    /// last and when the network changes. They hold no key.
    machines: rhtn_reach::Sessions,
    /// Where the client's state goes between runs, under [`STATE`].
    storage: Arc<dyn crate::device::Storage>,
    /// **The application's sealing key** (`light-client-requirements.md` §9,
    /// APP-015): derived from the storage key so no blob of the
    /// application's opens as one of the kernel's or the reverse; absent
    /// where the platform declared itself unsealed, and then
    /// [`Participant::seal`] and [`Participant::unseal`] pass bytes through.
    /// It never crosses the seam.
    app_key: AppKey,
    /// Which kernel's diagnostics sink this participant's calls report to
    /// (`crate::diag::install`): entered on the calling thread at every
    /// call, so a shell thread driving several kernels is read apart.
    sink: usize,
    /// **One thread record appended at a time**: a record's id is its
    /// file's length as it goes in, and two shell threads appending to one
    /// thread would each read the same length.
    appending: std::sync::Mutex<()>,
    /// **One save at a time.** The state is saved after every call that
    /// can change it and after every event that arrived, and those run
    /// on two of the shell's threads at once — a conversation step on one,
    /// the event loop on the other. Two writes of the same name in flight
    /// together is what a platform's storage cannot be asked to take: on
    /// the bench one of the pair landed and the other was refused, and
    /// the refusal stopped a ceremony that had done nothing wrong
    /// [2026-10-06]. The lock also orders the states, so what lands last
    /// is what was taken last.
    saving: Arc<std::sync::Mutex<()>>,
    /// What each relation was last written as, by hash, so a save writes
    /// only the relations that changed [restructure step 5, 2026-11-14].
    written: Arc<std::sync::Mutex<std::collections::HashMap<&'static str, [u8; 32]>>>,
    /// Nouns the kernel marked changed while an arrival was being handed
    /// up; raised as one `Event::Changed` at the next quiet call.
    pending_changed: std::sync::Mutex<Vec<Vec<rhtn_model::Noun>>>,
    /// The seeds this device holds, for the backup: on the ceremony
    /// device alone.
    seeds: Option<[[u8; 32]; 2]>,
}

/// The name the client's durable state is written under.
pub const STATE: &str = "client";
/// The name the cached sibling list is written under
/// (`light-client-requirements.md` §4: persisted across restarts).
pub const SIBLINGS: &str = "siblings";

/// A submission nonce drawn from the platform's randomness, in full or
/// not at all: short measure is refused rather than padded, as the seed
/// path refuses it (`device.rs`), because a nonce completed with zeroes is
/// not random.
///
/// **It refuses by panicking, and the closure's type is why**: the nonce
/// source is a `Fn() -> [u8; 16]` the transport calls, with nowhere to
/// return a refusal to. The choice is a loud stop or a silent weak nonce,
/// and a platform whose randomness returns short measure is broken in a
/// way no submission should proceed under.
fn nonce_drawn(random: &dyn crate::device::Random) -> [u8; 16] {
    let drawn = random.fill(16);
    <[u8; 16]>::try_from(drawn.as_slice()).unwrap_or_else(|_| {
        panic!(
            "the platform's randomness returned {} bytes of 16",
            drawn.len()
        )
    })
}

/// **The platform's randomness, drawn in full once before anything is
/// built on it**: short measure is refused here, as a value, rather than
/// at the first seal — which draws on the client's own thread, where a
/// refusal has nowhere to go but the end of the thread. Nothing at start
/// draws otherwise: an identity's encryption keys are derived from its
/// root, not drawn.
fn random_in_full(platform: &Platform) -> Result<(), Refused> {
    use zeroize::Zeroize;
    let mut probe = platform.random.fill(32);
    let full = probe.len() == 32;
    probe.zeroize();
    if full {
        Ok(())
    } else {
        Err(Refused::new("the platform's random source came up short"))
    }
}

/// The storage seam with the kernel's sealing on it
/// (`light-client-requirements.md` §9): what goes down is sealed under the
/// key the platform's custody returned, what comes up is opened, and a blob
/// written before the kernel sealed carries no header and passes through to
/// the readers that always read it.
struct SealedStore {
    under: Arc<dyn crate::device::Storage>,
    key: [u8; 32],
}

/// The application's sealing key as the participant holds it: derived at
/// start, wiped with it, absent where the platform is unsealed by
/// declaration.
type AppKey = Option<zeroize::Zeroizing<[u8; 32]>>;

impl SealedStore {
    /// The storage a start runs on, per the platform's declared custody:
    /// the plain seam where the platform is unsealed by configuration, and
    /// the sealing seam otherwise — under the kept key, or under one minted
    /// here and kept there. **A source that cannot keep the key refuses the
    /// start**; falling quietly to plaintext is the one thing this must
    /// never do.
    fn over(platform: &Platform) -> Result<(Arc<dyn crate::device::Storage>, AppKey), Refused> {
        // the platform's storage with the diagnostic events on it: name,
        // size and outcome of each read and write, never the bytes
        let under: Arc<dyn crate::device::Storage> =
            Arc::new(crate::diag::TracedStorage(platform.storage.clone()));
        if platform.custody.unsealed() {
            tracing::info!(target: "platform", state = "unsealed", "platform.custody");
            return Ok((under, None));
        }
        let key: [u8; 32] = match platform.custody.key() {
            Some(k) => {
                // present or not, and never the key
                tracing::info!(target: "platform", state = "present", "platform.custody");
                k.try_into().map_err(|k: Vec<u8>| {
                    Refused::new(format!("a storage key is 32 bytes, not {}", k.len()))
                })?
            }
            None => {
                let mut drawn = platform.random.fill(32);
                let minted = <[u8; 32]>::try_from(drawn.as_slice());
                // the drawn copy is wiped whichever way this goes: it is
                // the storage key, and freed memory keeps no keys (§3)
                {
                    use zeroize::Zeroize;
                    let kept = minted.is_ok() && platform.custody.keep(drawn.clone());
                    drawn.zeroize();
                    tracing::info!(target: "platform", state = "created", kept, "platform.custody");
                    let Ok(k) = minted else {
                        return Err(Refused::new("the platform's random source came up short"));
                    };
                    if !kept {
                        return Err(Refused::new(
                            "the platform did not keep the storage key; \
                             unsealed is declared, never fallen back to",
                        ));
                    }
                    k
                }
            }
        };
        // the application's key, derived rather than shared: the storage
        // key seals the kernel's blobs, this one the application's
        let app_key = zeroize::Zeroizing::new(rhtn_client::sealed::application_key(&key));
        Ok((Arc::new(SealedStore { under, key }), Some(app_key)))
    }
}

impl crate::device::Storage for SealedStore {
    fn read(&self, name: String) -> Option<Vec<u8>> {
        let bytes = self.under.read(name.clone())?;
        if rhtn_client::sealed::is_sealed(&bytes) {
            // an authentication failure hands back the bytes as written, so
            // the caller refuses the start over state that does not open
            // rather than beginning fresh as though nothing were held
            rhtn_client::sealed::open(&self.key, &name, &bytes).or(Some(bytes))
        } else {
            // written before the kernel sealed; read as it always was
            Some(bytes)
        }
    }
    fn write(&self, name: String, bytes: Vec<u8>) -> bool {
        let sealed = rhtn_client::sealed::seal(&self.key, &name, &bytes);
        self.under.write(name, sealed)
    }
    // **What is appended is sealed before it arrives**, a record at a time
    // under the application's key and a label naming where it lies
    // (`crate::threads`), so it goes down and comes up as it is: sealing a
    // file whole here would mean opening it whole to read one record.
    fn append(&self, name: String, bytes: Vec<u8>) -> bool {
        self.under.append(name, bytes)
    }
    fn size(&self, name: String) -> u64 {
        self.under.size(name)
    }
    fn read_at(&self, name: String, at: u64, len: u32) -> Option<Vec<u8>> {
        self.under.read_at(name, at, len)
    }
}

/// The key is wiped when the seam goes (`light-client-requirements.md` §3).
impl Drop for SealedStore {
    fn drop(&mut self) {
        use zeroize::Zeroize;
        self.key.zeroize();
    }
}

/// **The maintenance contract.**  While the process runs and a session is
/// held, the kernel signs what a witness's window has matured, sends what
/// its outbox holds, and asks again for what went unanswered and for a node
/// key a message still waits on, every this often on its own clock; a shell
/// calls [`Participant::maintain`] besides when the platform grants it
/// background time, since a suspended process runs no clock.  Ten seconds is
/// a chosen value: the work is nothing unless something is due.
pub const MAINTAIN_EVERY: std::time::Duration = std::time::Duration::from_secs(10);

mod helpers;
mod ops;
mod records;

pub use helpers::*;
#[allow(unused_imports)]
use helpers::*;
pub use records::*;
#[allow(unused_imports)]
use records::*;

impl Participant {
    /// **The whole state as the one blob** every client wrote before the
    /// relations were split: what a backup carries and what the
    /// migration reads. Not for the shell, which saves relations.
    pub fn durable_blob(&self) -> Vec<u8> {
        self.handle.with_blocking(|c| c.durable())
    }

    /// Restore what the last run wrote, if anything.  **A blob that does
    /// not open refuses the start**: a client begun fresh over state it
    /// could not read would publish new material and lose every message
    /// queued for the old, silently.
    fn open(&self) -> Result<(), Refused> {
        if let Some(bytes) = self.storage.read(SIBLINGS.into()) {
            self.net.restore_siblings(&bytes);
        }
        // **the relations where they are, else the one blob every client
        // wrote before them, read once and written out as relations**
        // [restructure step 5, 2026-11-14]; the blob is kept until the next
        // start reads the relations back cleanly, then reduced to a mark
        let parts: Vec<(String, Vec<u8>)> = rhtn_client::ceremony::RELATIONS
            .iter()
            .filter_map(|n| self.storage.read((*n).into()).map(|b| (n.to_string(), b)))
            .collect();
        let blob = self.storage.read(STATE.into()).filter(|b| b.len() > 1);
        let from_parts = parts.len() == rhtn_client::ceremony::RELATIONS.len();
        let had_blob = blob.is_some();
        // **some of the relations and not all of them is state that does
        // not open** [review, 2026-11-25], and refuses the start as a blob
        // that does not open does: taken for no state at all, it began a
        // fresh client over what was left and the next save wrote the
        // rest away
        if !from_parts && !had_blob && !parts.is_empty() {
            let missing: Vec<&str> = rhtn_client::ceremony::RELATIONS
                .iter()
                .copied()
                .filter(|n| !parts.iter().any(|(held, _)| held == n))
                .collect();
            return Err(Refused::new(format!(
                "the stored state does not open: it holds {} of its {} parts, and `{}` is missing",
                parts.len(),
                rhtn_client::ceremony::RELATIONS.len(),
                missing.join("`, `")
            )));
        }
        if !from_parts && !had_blob {
            return Ok(());
        }
        let restored = self
            .handle
            .with_blocking(move |c| -> Result<(usize, usize), String> {
                let r = if from_parts {
                    c.restore_parts(&parts)?
                } else {
                    c.restore_durable(blob.as_deref().expect("one of the two"))?
                };
                Ok((r.records, c.payload.cursors.len()))
            })
            .map_err(|e| Refused::new(format!("the stored state does not open: {e}")))?;
        tracing::info!(target: "pay", records = restored.0, cursors = restored.1, from_parts, "pay.restored");
        if !from_parts {
            // the migration: the relations written now, the blob kept
            self.save()?;
            tracing::info!(target: "pay", "pay.migrated");
        } else if had_blob {
            // the relations read back cleanly: the blob is spent
            self.storage.write(STATE.into(), vec![0]);
        }

        // **the boards, where any were kept**: apart from the relations
        // above, and bytes that do not read leave them empty, the nodes
        // being asked again at the next attach
        if let Some(bytes) = self.storage.read(rhtn_client::board::RELATION_BOARD.into()) {
            let pools = self.handle.with_blocking(move |c| c.restore_board(&bytes));
            tracing::info!(target: "pay", pools = ?pools, "pay.board.restored");
        }

        // the kernel re-learned its contacts from the state; the transport
        // binds a dial by them (`wire-format.md` §9.1), so it learns them too
        self.pin_known();
        Ok(())
    }

    /// **Every identity the kernel verifies by is pinned for the
    /// transport** (`wire-format.md` §9.1): the direct path binds the key
    /// a peer presents by the pin, in both directions, and the pin set is
    /// the transport's own — filled at open from what the shell handed
    /// over, from the sibling cache and at first optical contact, which
    /// left out every party a ceremony, an introduction or a cold call
    /// taught the kernel afterwards, and lost those at the next start.
    /// Refilled from the kernel's `known` at open, at an introduction
    /// taken and whenever the contacts change; pinning is idempotent
    /// [bench `9ea2c16-model-validation-1`, 2026-10-30: after a restart a
    /// peer's every dial was closed *unbound* and none was made].
    fn pin_known(&self) {
        let ids = self.handle.with_blocking(|c| c.known.clone());
        for id in &ids {
            self.net.pin_identity(id);
        }
    }
}

impl Participant {
    /// One step of the conversation (`wire-format.md` §7.10.1): taken on
    /// the client, carried by the courier, and the state written, since
    /// what it sent and took is the client's to remember across a
    /// restart.
    fn converse<F>(&self, step: F) -> Result<(), Refused>
    where
        F: FnOnce(
                &mut rhtn_client::ceremony::Client,
            )
                -> Result<Vec<rhtn_client::ceremony::Msg>, rhtn_client::ceremony::Abort>
            + Send
            + 'static,
    {
        let msgs = self
            .handle
            .with_blocking(step)
            .map_err(|a| Refused::new(format!("{a:?}")))?;
        // **a leg a witness's node refused — or that this detached device has
        // no path to carry — is a witness that will not appear, not a stopped
        // ceremony** (design §7.1) [bench, 2026-10-24, 2026-11-30]: said, and
        // the step stands
        let unreached = self.net.carry_ceremony(msgs);
        if !unreached.is_empty() {
            tracing::warn!(target: "cer", unreached = unreached.len(), "cer.leg.refused");
        }
        self.save()
    }
}

impl Participant {
    /// The failed invitation, said to the operator as a message; the
    /// record dropped once it went, kept for the next call where it could
    /// not.
    fn report_failed(
        &self,
        node: Keyhash,
        r: rhtn_model::Relocation,
    ) -> Result<Option<rhtn_model::Relocation>, Refused> {
        let text = format!(
            "An invitation to serve from your node at {} reached me, and what answered there did not prove itself your node ({}). I have not connected to it.",
            r.to,
            r.why.as_deref().unwrap_or("no reason given")
        );
        if self
            .net
            .send(
                node,
                rhtn_client::payload::KIND_APPLICATION,
                text.into_bytes(),
            )
            .is_err()
        {
            return Ok(Some(r));
        }
        self.handle
            .with_blocking(move |c| c.failure_reported(&node));
        self.save()?;
        Ok(None)
    }

    /// Start the kernel's own maintenance clock ([`MAINTAIN_EVERY`]).
    fn schedule(&self) {
        let (h, st, one, written) = (
            self.handle.clone(),
            self.storage.clone(),
            self.saving.clone(),
            self.written.clone(),
        );
        // the same write [`Participant::save`] makes, under the same lock:
        // run after a maintenance round that carried anything, and after
        // every inbound dispatch
        let after: Arc<dyn Fn() + Send + Sync> = Arc::new(move || {
            let _one = one.lock().unwrap_or_else(|e| e.into_inner());
            // the relations that changed, never the one blob: that write
            // outlived step 5 here for one day and wrote 4 MB after every
            // arrival on the bench [2026-11-14]
            let _ = save_relations(&h, &st, &written);
        });
        self.net.persist_with(after.clone());
        self.net
            .schedule_maintenance(self.handle.clone(), MAINTAIN_EVERY, after.clone());
        // and the peers, on their own clock (design §6.3)
        self.net
            .schedule_contact(self.handle.clone(), crate::net::PEER_CONTACT_EVERY, after);
    }
}

/// **The one write a save makes** (`light-client-requirements.md` §9.0):
/// every relation whose fingerprint changed since it was last written,
/// and no other. Both the shell's `save` and the after-arrivals hook make
/// it, so neither can write the state another way.
fn save_relations(
    handle: &Handle,
    storage: &Arc<dyn crate::device::Storage>,
    written: &std::sync::Mutex<std::collections::HashMap<&'static str, [u8; 32]>>,
) -> Result<usize, String> {
    let parts = handle.with_blocking(|c| {
        // the boards beside the relations a start needs: a state written
        // before there was a board still opens
        let mut parts = c.durable_parts();
        parts.push((rhtn_client::board::RELATION_BOARD, c.board_part()));
        parts
    });
    let mut written = written.lock().unwrap_or_else(|e| e.into_inner());
    let mut wrote = 0usize;
    for (name, bytes) in parts {
        let hash = rhtn_client::durable::fingerprint(&bytes);
        if written.get(name) == Some(&hash) {
            continue;
        }
        if !storage.write(name.into(), bytes) {
            return Err(format!(
                "the platform's storage did not take the {name} relation"
            ));
        }
        written.insert(name, hash);
        wrote += 1;
    }
    tracing::debug!(target: "pay", wrote, "pay.saved");
    Ok(wrote)
}

impl Participant {
    /// [`crate::diag::call`] on this participant's own sink.
    fn call<T>(
        &self,
        method: &'static str,
        f: impl FnOnce() -> Result<T, Refused>,
    ) -> Result<T, Refused> {
        crate::diag::enter(self.sink);
        crate::diag::call(method, f)
    }

    /// [`crate::diag::call_plain`] on this participant's own sink.
    fn call_plain<T>(&self, method: &'static str, f: impl FnOnce() -> T) -> T {
        crate::diag::enter(self.sink);
        crate::diag::call_plain(method, f)
    }

    /// **This identity's thread store, for one call**: its own storage, the
    /// application's sealing as [`Participant::seal`] does it, and its
    /// keyhash at the head of every label.
    fn threads<T>(&self, f: impl FnOnce(&crate::threads::Threads<'_>) -> T) -> T {
        let seal = |label: &str, bytes: &[u8]| match &self.app_key {
            Some(k) => rhtn_client::sealed::seal(k, label, bytes),
            None => bytes.to_vec(),
        };
        let unseal = |label: &str, bytes: &[u8]| match &self.app_key {
            Some(k) => rhtn_client::sealed::open(k, label, bytes),
            None if rhtn_client::sealed::is_sealed(bytes) => None,
            None => Some(bytes.to_vec()),
        };
        f(&crate::threads::Threads {
            files: self.storage.as_ref(),
            seal: &seal,
            unseal: &unseal,
            by: hex(&self.handle.me()),
        })
    }
}

#[uniffi::export]
impl Participant {
    /// Start a client on a thread of its own.
    ///
    /// The identity is the two seeds it is derived from, as every other
    /// reader of one takes them. The platform's objects are wrapped inside
    /// that thread, which is the only place the client's own device may be
    /// built.
    #[uniffi::constructor]
    pub fn start(
        seeds: Vec<u8>,
        known: Vec<Vec<u8>>,
        platform: Arc<Platform>,
    ) -> Result<Participant, Refused> {
        let sink = crate::diag::install(platform.diagnostics.clone());
        // said here, after the renderer exists: the platform built its
        // engine before anything could show it
        tracing::info!(target: "platform", present = platform.engine.is_some(), "platform.engine");
        crate::diag::call("start", || {
            if seeds.len() != 64 {
                return Err(Refused::new(format!(
                    "an identity is 64 bytes of seed, not {}",
                    seeds.len()
                )));
            }
            let (ed, pq): ([u8; 32], [u8; 32]) = (
                seeds[..32].try_into().unwrap(),
                seeds[32..].try_into().unwrap(),
            );
            // the crossing copy goes as soon as it is read [2026-09-30]: it is
            // the identity, and freed memory keeps no keys (design §3). What
            // the caller holds is the caller's; this side's copy is not left
            // in the heap for whatever allocates next
            {
                use zeroize::Zeroize;
                let mut seeds = seeds;
                seeds.zeroize();
            }
            let ids: Result<Vec<rhtn_crypto::Identity>, Refused> = known
                .iter()
                .map(|k| {
                    rhtn_crypto::Identity::from_key_material(k)
                        .ok_or_else(|| Refused::new("a known identity is not a KeyMaterial array"))
                })
                .collect();
            let ids = ids?;
            // this key twice, from the same seeds: the transport needs one and
            // the client never leaves the thread that holds the other
            let me = Arc::new(rhtn_crypto::SigningIdentity::from_seeds(&ed, &pq));
            // **a participant knows its own key without being told.** The
            // delegated-device path above already adds its own identity to
            // `known` where the caller left it out; this one did not, so a
            // client was only able to verify a record it had itself signed
            // if whoever started it handed its own `KeyMaterial` back.
            //
            // Every field run did, because the harness built `known` as
            // node, peer and self — which hid this completely. A phone
            // provisioned knowing nobody, which is what meeting a stranger
            // actually looks like, reached `REVIEW` and refused the
            // counterparty's signature with *missing key for signer*,
            // naming **itself** [measured, 2026-10-07].
            let mut ids = ids;
            if !ids.iter().any(|i| i.keyhash == me.public.keyhash) {
                ids.push(me.public.clone());
            }
            random_in_full(&platform)?;
            // the nonces this client's submissions carry come from the
            // platform's random source, which is the only one there is
            let random = platform.random.clone();
            let nonce: Arc<dyn Fn() -> [u8; 16] + Send + Sync> =
                Arc::new(move || nonce_drawn(random.as_ref()));
            let net = Net::new(Party::of(me), pins_for(&ids), nonce, sink)?;
            let known = ids.clone();
            // the storage this run persists through: the platform's, with the
            // kernel's sealing on it per the platform's declared custody
            let (storage, app_key) = SealedStore::over(&platform)?;
            let reachable = net.reachable();
            let handle = Handle::spawn(move || {
                crate::diag::enter(sink);
                let me = rhtn_crypto::SigningIdentity::from_seeds(&ed, &pq);
                // the client's route reads the same set the direct socket fills
                let direct: std::rc::Rc<dyn DirectPath> = std::rc::Rc::new(reachable);
                Client::new(me, known, platform.config(), platform.device(direct))
            })
            .map_err(Refused::new)?;
            // the payload path with no node, from the start (design §6.4)
            net.stand_detached(&handle)?;
            let p = Participant {
                handle,
                net,
                machines: rhtn_reach::Sessions::new(),
                storage,
                app_key,
                sink,
                saving: Arc::new(std::sync::Mutex::new(())),
                appending: std::sync::Mutex::new(()),
                written: Arc::new(std::sync::Mutex::new(std::collections::HashMap::new())),
                pending_changed: std::sync::Mutex::new(Vec::new()),
                seeds: Some([ed, pq]),
            };
            p.open()?;
            p.schedule();
            Ok(p)
        })
    }

    /// **Start as a key succeeding another one** (design §9.0, §9.1):
    /// the third door of the first run, where the other two are
    /// [`Participant::start`] and a start followed by
    /// [`Participant::restore_backup`].
    ///
    /// **The prior key is required and is not optional**, because
    /// `wire-format.md` §4.1 admits no variant of the `Recovery` block:
    /// every claim of a predecessor's history carries **both** halves, the
    /// old key's own signature and a prior counterparty's recognition. A
    /// device holding no prior seed cannot make one, and what it can do
    /// instead is start afresh — which is the unlinked path, and abandons
    /// the standing rather than giving up the unlinkability.
    ///
    /// **The archive is optional, and its absence is ordinary**
    /// (`light-client-requirements.md` §6): *a rotation restores standing
    /// and not history*. Where the person kept their own backup it is
    /// opened here under the prior identity and the old lines come back
    /// with it; where they did not, the rotation still carries their
    /// standing and the history is simply gone. **Neither is presented as
    /// the other**: what came back is `old_lines`, and a screen that found
    /// none says so.
    ///
    /// `seeds` is the new identity, minted on this device. `prior_seeds`
    /// is the one being succeeded, which the person kept apart from the
    /// backup as §2 has them do — the blob opens under it, and a backup
    /// naming another identity is refused however it opened.
    ///
    /// Both copies of a seed are wiped on this side as soon as they are
    /// read, as [`Participant::start`] wipes its own.
    #[uniffi::constructor]
    pub fn rotating(
        seeds: Vec<u8>,
        prior_seeds: Vec<u8>,
        backup: Option<Vec<u8>>,
        known: Vec<Vec<u8>>,
        platform: Arc<Platform>,
    ) -> Result<Participant, Refused> {
        if prior_seeds.len() != 64 {
            return Err(Refused::new(format!(
                "a prior identity is 64 bytes of seed, not {}",
                prior_seeds.len()
            )));
        }
        let (ed, pq): ([u8; 32], [u8; 32]) = (
            prior_seeds[..32].try_into().unwrap(),
            prior_seeds[32..].try_into().unwrap(),
        );
        {
            use zeroize::Zeroize;
            let mut prior_seeds = prior_seeds;
            prior_seeds.zeroize();
        }
        let prior = Box::new(rhtn_crypto::SigningIdentity::from_seeds(&ed, &pq));
        let prior_public = prior.public.clone();

        // the old archive, where the person brought one: opened under the
        // key that wrote it, which is the key being succeeded
        let mut archive = rhtn_archive::chain::Archive::new(prior_public.keyhash);
        if let Some(blob) = backup {
            let contents = rhtn_client::backup::import(&blob, prior.identity_root())
                .map_err(|e| Refused::of(crate::types::RefusedKind::InvalidInput, e.to_string()))?;
            match contents.owner {
                Some(o) if o == prior_public.keyhash => {}
                Some(_) => {
                    return Err(Refused::new(
                        "that backup belongs to another identity than the key being succeeded",
                    ));
                }
                None => return Err(Refused::new("that backup names no owner")),
            }
            let mut parsed: Vec<rhtn_archive::record::Record> = contents
                .records
                .iter()
                .map(|r| rhtn_archive::record::Record::parse(r))
                .collect::<Result<_, _>>()
                .map_err(|e| Refused::new(format!("record: {e}")))?;
            parsed.sort_by_key(|r| (r.effective, r.txid));
            for rec in parsed {
                archive
                    .append(rec)
                    .map_err(|e| Refused::new(format!("record: {e}")))?;
            }
        }

        // **the succeeded key is one this client knows**, so that what it
        // signed verifies here: the successor statement is checked by
        // everyone it reaches, and a client unable to check its own is of
        // no use to the person holding it
        let mut known = known;
        if !known.iter().any(|k| {
            rhtn_crypto::Identity::from_key_material(k)
                .is_some_and(|i| i.keyhash == prior_public.keyhash)
        }) {
            known.push(prior_public.key_material().to_vec());
        }

        let p = Participant::start(seeds, known, platform)?;
        p.handle.with_blocking(move |c| {
            c.rotation = Some(Box::new(rhtn_client::rotation::Rotation::begin(
                prior, archive,
            )));
        });
        p.save()?;
        Ok(p)
    }

    /// The connection as a screen shows it: detached, attached to the
    /// serving node or degraded on a sibling, reconnecting, or lost.
    /// Changes also arrive as [`Event::Connection`].
    #[must_use]
    pub fn status(&self) -> Status {
        self.call_plain("status", || self.net.status())
    }

    /// The parties this client is peered with (design §6.3), from the
    /// peering records it holds.
    pub fn peers(&self) -> Vec<Id> {
        self.call_plain("peers", || {
            self.handle
                .with_blocking(|c| c.peers().iter().map(id_of).collect())
        })
    }

    /// **Reach for every peer now** (design §6.3): each peer no direct
    /// path is held to is dialled at the candidates it last offered, and
    /// this side's own go back where that opens.  The kernel does this on
    /// its own clock besides; a shell calls it when the platform says the
    /// network came back, or a person asks.  How each peer stood.
    pub fn contact_peers(&self) -> Result<Vec<PeerContact>, Refused> {
        self.call("contact_peers", || {
            let round = self.net.contact_peers(&self.handle)?;
            // a round may have taken a deposit or reconciled: written
            self.save()?;
            Ok(round
                .into_iter()
                .map(|c| PeerContact {
                    who: id_of(&c.peer),
                    held: c.held,
                    how: c.how.to_string(),
                })
                .collect())
        })
    }

    /// **The device's network changed** (`light-client-requirements.md`
    /// §9: the hardware crosses inward, and connectivity is the
    /// platform's to know).  The direct socket is stood again where the
    /// device now routes out of another interface, and every peer is
    /// reached for, as [`Participant::contact_peers`] does.
    pub fn network_changed(&self) -> Result<Vec<PeerContact>, Refused> {
        self.call("network_changed", || {
            // a session to a machine was opened over the network that
            // went: the next exchange opens one over the network there is
            self.net.drive(self.machines.forget());
            let restood = self.net.refresh_detached(&self.handle)?;
            tracing::info!(target: "pay", restood, "pay.network_changed");
            self.contact_peers()
        })
    }

    /// Whether a direct path to `peer` is held now: status a screen may
    /// show, never a choice — the path order is fixed (design §12.6.3).
    #[must_use]
    pub fn direct_to(&self, peer: Id) -> bool {
        self.call_plain("direct_to", || {
            keyhash(&peer).is_some_and(|k| self.net.direct_to(&k))
        })
    }

    /// Sweep the serving node's catalog (`light-client-requirements.md`
    /// §8) and keep what it served; [`Participant::catalog`] shows it.
    pub fn browse(&self, node: Id) -> Result<(), Refused> {
        self.call("browse", || {
            let node = keyhash(&node).ok_or_else(|| Refused::new("a node is 32 bytes"))?;
            self.net.browse(&self.handle, node)?;
            self.icons_at(node);
            self.save()
        })
    }

    /// **The threads of a subnet's board** (`rhtn_model::BoardThread`;
    /// `light-client-requirements.md` §4.5), the one with the newest post
    /// first, from this client's own pool.
    #[must_use]
    pub fn board_threads(&self, subnet: Id) -> Vec<rhtn_model::BoardThread> {
        self.call_plain("board_threads", || {
            let Some(subnet) = keyhash(&subnet) else {
                return Vec::new();
            };
            self.handle
                .with_blocking(move |c| c.board_threads_held(&subnet))
        })
    }

    /// **One thread's posts**, oldest first (`rhtn_model::BoardPost`),
    /// each reach read from where this client stands.
    #[must_use]
    pub fn board_thread(&self, subnet: Id, thread: Id) -> Vec<rhtn_model::BoardPost> {
        self.call_plain("board_thread", || {
            let (Some(subnet), Some(thread)) = (keyhash(&subnet), keyhash(&thread)) else {
                return Vec::new();
            };
            self.handle
                .with_blocking(move |c| c.board_thread_held(&subnet, &thread))
        })
    }

    /// **How many posts of a subnet's board the person has not been
    /// shown**: this client's own count, which no node is told, and what
    /// rolls into the subnet's count beside what waits at its resources.
    #[must_use]
    pub fn board_unread(&self, subnet: Id) -> u32 {
        self.call_plain("board_unread", || {
            keyhash(&subnet).map_or(0, |s| {
                let n = self.handle.with_blocking(move |c| c.board_unread(&s));
                u32::try_from(n).unwrap_or(u32::MAX)
            })
        })
    }

    /// **The bound each subnet's board pool is held under**, in bytes:
    /// 50 MB unless the person set another (`light-client-requirements.md`
    /// §4.5).
    #[must_use]
    pub fn board_pool(&self) -> u64 {
        self.call_plain("board_pool", || {
            let n = self.handle.with_blocking(|c| c.board_pool());
            u64::try_from(n).unwrap_or(u64::MAX)
        })
    }

    /// **The person's bound on each subnet's board pool**, in bytes and
    /// no less than one post of the largest size. The application keeps
    /// the setting and hands it over at each start and each change; a
    /// pool held above it loses its oldest posts, by their own dates, at
    /// once. How many went.
    pub fn set_board_pool(&self, bytes: u64) -> Result<u32, Refused> {
        self.call("set_board_pool", || {
            let bytes = usize::try_from(bytes).unwrap_or(usize::MAX);
            let Some(went) = self.handle.with_blocking(move |c| c.set_board_pool(bytes)) else {
                return Err(Refused::new(format!(
                    "a board pool holds at least one post of the largest size, {} bytes",
                    rhtn_client::board::POOL_LEAST
                )));
            };
            if went > 0 {
                self.save()?;
            }
            Ok(u32::try_from(went).unwrap_or(u32::MAX))
        })
    }

    /// The person has been shown a thread.
    pub fn board_read(&self, subnet: Id, thread: Id) -> Result<(), Refused> {
        self.call("board_read", || {
            let (Some(subnet), Some(thread)) = (keyhash(&subnet), keyhash(&thread)) else {
                return Err(Refused::new("a subnet and a thread are 32 bytes each"));
            };
            self.handle
                .with_blocking(move |c| c.board_read(&subnet, &thread));
            self.save()
        })
    }

    /// **Begin a thread on a subnet's board**: a title, the words, and how
    /// far it travels, `up` levels and `down`, `+2/-2` being what a shell
    /// offers first. Signed here and handed to the node serving this
    /// client in that subnet.
    pub fn board_post(
        &self,
        subnet: Id,
        up: u32,
        down: u32,
        title: String,
        text: String,
    ) -> Result<(), Refused> {
        self.call("board_post", || {
            self.board_write(
                &subnet,
                Some((u64::from(up), u64::from(down))),
                None,
                Some(title),
                text,
            )
        })
    }

    /// **Continue a thread**: the words alone. A reply carries its
    /// thread's reach, read from where this client stands, and is offered
    /// none.
    pub fn board_reply(&self, subnet: Id, thread: Id, text: String) -> Result<(), Refused> {
        self.call("board_reply", || {
            let thread = keyhash(&thread).ok_or_else(|| Refused::new("a thread is 32 bytes"))?;
            self.board_write(&subnet, None, Some(thread), None, text)
        })
    }

    /// Every resource the catalog holds (`rhtn_model::Resource`;
    /// `wire-format.md` §6.4), attributed to the node that served its
    /// entry and marked where that node's portion was not whole.
    #[must_use]
    pub fn resources(&self) -> Vec<rhtn_model::Resource> {
        self.call_plain("resources", || {
            self.handle.with_blocking(|c| c.resources_held())
        })
    }

    /// Every meeting this client took part in, newest first
    /// (`rhtn_model::Meeting`): the record, the counterparty, the
    /// witnesses, and the adoption or peering that rested on it.
    #[must_use]
    pub fn meetings(&self) -> Vec<rhtn_model::Meeting> {
        self.call_plain("meetings", || {
            self.handle.with_blocking(|c| c.meetings_held())
        })
    }

    /// **Seal bytes for the application** (`light-client-requirements.md`
    /// §9, APP-015): the kernel's own construction under a key derived from
    /// the storage key, the `label` bound as associated data so a blob
    /// cannot be moved from one place to another; the application keeps
    /// the ciphertext wherever and however it likes. Where the platform
    /// declared itself unsealed the bytes pass through, which is the one
    /// declared exception §9 has. The key never crosses the seam.
    pub fn seal(&self, label: String, bytes: Vec<u8>) -> Vec<u8> {
        self.call_plain("seal", || match &self.app_key {
            Some(k) => rhtn_client::sealed::seal(k, &label, &bytes),
            None => bytes,
        })
    }

    /// **Open bytes [`Participant::seal`] sealed** under the same label, or
    /// refuse: another label, another key, a byte changed, or a sealed blob
    /// on a platform that declared itself unsealed.
    pub fn unseal(&self, label: String, bytes: Vec<u8>) -> Result<Vec<u8>, Refused> {
        self.call("unseal", || match &self.app_key {
            Some(k) => rhtn_client::sealed::open(k, &label, &bytes)
                .ok_or_else(|| Refused::new("the bytes do not open under this label")),
            None if rhtn_client::sealed::is_sealed(&bytes) => Err(Refused::new(
                "sealed bytes on a platform that declared itself unsealed",
            )),
            None => Ok(bytes),
        })
    }

    /// **The threads this identity's index names**
    /// (`crate::threads`; `light-client-requirements.md` §9, APP-015): none
    /// where there is no index or it does not open.
    pub fn thread_index(&self) -> Vec<crate::threads::ThreadEntry> {
        self.call_plain("thread_index", || self.threads(|t| t.index()))
    }

    /// Write the whole index, which a thread added or renamed is the
    /// occasion for and a message never is; false where it did not land.
    pub fn thread_write_index(&self, entries: Vec<crate::threads::ThreadEntry>) -> bool {
        self.call_plain("thread_write_index", || {
            self.threads(|t| t.write_index(&entries))
        })
    }

    /// What this identity chose about the people it talks to, and each
    /// thread's unread count, by their keyhash in hex.
    pub fn thread_people(&self) -> std::collections::HashMap<String, crate::threads::ThreadPerson> {
        self.call_plain("thread_people", || self.threads(|t| t.people()))
    }

    /// Write everybody's; false where it did not land.
    pub fn thread_write_people(
        &self,
        people: std::collections::HashMap<String, crate::threads::ThreadPerson>,
    ) -> bool {
        self.call_plain("thread_write_people", || {
            self.threads(|t| t.write_people(&people))
        })
    }

    /// **Append one record to the thread with `peer`**, sealed under a
    /// label naming where it lies: the record's id, or nothing where the
    /// storage did not take it. One append at a time, since the id is the
    /// file's length as the record goes in.
    pub fn thread_append(&self, peer: String, record: crate::threads::ThreadRecord) -> Option<i64> {
        self.call_plain("thread_append", || {
            let _one = self.appending.lock().unwrap_or_else(|e| e.into_inner());
            self.threads(|t| t.append(&peer, &record))
        })
    }

    /// **The newest `n` messages of the thread with `peer` before
    /// `before`**, the file's end where nothing, with the delivery changes
    /// met folded in and `pending` the ones an earlier page carried here.
    pub fn thread_page(
        &self,
        peer: String,
        before: Option<i64>,
        n: u32,
        pending: Vec<crate::threads::ThreadSettled>,
    ) -> crate::threads::ThreadPage {
        self.call_plain("thread_page", || {
            self.threads(|t| t.page(&peer, before, n, pending))
        })
    }

    /// Write the client's state to the platform's storage.  Called by the
    /// kernel after every step that changes what a restart would need,
    /// and by a shell at any point it is about to be suspended.
    pub fn save(&self) -> Result<(), Refused> {
        self.call("save", || {
            // a poisoned lock is a thread that panicked mid-save, and the
            // next save overwriting whatever it left is the repair
            let _one = self.saving.lock().unwrap_or_else(|e| e.into_inner());
            save_relations(&self.handle, &self.storage, &self.written).map_err(Refused::new)?;
            if !self.storage.write(SIBLINGS.into(), self.net.siblings()) {
                return Err(Refused::new(
                    "the platform's storage did not take the sibling list",
                ));
            }
            Ok(())
        })
    }

    /// Everything a device loss would take away, enveloped under the key
    /// the identity derives (design §13.7.1): the records, the store and
    /// the provider credential.  **Never the identity**, which is what
    /// opens it; a device holding no seed makes none.  The payload
    /// material and the sessions are this device's own and do not travel.
    pub fn export_backup(&self) -> Result<Vec<u8>, Refused> {
        self.call("export_backup", || {
            let threads = self.threads(|t| t.export_snapshot());
            self.handle
                .with_blocking(|c| c.export_with_threads(threads))
                .map_err(|e| Refused::new(e.to_string()))
        })
    }

    /// Open a backup under this identity, scan it, and install it into a
    /// client that holds nothing yet; then write the result to storage
    /// (including re-sealing any backed-up DM threads under this device's
    /// storage key). Refused where this client already has an archive, where
    /// the backup does not open under this identity, or where it names another.
    pub fn restore_backup(&self, blob: Vec<u8>) -> Result<Restored, Refused> {
        self.call("restore_backup", || {
            let (r, threads) = self
                .handle
                .with_blocking(move |c| {
                    let (contents, discarded) = c.import(&blob).map_err(|e| e.to_string())?;
                    let (records, threads) = c.install_returning_threads(contents)?;
                    Ok::<_, String>((
                        Restored {
                            records: records as u64,
                            discarded: (discarded.captures + discarded.own) as u64,
                        },
                        threads,
                    ))
                })
                .map_err(Refused::new)?;
            if !threads.is_empty() {
                self.threads(|t| t.import_snapshot(&threads));
            }
            // Pin every restored contact and carried grandpatron operator key
            // into `Net` before immediate attach/direct dial, matching
            // `Participant::open` [bench, 2026-11-30].
            self.pin_known();
            self.save()?;
            Ok(r)
        })
    }

    /// Start as a device that holds no seed (design §23.3): a desktop or a
    /// terminal instrument.  `key_material` is the identity's own
    /// `KeyMaterial` array, `transport_seed` the 32-byte seed of the
    /// transport keypair this device minted, and `delegations` the run the
    /// ceremony device signed over its public half ([`Participant::delegate`]).
    ///
    /// The identity key is nowhere on this device, so what that key signs
    /// is refused here: consent, a verifier's answer, a body, a departure.
    #[uniffi::constructor]
    pub fn start_delegated(
        key_material: Vec<u8>,
        transport_seed: Vec<u8>,
        delegations: Vec<Vec<u8>>,
        known: Vec<Vec<u8>>,
        platform: Arc<Platform>,
    ) -> Result<Participant, Refused> {
        let sink = crate::diag::install(platform.diagnostics.clone());
        crate::diag::call("start_delegated", || {
            let public = rhtn_crypto::Identity::from_key_material(&key_material)
                .ok_or_else(|| Refused::new("the identity is not a KeyMaterial array"))?;
            let seed: [u8; 32] = transport_seed
                .as_slice()
                .try_into()
                .map_err(|_| Refused::new("a transport key is 32 bytes of seed"))?;
            let ids: Result<Vec<rhtn_crypto::Identity>, Refused> = known
                .iter()
                .map(|k| {
                    rhtn_crypto::Identity::from_key_material(k)
                        .ok_or_else(|| Refused::new("a known identity is not a KeyMaterial array"))
                })
                .collect();
            let mut ids = ids?;
            if !ids.iter().any(|i| i.keyhash == public.keyhash) {
                ids.push(public.clone());
            }
            let clock = platform.clock.clone();
            let credential = rhtn_transport::tls::Credential::from_seed(&seed, public.keyhash)
                .with_clock(Arc::new(move || clock.now_ms() / 1000));
            if delegations.is_empty() {
                return Err(Refused::new(
                    "a delegated device starts with at least one delegation",
                ));
            }
            for d in &delegations {
                credential
                    .add(&ids, d)
                    .map_err(|e| Refused::new(format!("delegation refused: {e}")))?;
            }
            let credential = Arc::new(credential);
            let presented = credential.public();
            random_in_full(&platform)?;
            let random = platform.random.clone();
            let nonce: Arc<dyn Fn() -> [u8; 16] + Send + Sync> =
                Arc::new(move || nonce_drawn(random.as_ref()));
            let net = Net::new(Party::of(credential), pins_for(&ids), nonce, sink)?;
            let known = ids.clone();
            let (storage, app_key) = SealedStore::over(&platform)?;
            let reachable = net.reachable();
            let handle = Handle::spawn(move || {
                crate::diag::enter(sink);
                let direct: std::rc::Rc<dyn DirectPath> = std::rc::Rc::new(reachable);
                Client::delegated(
                    public,
                    presented,
                    known,
                    platform.config(),
                    platform.device(direct),
                )
            })
            .map_err(Refused::new)?;
            // the payload path with no node, from the start (design §6.4)
            net.stand_detached(&handle)?;
            let p = Participant {
                handle,
                net,
                machines: rhtn_reach::Sessions::new(),
                storage,
                app_key,
                sink,
                saving: Arc::new(std::sync::Mutex::new(())),
                appending: std::sync::Mutex::new(()),
                written: Arc::new(std::sync::Mutex::new(std::collections::HashMap::new())),
                pending_changed: std::sync::Mutex::new(Vec::new()),
                seeds: None,
            };
            p.open()?;
            p.schedule();
            Ok(p)
        })
    }

    /// Whether this device holds the seed.
    #[must_use]
    pub fn holds_seed(&self) -> bool {
        self.call_plain("holds_seed", || {
            self.handle.with_blocking(|c| c.holds_seed())
        })
    }

    /// **Whether a credential an instance shows is this identity's own**
    /// (`rhtn_client::ceremony::Client::own_delegation`) [author,
    /// 2026-11-28]: the transport key it delegates and its window, where
    /// this identity's signature is on it. A renewal signs the next run
    /// only over that key and from where that window ends.
    #[must_use]
    pub fn own_delegation(&self, credential: Vec<u8>) -> Option<OwnDelegation> {
        self.call_plain("own_delegation", || {
            self.handle.with_blocking(move |c| {
                c.own_delegation(&credential).map(|d| OwnDelegation {
                    transport_key: d.key.to_vec(),
                    not_before: d.not_before,
                    not_after: d.not_after,
                })
            })
        })
    }

    /// On the ceremony device: a run of `count` contiguous 48-hour
    /// delegations from `not_before` over the transport key another
    /// device of this identity minted (`wire-format.md` §8.2).
    pub fn delegate(
        &self,
        transport_key: Vec<u8>,
        not_before: u64,
        count: u32,
    ) -> Result<Vec<Vec<u8>>, Refused> {
        self.call("delegate", || {
            let key: [u8; 32] = transport_key
                .as_slice()
                .try_into()
                .map_err(|_| Refused::new("a transport key is 32 bytes"))?;
            if count == 0 {
                return Err(Refused::new("a run is at least one delegation"));
            }
            self.handle
                .with_blocking(move |c| c.delegate_run(&key, not_before, count as usize))
                .map_err(|e| Refused::new(format!("{e:?}")))
        })
    }

    /// **On the ceremony device, the first message to a device with no
    /// camera** (`wire-format.md` §14.3.3): a run of `count` delegations
    /// from `not_before` over the key `link`'s offer named, held on the
    /// link for the credential, and the identity with the run's first,
    /// sealed for the link.
    pub fn device_start(
        &self,
        link: Arc<DeviceLink>,
        not_before: u64,
        count: u32,
        colour: Option<String>,
    ) -> Result<Vec<u8>, Refused> {
        self.call("device_start", || {
            let run = self.delegate(link.session.device().to_vec(), not_before, count)?;
            let start = rhtn_client::local::DeviceStart {
                material: self.material(),
                delegation: run[0].clone(),
                colour,
            };
            *link.run.lock().unwrap() = run;
            Ok(link.session.seal(&start.encode()))
        })
    }

    /// **On the ceremony device, this identity as the next on a session
    /// already used** (`wire-format.md` §14.3.3) [author, 2026-11-23]: the
    /// identity and its colour, sealed for the link; the device answers
    /// with an introduction of a key minted for this identity alone, which
    /// [`Self::device_credential`] then delegates to.
    pub fn device_next(
        &self,
        link: Arc<DeviceLink>,
        colour: Option<String>,
    ) -> Result<Vec<u8>, Refused> {
        self.call("device_next", || {
            link.run.lock().unwrap().clear();
            let next = rhtn_client::local::DeviceNext {
                material: self.material(),
                colour,
            };
            Ok(link.session.seal(&next.encode()))
        })
    }

    /// **On the ceremony device, the answer to the device's introduction**
    /// (`wire-format.md` §14.3.3): opened under the link, refused where it
    /// names a key other than the offer's, its bundle signed, and the
    /// credential sealed for the link.  The run is the one
    /// [`Self::device_start`] held, so the device holds one run.
    ///
    /// **After [`Self::device_next`] the run is signed here**, from
    /// `not_before` for `count` windows, over the key the introduction
    /// offers — refused where that key is the offer's or one this link
    /// already delegated to, since two identities presenting one key are
    /// linked by it (`light-client-requirements.md` §2).
    pub fn device_credential(
        &self,
        link: Arc<DeviceLink>,
        sealed: Vec<u8>,
        not_before: u64,
        count: u32,
    ) -> Result<Vec<u8>, Refused> {
        self.call("device_credential", || {
            let plain = link
                .session
                .open(&sealed)
                .ok_or_else(|| Refused::new("the introduction does not open under this offer"))?;
            let intro =
                rhtn_client::local::DeviceIntroduction::decode(&plain).map_err(Refused::new)?;
            let started = !link.run.lock().unwrap().is_empty();
            if started && intro.device != link.session.device() {
                return Err(Refused::new("the introduction names another key"));
            }
            if !started {
                if intro.device == link.session.device()
                    || link.introduced.lock().unwrap().contains(&intro.device)
                {
                    return Err(Refused::new(
                        "the introduction names a key another identity was given",
                    ));
                }
                let run = self.delegate(intro.device.to_vec(), not_before, count)?;
                *link.run.lock().unwrap() = run;
            }
            link.introduced.lock().unwrap().push(intro.device);
            let run = link.run.lock().unwrap().clone();
            if run.is_empty() {
                return Err(Refused::new("no run started on this link"));
            }
            // **the identity's two encryption secrets go with the run**
            // (`wire-format.md` §14.3.3) [author, 2026-11-19]: what lets the
            // device read what is sealed to the person
            let (kem_seed, auth) = self
                .handle
                .with_blocking(|c| c.encryption_secrets())
                .ok_or_else(|| Refused::new("this device holds no encryption secret to hand on"))?;
            let credential = rhtn_client::local::DeviceCredential {
                run,
                kem_seed: zeroize::Zeroizing::new(kem_seed),
                auth,
            };
            Ok(link.session.seal(&credential.encode()))
        })
    }

    /// On a device holding no seed: take a run into the credential it
    /// presents, each window verified under the identity
    /// (`wire-format.md` §8.2).  A window already held byte for byte is
    /// taken once; one overlapping it is refused.
    pub fn take_run(&self, run: Vec<Vec<u8>>) -> Result<(), Refused> {
        self.call("take_run", || {
            let me = self.handle.with_blocking(|c| c.public.clone());
            for d in &run {
                self.net.take_delegation(std::slice::from_ref(&me), d)?;
            }
            Ok(())
        })
    }

    /// The transport key this device presents: the public half the
    /// ceremony device delegates to.  On a device holding the seed it is
    /// the identity's classical member.
    #[must_use]
    pub fn presented_key(&self) -> Vec<u8> {
        self.call_plain("presented_key", || self.net.presented_key().to_vec())
    }

    /// **On a device holding no seed: take the identity's two encryption
    /// secrets** a pairing handed over (`wire-format.md` §14.3.3), so it
    /// opens what is sealed to the person and authenticates what it sends.
    pub fn take_encryption_secrets(&self, kem_seed: Vec<u8>, auth: Vec<u8>) -> Result<(), Refused> {
        self.call("take_encryption_secrets", || {
            let kem: [u8; 32] = kem_seed
                .as_slice()
                .try_into()
                .map_err(|_| Refused::new("an X-Wing seed is 32 bytes"))?;
            let auth: [u8; 32] = auth
                .as_slice()
                .try_into()
                .map_err(|_| Refused::new("an authentication key is 32 bytes"))?;
            self.handle
                .with_blocking(move |c| c.take_encryption_secrets(&kem, &auth));
            self.save()
        })
    }

    /// This client's own identity.
    pub fn me(&self) -> Id {
        self.call_plain("me", || id_of(&self.handle.me()))
    }

    /// This client's own public identity as `KeyMaterial`
    /// (`wire-format.md` §2.2).
    ///
    /// The keyhash [`Self::me`] returns names an identity to somebody who
    /// already holds its keys; this carries the keys themselves, and is
    /// what a participant hands to whoever must pin it — the hash of what
    /// this returns being that keyhash (`wire-format.md` §3.4). Public in
    /// its entirety: it is the half of the identity meant to travel.
    pub fn material(&self) -> Vec<u8> {
        self.call_plain("material", || {
            self.handle.with_blocking(|c| c.public.key_material())
        })
    }

    /// Begin a ceremony with `counterparty`, nominating witnesses from
    /// their neighbourhood (`light-client-requirements.md` §1.1).
    ///
    /// The intent is for the shell to carry to the other device by
    /// whatever means the two have; the protocol does not say how, and
    /// neither does this.
    pub fn begin(
        &self,
        counterparty: Option<Id>,
        nominees: Vec<Id>,
        initiator: bool,
    ) -> Result<(), Refused> {
        self.call("begin", || {
            let cp = match counterparty {
                Some(c) => {
                    Some(keyhash(&c).ok_or_else(|| Refused::new("a counterparty is 32 bytes"))?)
                }
                None => None,
            };
            let noms: Option<Vec<Keyhash>> = nominees.iter().map(|n| keyhash(n)).collect();
            let noms = noms.ok_or_else(|| Refused::new("a nominee is 32 bytes"))?;
            self.handle
                .with_blocking(move |c| c.begin(cp, noms, initiator).map(|_| ()))
                .map_err(|a| Refused::new(format!("{a:?}")))
        })
    }

    /// **The first QR this device shows** (`wire-format.md` §14.3.1): its
    /// identity and its contribution, as the bytes to put on the screen.
    ///
    /// Neither value is secret, and the section says so. What the optical
    /// channel buys is that each party read it off a screen it was looking
    /// at, which costs being there — the cost design §1 meters.
    pub fn optical_contribution(&self) -> Result<Vec<u8>, Refused> {
        self.call("optical_contribution", || {
            self.handle
                .with_blocking(|c| c.optical_contribution())
                .map_err(|a| Refused::new(format!("{a:?}")))
        })
    }

    /// The counterparty's first QR, as the camera read it. Who showed it
    /// comes back; a QR naming anybody but this ceremony's counterparty is
    /// refused.
    pub fn take_optical(&self, bytes: Vec<u8>) -> Result<Id, Refused> {
        self.call("take_optical", || {
            let taken = bytes.clone();
            let who = self.handle.with_blocking(move |c| {
                c.take_optical(&taken)
                    .map(|k| k.to_vec())
                    .map_err(|a| Refused::new(format!("{a:?}")))
            })?;
            // the transport pins the same key the client did, so the
            // payload session to this party can open (`wire-format.md`
            // §14.3.1; design §12.3's first contact)
            if let Ok(oc) = rhtn_client::local::OpticalContribution::decode(&bytes)
                && let Some(id) = rhtn_crypto::Identity::from_key_material(&oc.material)
            {
                self.net.pin_identity(&id);
            }
            Ok(who)
        })
    }

    /// **The second QR**: the ceremony-id this device computed from the two
    /// contributions (§14.3.1, design §7.5.2).
    pub fn transcript_confirm(&self) -> Result<Vec<u8>, Refused> {
        self.call("transcript_confirm", || {
            self.handle
                .with_blocking(|c| c.transcript_confirm())
                .map_err(|a| Refused::new(format!("{a:?}")))
        })
    }

    /// The counterparty's second QR, checked against this device's own:
    /// *"a mismatch is where a man in the middle shows, and the ceremony
    /// stops"*. The agreed ceremony-id comes back, which is what both
    /// devices name the ceremony by from here on.
    pub fn take_transcript(&self, bytes: Vec<u8>) -> Result<Id, Refused> {
        self.call("take_transcript", || {
            self.handle.with_blocking(move |c| {
                c.take_transcript(&bytes)
                    .map(|id| id.to_vec())
                    .map_err(|a| Refused::new(format!("{a:?}")))
            })
        })
    }

    /// **What the bearer carries** (§14.3.2): this device's intent as its
    /// carriage set — the exchange, then one continuation per 256 bundle
    /// entries beyond the first (§5.4).
    ///
    /// Each is an opaque string to move on whatever bearer the two devices
    /// have, in the order given. A shell reads none of them.
    pub fn intent_carriage(&self) -> Result<Vec<Vec<u8>>, Refused> {
        self.call("intent_carriage", || {
            self.handle
                .with_blocking(|c| c.intent_carriage())
                .map_err(|a| Refused::new(format!("{a:?}")))
        })
    }

    /// The counterparty's carriage set, in the order it arrived. How many
    /// continuations were accepted comes back: fewer than were sent is a
    /// shorter bundle and a smaller *n*, never a failed ceremony (§5.4).
    pub fn take_intent_carriage(&self, from: Id, carriage: Vec<Vec<u8>>) -> Result<u32, Refused> {
        self.call("take_intent_carriage", || {
            let f = keyhash(&from).ok_or_else(|| Refused::new("a party is 32 bytes"))?;
            self.handle.with_blocking(move |c| {
                c.take_intent_carriage(f, &carriage)
                    .map(|n| n as u32)
                    .map_err(|a| Refused::new(format!("{a:?}")))
            })
        })
    }

    /// **This device's dataset contribution** (`wire-format.md` §14.3.3):
    /// what another device of this identity reads to pair with it, shown
    /// as a ceremony's contribution is shown, and opaque to the shell
    /// (NET-019).  Pairing starts here; the pairing's key never leaves the
    /// kernel.
    pub fn dataset_contribution(&self) -> Result<Vec<u8>, Refused> {
        self.call("dataset_contribution", || {
            Ok(self.handle.with_blocking(|c| c.dataset_contribution()))
        })
    }

    /// The other device's contribution, as the camera read it: its
    /// archive heads come back.  One from a device of another identity is
    /// refused, and so is one that does not read.
    pub fn take_dataset_contribution(&self, bytes: Vec<u8>) -> Result<Vec<Vec<u8>>, Refused> {
        self.call("take_dataset_contribution", || {
            self.handle.with_blocking(move |c| {
                c.take_dataset_contribution(&bytes)
                    .map(|heads| heads.into_iter().map(|h| h.to_vec()).collect())
                    .map_err(|a| Refused::new(format!("{a:?}")))
            })
        })
    }

    /// **The pairing's id**, once both contributions are held: what the
    /// shell names the local radio's link by, as a ceremony's link is
    /// named by its ceremony-id.  Refused before the other device's
    /// contribution is in.
    pub fn dataset_pairing_id(&self) -> Result<Vec<u8>, Refused> {
        self.call("dataset_pairing_id", || {
            self.handle
                .with_blocking(|c| c.dataset_pairing_id().map(|id| id.to_vec()))
                .map_err(|a| Refused::new(format!("{a:?}")))
        })
    }

    /// **The sealed dataset for the device beside this one** (`wire-format.md`
    /// §14.3.3; APP-014): everything this device holds of the identity
    /// that the other lacks, sealed under the pairing.  The kernel asks
    /// this device's holder first, through the platform's operator, and
    /// refuses `Declined` on a no; the bytes are for the local bearer
    /// alone, never the network.
    pub fn dataset_carriage(&self) -> Result<Vec<u8>, Refused> {
        self.call("dataset_carriage", || {
            self.handle
                .with_blocking(|c| c.dataset_carriage())
                .map_err(|a| Refused::new(format!("{a:?}")))
        })
    }

    /// The sealed dataset from the device beside this one, taken into
    /// this device: its holder is asked first and `Declined` moves
    /// nothing; one that does not open under the pairing is `Unsealable`.
    /// What it came to is counted back, once it is written: what was taken
    /// is what a restart would need.
    pub fn take_dataset_carriage(&self, sealed: Vec<u8>) -> Result<DatasetTaken, Refused> {
        self.call("take_dataset_carriage", || {
            let took = self.handle.with_blocking(move |c| {
                c.take_dataset_carriage(&sealed)
                    .map(|r| DatasetTaken {
                        records: r.records as u64,
                        contacts: r.contacts as u64,
                        other: r.other as u64,
                        refused: r.refused as u64,
                    })
                    .map_err(|a| Refused::new(format!("{a:?}")))
            })?;
            self.save()?;
            Ok(took)
        })
    }

    /// **This side's candidates for the counterparty, anchored, for the
    /// bearer** (`wire-format.md` §14.3.2, design §12.6.3): gathered on the
    /// direct socket and sealed under the ceremony, so that two parties who
    /// met with no node leave with a route to each other.  Refused where no
    /// counterparty is pinned yet or nothing may be gathered.
    pub fn candidate_offer(&self) -> Result<Vec<u8>, Refused> {
        self.call("candidate_offer", || {
            let peer = self
                .handle
                .with_blocking(|c| c.counterparty())
                .ok_or_else(|| Refused::new("no counterparty yet"))?;
            let cands = self.net.offer_bytes(peer)?;
            self.handle
                .with_blocking(move |c| c.candidate_carriage(cands))
                .map_err(|a| Refused::new(format!("{a:?}")))
        })
    }

    /// **The counterparty's candidates off the bearer**: checked against the
    /// ceremony's anchor, then dialled.  Whether a direct path is now held.
    pub fn take_candidate_offer(&self, bytes: Vec<u8>) -> Result<bool, Refused> {
        self.call("take_candidate_offer", || {
            let peer = self
                .handle
                .with_blocking(|c| c.counterparty())
                .ok_or_else(|| Refused::new("no counterparty yet"))?;
            let cands = self
                .handle
                .with_blocking(move |c| c.take_candidate_carriage(&bytes))
                .map_err(|a| Refused::new(format!("{a:?}")))?;
            self.net.open_offered(peer, cands)
        })
    }

    /// Candidates for the direct path on the ceremony's local interfaces
    /// (§14.3.2, design §12.6.3), anchored.
    pub fn candidate_carriage(&self, candidates: Vec<u8>) -> Result<Vec<u8>, Refused> {
        self.call("candidate_carriage", || {
            self.handle
                .with_blocking(move |c| c.candidate_carriage(candidates))
                .map_err(|a| Refused::new(format!("{a:?}")))
        })
    }

    /// The counterparty's candidates, anchored or refused. An address to
    /// dial comes back, not evidence of anything.
    pub fn take_candidate_carriage(&self, bytes: Vec<u8>) -> Result<Vec<u8>, Refused> {
        self.call("take_candidate_carriage", || {
            self.handle
                .with_blocking(move |c| c.take_candidate_carriage(&bytes))
                .map_err(|a| Refused::new(format!("{a:?}")))
        })
    }

    /// This client's capture key as the anchored message the bearer
    /// carries at capture time (`wire-format.md` §14.3.2, design
    /// §7.5.2.6): [`Participant::capture_key`] under the ceremony's id.
    ///
    /// **The key crosses this boundary as bytes the shell owns**: what the
    /// kernel held of it is wiped as the call returns, and the shell wipes
    /// its copy once the bearer has carried it.
    pub fn capture_key_carriage(&self) -> Result<Vec<u8>, Refused> {
        self.call("capture_key_carriage", || {
            self.handle
                .with_blocking(|c| c.capture_key_carriage().map(|k| k.to_vec()))
                .map_err(|a| Refused::new(format!("{a:?}")))
        })
    }

    /// The counterparty's capture key, anchored to this ceremony or
    /// refused: the 32 bytes to hand [`Participant::capture`].  The
    /// carried bytes are wiped here once read; the shell wipes the key it
    /// is handed once the capture has taken it.
    pub fn take_capture_key_carriage(&self, bytes: Vec<u8>) -> Result<Vec<u8>, Refused> {
        self.call("take_capture_key_carriage", || {
            let bytes = zeroize::Zeroizing::new(bytes);
            self.handle
                .with_blocking(move |c| c.take_capture_key_carriage(&bytes).map(|k| k.to_vec()))
                .map_err(|a| Refused::new(format!("{a:?}")))
        })
    }

    /// The conversation's carriages for the co-present counterparty, in
    /// order, sealed under the local session (`wire-format.md` §14.3.2):
    /// what the shell's bearer carries, as it carried the intent, the
    /// outcomes and the capture key.
    ///
    /// **Drained, not read.** Each is returned once. The counterparty's
    /// leg of kinds 9 to 18 crosses the local interface (design §7.1)
    /// and no node carries it, so a shell that does not call this after
    /// every step of the conversation leaves the ceremony waiting on
    /// messages that are sitting here. A step produces one from a call
    /// on this side, from a carriage taken, or from a message that
    /// arrived over the network, so all three are moments to drain.
    #[must_use]
    pub fn carriages(&self) -> Vec<Vec<u8>> {
        self.call_plain("carriages", || self.handle.with_blocking(|c| c.carriages()))
    }

    /// A conversation carriage the bearer delivered from the counterparty:
    /// opened under the local session and taken as the step it carries,
    /// whose outcome reaches the shell as [`Event::Conversed`] exactly as
    /// a step that arrived over the network does.
    ///
    /// A carriage that will not open is dropped and nothing is said:
    /// there is no party to tell, since whoever sent it held no key
    /// (`wire-format.md` §14.3.2). What the step owes a witness goes out
    /// on the courier from here, where one is attached.
    pub fn take_carriage(&self, bytes: Vec<u8>) -> Result<(), Refused> {
        self.call("take_carriage", || {
            self.net.take_carriage(&self.handle, bytes)?;
            self.net.carry_outbox(&self.handle)?;
            let _ = self.save();
            Ok(())
        })
    }

    /// **Seal an in-person application frame (`kind`, `bytes`) under the
    /// active or just-finalised ceremony's local session key** [bench,
    /// 2026-11-30], so the shell can send hello, Adoption, and Peering frames
    /// over the open Bluetooth bearer without relying on direct UDP or a
    /// serving node.
    pub fn seal_local_frame(&self, kind: u64, bytes: Vec<u8>) -> Result<Vec<u8>, Refused> {
        self.call("seal_local_frame", || {
            self.handle
                .with_blocking(move |c| c.seal_local_frame(kind, &bytes))
                .map_err(|a| Refused::new(format!("{a:?}")))
        })
    }

    /// **Open an in-person application frame off the local ceremony bearer**
    /// ([`Participant::seal_local_frame`]).
    pub fn open_local_frame(&self, sealed: Vec<u8>) -> Result<LocalFrame, Refused> {
        self.call("open_local_frame", || {
            self.handle
                .with_blocking(move |c| {
                    c.open_local_frame(&sealed)
                        .map(|(from, kind, bytes)| LocalFrame {
                            from: id_of(&from),
                            kind,
                            bytes,
                        })
                })
                .map_err(|a| Refused::new(format!("{a:?}")))
        })
    }

    /// The verifiers this client selected of the counterparty's pool, and
    /// the basis each was eligible on (`wire-format.md` §5.5).
    pub fn select_verifiers(&self) -> Result<Vec<Selected>, Refused> {
        self.call("select_verifiers", || {
            self.handle
                .with_blocking(|c| c.select_verifiers())
                .map(|picked| {
                    picked
                        .into_iter()
                        .map(|(v, b)| Selected {
                            verifier: id_of(&v),
                            basis: b as u32,
                        })
                        .collect()
                })
                .map_err(|a| Refused::new(format!("{a:?}")))
        })
    }

    /// The responses gathered about the counterparty so far, as a screen
    /// shows them.
    pub fn responses(&self) -> Vec<Response> {
        self.call_plain("responses", || {
            self.handle.with_blocking(|c| {
                c.responses()
                    .iter()
                    .filter_map(|r| rhtn_client::query::Response::read(r).ok())
                    .map(|r| Response {
                        verifier: id_of(&r.verifier),
                        subject: id_of(&r.subject),
                        answer: Answer::of(r.verdict),
                    })
                    .collect()
            })
        })
    }

    /// Consent to a query about this subject, or decline
    /// (`light-client-requirements.md` §1.4).
    ///
    /// **The person is asked, and this returns what they answered.** A
    /// shell that consented on their behalf would be signing for them.
    /// Consenting is also what mints the grant, where one is owed: the
    /// two are one act of the subject, so they leave together.
    pub fn consent(&self, query: Vec<u8>) -> Result<Option<Consented>, Refused> {
        self.call("consent", || {
            self.handle.with_blocking(move |c| {
                let q =
                    rhtn_client::query::VerificationQuery::decode(&query).map_err(Refused::new)?;
                Ok(c.consent(&q).map(|(consent, grant)| Consented {
                    consent,
                    // the grant carries the capture key; the client's copy
                    // is wiped with it and the crossing copy is the shell's
                    grant: grant.map(|g| g.encode().to_vec()),
                }))
            })
        })
    }

    /// Attach to a serving node (`light-client-requirements.md` §3).
    ///
    /// **The session is this side's**, not the shell's (design §14.1.0).
    /// What the client sends and asks at attach goes over the wire from
    /// here; what comes back is what a screen shows, and no byte of the
    /// protocol crosses outward.
    ///
    /// A second attach replaces the first, which is how a client returns to
    /// its patron after a spell on a sibling.
    pub fn attach(
        &self,
        serving: Id,
        addresses: Vec<String>,
        population: Vec<Id>,
    ) -> Result<Attached, Refused> {
        self.call("attach", || {
            let node =
                keyhash(&serving).ok_or_else(|| Refused::new("a serving node is 32 bytes"))?;
            let pop: Option<Vec<Keyhash>> = population.iter().map(|p| keyhash(p)).collect();
            let pop = pop.ok_or_else(|| Refused::new("a population member is 32 bytes"))?;
            let addrs: Result<Vec<SocketAddr>, Refused> = addresses
                .iter()
                .map(|a| {
                    a.parse::<SocketAddr>()
                        .map_err(|_| Refused::new(format!("{a} is not an address")))
                })
                .collect();
            let addrs = addrs?;
            if addrs.is_empty() {
                return Err(Refused::new("a serving node needs at least one address"));
            }
            // **the horizon's word on where the node is comes first**, the
            // addresses given after [review, 2026-11-13]
            let given: Vec<String> = addrs.iter().map(|a| a.to_string()).collect();
            let order = self
                .handle
                .with_blocking(move |c| c.dial_order(&node, &given));
            // **a node whose move is being settled is not used at either
            // address** [author, 2026-11-16]
            if order.is_empty() {
                return Err(Refused::new(
                    "this node is not in use until its relocation is settled",
                ));
            }
            let addrs: Vec<SocketAddr> = order.iter().filter_map(|a| a.parse().ok()).collect();
            let a = self.net.attach(&self.handle, node, &addrs, pop)?;
            // **a connection sweeps what it may reach, unasked** [author,
            // 2026-11-23]: the resources granted here are on the person's
            // subnet page from the moment they connect, and no screen asks
            // them to look for any. What the sweep could not reach is said
            // to the diagnostics and not to the person
            match self.net.browse(&self.handle, node) {
                Ok(()) => self.icons_at(node),
                Err(why) => {
                    tracing::info!(target: "attach", node = %rhtn_client::diag::id8(&node), why = %why.reason(), "attach.unswept");
                }
            }
            self.save()?;
            Ok(a)
        })
    }

    /// Close the session cleanly and keep everything else: what a shell
    /// does when it is about to be suspended, so the serving node queues
    /// for this device from now rather than after three missed intervals.
    /// The state is written first.
    pub fn detach(&self) -> Result<(), Refused> {
        self.call("detach", || {
            self.save()?;
            self.net.detach();
            Ok(())
        })
    }

    /// Routine maintenance: sign what a witness's window has matured, send
    /// what the outbox holds, and ask again for what went unanswered and for
    /// a node key a message still waits on.  What that produces goes to the
    /// serving node from here.
    ///
    /// Refused where nothing is attached: maintenance is a conversation
    /// with a node, and there is no node.
    pub fn maintain(&self) -> Result<(), Refused> {
        self.call("maintain", || {
            self.net.maintain(&self.handle)?;
            self.save()
        })
    }

    /// Send `bytes` of `kind` to `to`, over the direct path where one is
    /// held and through the serving node otherwise (design §14.1.1).
    ///
    /// A shell's own traffic is [`crate::types::KIND_APPLICATION`]; the
    /// other kinds are the client's own and the adaptors answer them
    /// without a shell seeing them (design §14.2.4.6).
    pub fn send(&self, to: Id, kind: u64, bytes: Vec<u8>) -> Result<(), Refused> {
        self.call("send", || {
            let peer = keyhash(&to).ok_or_else(|| Refused::new("a recipient is 32 bytes"))?;
            self.net.send(peer, kind, bytes)?;
            // what it sealed, or still holds waiting for a node key, is
            // the client's state
            self.save()
        })
    }

    /// Where this client asks to be rung when something is waiting
    /// (design §14.1.5), or `None` to withdraw whatever the node holds.
    ///
    /// **The endpoint is the user's choice** and this side never obtains
    /// one: the shell hands over what the person's own service gave it.
    pub fn wake(&self, endpoint: Option<Wake>) -> Result<(), Refused> {
        self.call("wake", || self.net.wake(endpoint))
    }

    /// The next thing that arrived, or nothing within `timeout_ms`.
    ///
    /// **What crosses outward is what to draw.** Payload has already been
    /// decrypted here and the ciphertext never leaves.
    pub fn next_event(&self, timeout_ms: u64) -> Option<Event> {
        self.call_plain("next_event", || {
            let e = self.net.next_event(timeout_ms);
            if e.is_some() {
                // what arrived moved the client's state; the event is the shell's
                // either way, and a storage that did not take the state is
                // reported at the next call that can carry a refusal
                let _ = self.save();
            }
            // **and what changed, after whatever arrived**: the nouns the
            // kernel marked since the last call, as one event, so a shell
            // keeping a copy refreshes exactly those. Arrivals first, since
            // an arrival is usually what changed them.
            match e {
                Some(e) => {
                    let nouns = self.handle.with_blocking(|c| c.take_changed());
                    if nouns.contains(&rhtn_model::Noun::Contacts) {
                        self.pin_known();
                    }
                    if !nouns.is_empty() {
                        self.pending_changed.lock().unwrap().push(nouns);
                    }
                    Some(e)
                }
                None => {
                    let mut pending = std::mem::take(&mut *self.pending_changed.lock().unwrap());
                    let fresh = self.handle.with_blocking(|c| c.take_changed());
                    if fresh.contains(&rhtn_model::Noun::Contacts) {
                        self.pin_known();
                    }
                    if !fresh.is_empty() {
                        pending.push(fresh);
                    }
                    let mut nouns: Vec<rhtn_model::Noun> = pending.into_iter().flatten().collect();
                    nouns.sort();
                    nouns.dedup();
                    (!nouns.is_empty()).then_some(Event::Changed { nouns })
                }
            }
        })
    }

    /// Where every node this client can resolve sits (`rhtn_model::Placed`;
    /// `light-client-requirements.md` §4.2), one row per position.
    #[must_use]
    pub fn places(&self) -> Vec<rhtn_model::Placed> {
        self.call_plain("places", || {
            self.handle.with_blocking(|c| {
                c.horizon
                    .resolvable()
                    .into_iter()
                    .flat_map(|n| {
                        c.horizon
                            .places_of(&n)
                            .into_iter()
                            .map(move |p| rhtn_model::Placed {
                                node: n,
                                position: p.clone(),
                            })
                            .collect::<Vec<_>>()
                    })
                    .collect()
            })
        })
    }

    /// The infra nodes whose endpoint records this client holds, each with
    /// the addresses it answers at (`rhtn_model::Instance`;
    /// `light-client-requirements.md` §4). Composed here rather than in
    /// the kernel because an address is a transport point.
    #[must_use]
    pub fn instances(&self) -> Vec<rhtn_model::Instance> {
        self.call_plain("instances", || {
            self.handle.with_blocking(|c| {
                c.horizon
                    .reachable_infra()
                    .into_iter()
                    .map(|(keyhash, points)| rhtn_model::Instance {
                        keyhash,
                        addresses: points
                            .iter()
                            .filter_map(|p| {
                                rhtn_transport::session::NetworkPoint::decode_bytes(p).ok()
                            })
                            .map(|p| p.socket().to_string())
                            .collect(),
                    })
                    .collect()
            })
        })
    }

    /// Everybody this client can place without asking anyone.
    #[must_use]
    pub fn resolvable(&self) -> Vec<Id> {
        self.call_plain("resolvable", || {
            self.handle
                .with_blocking(|c| c.horizon.resolvable().iter().map(id_of).collect())
        })
    }

    /// How many adoption or sibling edges away a party is, or nothing
    /// beyond the horizon.
    #[must_use]
    pub fn distance(&self, node: Id) -> Option<u32> {
        self.call_plain("distance", || {
            let k = keyhash(&node)?;
            self.handle
                .with_blocking(move |c| c.horizon.distance(&k).map(|d| d as u32))
        })
    }

    /// Whether this client holds the transaction `txid` names, in its own
    /// archive or in what its patron propagated.
    #[must_use]
    pub fn holds(&self, txid: Id) -> bool {
        self.call_plain("holds", || {
            let Some(t) = keyhash(&txid) else {
                return false;
            };
            self.handle
                .with_blocking(move |c| c.horizon.holds(&t) || c.archive.get(&t).is_some())
        })
    }

    /// **The witnesses a held presence record names**, each as the pair
    /// (witness, nominated by), read from the signed body: what a screen
    /// says about who attested comes from the record and not from the
    /// conversation's last snapshot, which on the bench was taken before
    /// the witness signed and said nobody had (run 8bc1291-b1-node-1,
    /// 2026-10-25).  Empty where the record is not held or names none.
    #[must_use]
    pub fn record_witnesses(&self, txid: Id) -> Vec<Vec<Id>> {
        self.call_plain("record_witnesses", || {
            let Some(t) = keyhash(&txid) else {
                return Vec::new();
            };
            self.handle.with_blocking(move |c| {
                c.store
                    .records
                    .get(&t)
                    .and_then(|b| rhtn_archive::record::Record::parse(b).ok())
                    .map(|r| {
                        r.witnesses()
                            .into_iter()
                            .map(|(w, by)| vec![id_of(&w), id_of(&by)])
                            .collect()
                    })
                    .unwrap_or_default()
            })
        })
    }

    /// How many records the copy is a fold over.
    #[must_use]
    pub fn records(&self) -> u64 {
        self.call_plain("records", || {
            self.handle.with_blocking(|c| c.horizon.records() as u64)
        })
    }

    /// Drop what has left the horizon, and say how many parties were
    /// forgotten (`light-client-requirements.md` §4.2).
    pub fn prune(&self) -> u64 {
        self.call_plain("prune", || {
            self.handle.with_blocking(|c| c.horizon.prune() as u64)
        })
    }

    /// Whether a session with a serving node is held right now.
    pub fn attached(&self) -> bool {
        self.call_plain("attached", || !self.net.attachments().is_empty())
    }

    /// **Every node this client is attached to**: the serving node first,
    /// then the tabs — a session per address (`light-client-requirements.md`
    /// §2) [author, 2026-11-11].
    pub fn attachments(&self) -> Vec<Id> {
        self.call_plain("attachments", || {
            self.net.attachments().iter().map(id_of).collect()
        })
    }

    /// **A node agreed to serve from** — an invitation taken, an instance
    /// enrolled or launched — kept by the kernel with its addresses, which
    /// is what the shell attaches at every start [review, 2026-11-13: one
    /// store, the kernel's].
    pub fn agree_to(&self, serving: Id, addresses: Vec<String>) -> Result<(), Refused> {
        self.call("agree_to", || {
            let node = keyhash(&serving).ok_or_else(|| Refused::new("a node is 32 bytes"))?;
            if addresses.is_empty() {
                return Err(Refused::new("an agreement names at least one address"));
            }
            self.handle
                .with_blocking(move |c| c.agree_to(node, addresses.clone()));
            self.save()
        })
    }

    /// An agreement withdrawn.
    pub fn disagree(&self, serving: Id) -> Result<(), Refused> {
        self.call("disagree", || {
            let node = keyhash(&serving).ok_or_else(|| Refused::new("a node is 32 bytes"))?;
            self.handle.with_blocking(move |c| c.disagree(&node));
            self.save()
        })
    }

    /// Every node agreed to, with its addresses.
    pub fn agreed(&self) -> Vec<Agreed> {
        self.call_plain("agreed", || {
            self.handle.with_blocking(|c| {
                c.agreed()
                    .into_iter()
                    .map(|(n, addresses)| Agreed {
                        serving: id_of(&n),
                        addresses,
                    })
                    .collect()
            })
        })
    }

    /// **Every infrastructure instance this identity administers**, from
    /// `ClientStore::operator_instances` (`rhtn_model::OperatorInstance`).
    #[must_use]
    pub fn operator_instances(&self) -> Vec<rhtn_model::OperatorInstance> {
        self.call_plain("operator_instances", || {
            self.handle.with_blocking(|c| c.operator_instances())
        })
    }

    /// Record or update an operator instance row in `ClientStore`, preserving
    /// any existing SSH host key, pending token, or upkeep timestamp when the
    /// incoming record leaves them unset.
    pub fn remember_operator_instance(
        &self,
        instance: rhtn_model::OperatorInstance,
    ) -> Result<(), Refused> {
        self.call("remember_operator_instance", || {
            self.handle
                .with_blocking(move |c| c.remember_operator_instance(instance));
            self.save()
        })
    }

    /// Pinned SSH host key line for `at`, if any.
    #[must_use]
    pub fn operator_host_key(&self, at: String) -> Option<String> {
        self.call_plain("operator_host_key", || {
            self.handle
                .with_blocking(move |c| c.operator_host_key(&at).map(String::from))
        })
    }

    /// Pin the SSH host key line for `at` on its single `OperatorInstance` row.
    pub fn pin_operator_host_key(&self, at: String, host_key: String) -> Result<(), Refused> {
        self.call("pin_operator_host_key", || {
            self.handle
                .with_blocking(move |c| c.pin_operator_host_key(&at, host_key));
            self.save()
        })
    }

    /// Pending enrolment token for `at`, if any.
    #[must_use]
    pub fn operator_token(&self, at: String) -> Option<String> {
        self.call_plain("operator_token", || {
            self.handle
                .with_blocking(move |c| c.operator_token(&at).map(String::from))
        })
    }

    /// Set or clear the pending enrolment token on `at`'s row.
    pub fn set_operator_token(&self, at: String, token: Option<String>) -> Result<(), Refused> {
        self.call("set_operator_token", || {
            self.handle
                .with_blocking(move |c| c.set_operator_token(&at, token));
            self.save()
        })
    }

    /// Last upkeep visit timestamp (ms since epoch) for `at`, or `0`.
    #[must_use]
    pub fn operator_visited(&self, at: String) -> u64 {
        self.call_plain("operator_visited", || {
            self.handle.with_blocking(move |c| c.operator_visited(&at))
        })
    }

    /// Record the last upkeep visit timestamp (ms since epoch) on `at`'s row.
    pub fn set_operator_visited(&self, at: String, visited_ms: u64) -> Result<(), Refused> {
        self.call("set_operator_visited", || {
            self.handle
                .with_blocking(move |c| c.set_operator_visited(&at, visited_ms));
            self.save()
        })
    }

    /// Record the installed package-runner version on `at`'s row.
    pub fn set_operator_runner(&self, at: String, runner: u32) -> Result<(), Refused> {
        self.call("set_operator_runner", || {
            self.handle
                .with_blocking(move |c| c.set_operator_runner(&at, runner));
            self.save()
        })
    }

    /// **Atomically remove every trace of a destroyed or forgotten droplet**
    /// [bench, 2026-11-30]: deletes the row (subnet link, IP, SSH host key,
    /// token, upkeep timestamp, runner), clears matching `invited` entries,
    /// withdraws the serving agreement (`disagree`) if it pointed at that
    /// host, detaches any live QUIC session to that node, closes any cached
    /// SSH session to that host, and persists the updated state.
    pub fn forget_operator_instance(&self, at: String) -> Result<bool, Refused> {
        self.call("forget_operator_instance", || {
            let host = machine_of(&at).ok();
            let at_clone = at.clone();
            let (me, disagreed) = self.handle.with_blocking(move |c| {
                let me = c.keyhash();
                let disagreed = c.forget_operator_instance(&at_clone);
                (me, disagreed)
            });
            if let Some(h) = host {
                self.net.drive(self.machines.forget_host(&h));
            }
            if disagreed {
                self.net.detach_from(&self.handle, &me);
            }
            self.save()?;
            Ok(disagreed)
        })
    }

    /// Last node address `who` was invited to, if any.
    #[must_use]
    pub fn invited_to(&self, who: Id) -> Option<String> {
        self.call_plain("invited_to", || {
            let k = keyhash(&who)?;
            self.handle
                .with_blocking(move |c| c.invited_to(&k).map(String::from))
        })
    }

    /// Record that `who` has been invited to `at`.
    pub fn remember_invited(&self, who: Id, at: String) -> Result<(), Refused> {
        self.call("remember_invited", || {
            let k = keyhash(&who).ok_or_else(|| Refused::new("a member is 32 bytes"))?;
            self.handle
                .with_blocking(move |c| c.remember_invited(k, at));
            self.save()
        })
    }

    /// **An invitation naming a node, at `to`**
    /// (`rhtn_client::relocation`): held as a relocation, the newest
    /// replacing what was held; a node never agreed to is held as a first
    /// invitation, a move from no address [author, 2026-11-17]. Whether it
    /// was held; false for the address already agreed with nothing held.
    pub fn offer_relocation(
        &self,
        node: Id,
        to: String,
        subnet: Option<Id>,
        label: Option<String>,
    ) -> Result<bool, Refused> {
        self.call("offer_relocation", || {
            let node = keyhash(&node).ok_or_else(|| Refused::new("a node is 32 bytes"))?;
            let subnet = subnet.as_deref().and_then(keyhash);
            to.parse::<SocketAddr>()
                .map_err(|_| Refused::new(format!("{to} is not an address")))?;
            let held = self
                .handle
                .with_blocking(move |c| c.offer_relocation(node, to, subnet, label));
            self.save()?;
            Ok(held)
        })
    }

    /// **Dial the address a relocation names and say what answered**: the
    /// node as itself, nothing yet, or something that is not the node. The
    /// relocation as it now stands; none where nothing is held. Only an
    /// unproved one is dialled.
    ///
    /// **A failed one is told to the operator and to nobody else**
    /// [author, 2026-11-16]: a message to the patron naming the address
    /// and what answered there, and the record goes once it is sent. One
    /// that cannot be sent yet is sent at the next call.
    pub fn prove_relocation(&self, node: Id) -> Result<Option<rhtn_model::Relocation>, Refused> {
        self.call("prove_relocation", || {
            use rhtn_client::relocation::Found;
            use rhtn_transport::bind::Refusal;
            use rhtn_transport::session::Proof;
            let node = keyhash(&node).ok_or_else(|| Refused::new("a node is 32 bytes"))?;
            let Some(r) = self.handle.with_blocking(move |c| c.relocation(&node)) else {
                return Ok(None);
            };
            if r.standing == rhtn_model::Standing::Failed {
                return self.report_failed(node, r);
            }
            if r.standing != rhtn_model::Standing::Unproved {
                return Ok(Some(r));
            }
            let addr: SocketAddr =
                r.to.parse()
                    .map_err(|_| Refused::new(format!("{} is not an address", r.to)))?;
            // a lapsed run is the node's own, asked again later, and not
            // an irregularity
            let found = match self.net.prove(node, addr) {
                Proof::Proved => Found::Proved,
                Proof::Unreached(_) | Proof::Refused(Refusal::Window) => Found::Unreached,
                Proof::Refused(why) => Found::Failed(why.to_string()),
            };
            let to = r.to.clone();
            let now = self.handle.with_blocking(move |c| {
                c.relocation_proved(&node, &to, found);
                c.relocation(&node)
            });
            self.save()?;
            match now {
                Some(r) if r.standing == rhtn_model::Standing::Failed => {
                    self.report_failed(node, r)
                }
                other => Ok(other),
            }
        })
    }

    /// **The person accepted the relocation**: the new address is the
    /// agreement from now on. The address, for the shell to attach at.
    pub fn accept_relocation(&self, node: Id) -> Result<String, Refused> {
        self.call("accept_relocation", || {
            let node = keyhash(&node).ok_or_else(|| Refused::new("a node is 32 bytes"))?;
            let to = self
                .handle
                .with_blocking(move |c| c.accept_relocation(&node))
                .ok_or_else(|| {
                    Refused::new("no relocation the person can accept is held for that node")
                })?;
            self.save()?;
            Ok(to)
        })
    }

    /// **The person would not connect there**: the agreement stands, and
    /// the node stays unused until another invitation.
    pub fn decline_relocation(&self, node: Id) -> Result<(), Refused> {
        self.call("decline_relocation", || {
            let node = keyhash(&node).ok_or_else(|| Refused::new("a node is 32 bytes"))?;
            if !self
                .handle
                .with_blocking(move |c| c.decline_relocation(&node))
            {
                return Err(Refused::new("no proved relocation is held for that node"));
            }
            self.save()
        })
    }

    /// Every relocation held (`rhtn_model::Relocation`).
    #[must_use]
    pub fn relocations(&self) -> Vec<rhtn_model::Relocation> {
        self.call_plain("relocations", || {
            self.handle.with_blocking(|c| c.relocations())
        })
    }

    /// **Close the tab to one node.** The serving node itself is closed by
    /// `detach`, which closes every tab with it.
    pub fn detach_from(&self, serving: Id) -> Result<(), Refused> {
        self.call("detach_from", || {
            let node = keyhash(&serving).ok_or_else(|| Refused::new("a node is 32 bytes"))?;
            self.net.detach_from(&self.handle, &node);
            self.save()?;
            Ok(())
        })
    }

    /// Drop the ceremony under way without a record: the shell's Stop,
    /// told to the kernel so that nothing of the conversation is answered
    /// after it.  Nothing sealed is filed and the seed goes with it; the
    /// counterparty and the witnesses hear nothing, there being no message
    /// for it (`wire-format.md` §7.10.1), and read the silence.  Outside a
    /// ceremony it does nothing.
    pub fn abandon(&self) -> Result<(), Refused> {
        self.call("abandon", || {
            self.handle.with_blocking(|c| c.abandon());
            self.save()
        })
    }

    /// The retention this device declares at its next intent, in whole
    /// years (design §7.5.1).
    #[must_use]
    pub fn retention_years(&self) -> u64 {
        self.call_plain("retention_years", || {
            self.handle.with_blocking(|c| c.retention_years())
        })
    }

    /// Declare the retention for the ceremonies from here on, in whole
    /// years (design §7.5.1).  Refused at zero and while a ceremony is
    /// under way, its intent having stated the figure.
    pub fn set_retention_years(&self, years: u64) -> Result<(), Refused> {
        self.call("set_retention_years", || {
            self.handle
                .with_blocking(move |c| c.set_retention_years(years))
                .map_err(Refused::new)?;
            self.save()
        })
    }

    /// Set it.  **Not a control a shipped client offers its person** — the
    /// figure is the design's and a client that shortened it would be
    /// weakening its own attestation — but the instrument that drives
    /// process tests and the bench needs it: a four-minute wait is
    /// untestable in a process whose clock it does not own, and a bench
    /// run wants the window short enough to repeat [author, 2026-10-21].
    /// Zero is the wait off.
    pub fn set_witness_window_s(&self, seconds: u64) -> Result<(), Refused> {
        self.call("set_witness_window_s", || {
            self.handle
                .with_blocking(move |c| c.cfg.witness_window_s = seconds);
            Ok(())
        })
    }

    /// **The continuity check's window, set the same way** (design §7.5):
    /// the instrument's to set and not a person's, for the reason the
    /// witness window above is. A releasable build holds the counterparty
    /// across four minutes; zero is the check off, which a field-test build
    /// has by default and a process test whose clock it does not own wants.
    pub fn set_continuity_window_ms(&self, ms: u64) -> Result<(), Refused> {
        self.call("set_continuity_window_ms", || {
            self.handle
                .with_blocking(move |c| c.cfg.continuity.duration_ms = ms);
            Ok(())
        })
    }

    /// The ceremony this client is in, once both intents have crossed.
    #[must_use]
    pub fn ceremony(&self) -> Option<Id> {
        self.call_plain("ceremony", || {
            self.handle
                .with_blocking(|c| c.ceremony_id().map(|i| i.to_vec()))
        })
    }

    /// The key this client's own captures will be sealed under, for the
    /// counterparty to capture with (design §7.5.2).  The kernel's copy is
    /// wiped as the call returns; the bytes handed across are the shell's
    /// to wipe.
    pub fn capture_key(&self) -> Result<Vec<u8>, Refused> {
        self.call("capture_key", || {
            self.handle.with_blocking(|c| {
                c.capture_key()
                    .map(|k| k.to_vec())
                    .map_err(|a| Refused::new(format!("{a:?}")))
            })
        })
    }

    /// **Begin the capture's hold** (design §7.1 item 5): planned now,
    /// turned by [`Participant::capture_tick`] from a thread of the shell's
    /// for the ceremony's window, and sealed by [`Participant::capture_seal`]
    /// when the window is out.  The three together are what
    /// [`Participant::capture`] does in one call for a shell with nothing
    /// else to do meanwhile; a phone has the verification to run.
    pub fn capture_begin(&self) -> Result<(), Refused> {
        self.call("capture_begin", || {
            self.handle
                .with_blocking(|c| c.capture_begin())
                .map_err(|a| Refused::new(format!("{a:?}")))
        })
    }
}
