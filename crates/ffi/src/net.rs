//! The kernel's own side of the wire (design §14.1.0).
//!
//! **One participant, one kernel.** Everything that touches the network is
//! here: the endpoint, the session with the serving node, the courier that
//! carries what the client says, and the two readers that carry what
//! arrives back in.  A shell above this boundary holds no protocol state
//! and parses no wire bytes, which is the second parser design §11.2 names
//! as the hazard.
//!
//! **What crosses outward is what to draw** — decrypted payload, a verdict,
//! a session's mode — and never an encoding.

use crate::types::{Id, Refused, id_of};
use rhtn_adaptors::actor::Handle;
use rhtn_adaptors::attached::{self, AttachedNode};
use rhtn_adaptors::beyond::{Beyond, Beyonder};
use rhtn_adaptors::courier::{Courier, Inlet};
use rhtn_adaptors::direct::{Direct, Gate, LightDirect, Reachable};
use rhtn_archive::Keyhash;
use rhtn_archive::submission::WakeEndpoint;
use rhtn_client::ceremony::Dispatched;
use rhtn_transport::session::{
    AttachOutcome, ClientConfig, Log, Proof, Reachability, Session, attach_any,
    decode_sibling_update, encode_sibling_update, prove_at,
};
use rhtn_transport::tls::{self, Party, Pins};
use rhtn_transport::traversal::Candidate;
use std::collections::{BTreeMap, HashMap};
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender};

/// What an attach achieved, as a screen shows it.
/// A node an identity agreed to serve from, as the kernel keeps it.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct Agreed {
    /// The node.
    pub serving: Id,
    /// Where the agreement said it answers, `host:port` each.
    pub addresses: Vec<String>,
}

/// What an attach answered: the node that is serving, whether it named
/// this client as primary or in failover in its subtree, and how much
/// payload was queued for it there.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct Attached {
    /// The node the session is with.
    pub serving: Id,
    /// False on a sibling: the session holds the replicated state but not
    /// the authority to countersign, and the user is owed the difference
    /// (design §14.1.2, `light-client-requirements.md` §4).
    pub primary: bool,
    /// What the responding node says is waiting for this client.  Advisory,
    /// and in a degraded session normally zero, since siblings hold no
    /// queue state.
    pub queued: u64,
}

/// Where a client asks to be rung (design §14.1.5), as the shell hands it
/// over.  **The shell obtains it; this side never does.**
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct Wake {
    /// Where the service is posted to.
    pub url: String,
    /// What the posted body is encrypted to.
    pub key: Vec<u8>,
    /// **What the post is signed with** [author, 2026-11-06]: the
    /// client's own key, since the push service refuses a post signed by
    /// any key but the one its subscription was bound to, and the seed
    /// lives here (design §14.1.5). 32 bytes, a P-256 scalar.
    ///
    /// **A secret this shell hands to its node on purpose**, which is why
    /// it is derived rather than minted: a client restoring from its
    /// phrase re-derives the key its subscription is bound to.
    pub signing_key: Vec<u8>,
    /// When the service says the endpoint stops working, if it said.
    pub lapses_at: Option<u64>,
}

/// **The connection, which is the model's** (`rhtn_model::Connection`):
/// detached, attached and to whom, reconnecting, lost and why. Changes
/// arrive as [`Event::Connection`].
pub use rhtn_model::Connection as Status;

/// Something that arrived, already decrypted; or the connection changing.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum Event {
    /// The connection changed: a failover began, landed on a sibling, or
    /// found none.
    Connection(Status),
    /// **Nouns of the model that changed** since the last event
    /// (`rhtn_model::Noun`): a shell keeping a copy refreshes these. Raised
    /// by the kernel's own choke points, drained at each `next_event`.
    Changed {
        /// Which, each once, in the model's order.
        nouns: Vec<rhtn_model::Noun>,
    },
    /// Application payload from `from`, with the kind it came under.
    ///
    /// **The kind is the application's to read** (`wire-format.md`
    /// §7.10.1): 0 is application payload proper, and a kind this client
    /// does not know arrives here too, so a shell that puts its own
    /// traffic on one of its own numbers can tell the two apart.
    Payload {
        /// Who sent it.
        from: Id,
        /// The kind it came under.
        kind: u64,
        /// The plaintext.
        bytes: Vec<u8>,
    },
    /// **Application payload from a sender this client cannot attribute**
    /// [author, 2026-11-19]: shown under the alias it carries and marked
    /// unverified, never as the person it names, and not answered — a
    /// reply goes only to a contact [author, 2026-11-20].
    Unverified {
        /// The keyhash it names, unverified: with the alias, what indexes
        /// its thread, and reaching nobody.
        from: Id,
        /// The alias it carries, display only.
        alias: String,
        /// The kind it came under.
        kind: u64,
        /// The plaintext.
        bytes: Vec<u8>,
    },
    /// A verifier's copy of the response it gave about this subject: the
    /// query it answered, or why the copy was refused.
    ResponseCopy {
        /// The verifier that answered.
        from: Id,
        /// The query it answered, where the copy read.
        query: Option<Id>,
        /// Why the copy was refused, where it was.
        refused: Option<String>,
    },
    /// A late response, attached to the record it supplements or not.
    Late {
        /// The verifier that answered late.
        from: Id,
        /// The record it supplements, where one was found.
        record: Option<Id>,
        /// Why it was refused, where it was.
        refused: Option<String>,
    },
    /// A message between peers came to something (design §6.3): a locator
    /// held, a backup held or returned, a reconcile, a refusal.
    Peer {
        /// The peer.
        from: Id,
        /// What it came to, in the kernel's words.
        what: String,
    },
    /// A verifier answered a query this device put to it: the query and
    /// the verdict, or why the response was refused.
    Answered {
        /// The verifier that answered.
        from: Id,
        /// The query answered, where the response read.
        query: Option<Id>,
        /// The verdict, where there is one.
        answer: Option<crate::types::Answer>,
        /// Why the response was refused, where it was.
        refused: Option<String>,
    },
    /// The ceremony's conversation moved (`wire-format.md` §7.10.1): what
    /// arrived from `from` came to this, as a [`Conversation`] the shell
    /// switches on and in words for the notice line, and the record where
    /// it finalized.  What the step owed in answer went out from here.
    Conversed {
        /// Who the step arrived from.
        from: Id,
        /// Which step it was, to switch on.
        step: Conversation,
        /// The same step in words, for a notice line.
        what: String,
        /// The record, where the step finalized one.
        record: Option<Id>,
    },
}

/// A party's refusal to sign a proposed body (`wire-format.md` §7.10.2,
/// `SigningReply` field 2): the code on the wire, 1 to 4, and the
/// kernel's words for it.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct SigningRefusal {
    /// The code the wire carries, 1 to 4.
    pub code: u32,
    /// The kernel's words for it.
    pub why: String,
}

impl SigningRefusal {
    fn of(r: &rhtn_client::record::Refusal) -> SigningRefusal {
        SigningRefusal {
            code: r.code() as u32,
            why: format!("{r:?}"),
        }
    }
}

/// One move of the ceremony's conversation, as the kernel's `Conversed`
/// names it (`crates/client/src/sequence.rs`), for a shell to switch on
/// rather than read the words of.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum Conversation {
    /// A consent request about me: consented and answered, or declined.
    Consent {
        /// The query asked about me.
        query: Id,
        /// Whether I consented.
        consented: bool,
    },
    /// The subject consented to a query I issued: it went to its verifier.
    Consented {
        /// The query the subject consented to.
        query: Id,
    },
    /// A nominee answered the request to witness: it attests, or declined.
    WitnessAnswer {
        /// The nominee that answered.
        witness: Id,
        /// Whether it will attest.
        attests: bool,
    },
    /// Asked to witness: this device will, or declined.
    Asked {
        /// Whether this device will attest.
        attests: bool,
    },
    /// The counterparty's gathered responses arrived, at the proposer.
    Gathered {
        /// How many responses arrived.
        responses: u32,
    },
    /// A signer's back-pointers arrived, at the proposer.
    BackPointers {
        /// Whose back-pointers arrived.
        signer: Id,
    },
    /// Shown the body: signed, or refused; the reply went either way.
    Reviewed {
        /// The refusal sent back, where this device refused.
        refused: Option<SigningRefusal>,
    },
    /// A signer replied, at the proposer: its entries, or its refusal.
    Signed {
        /// Which signer replied.
        signer: Id,
        /// Its refusal, where it refused rather than signed.
        refused: Option<SigningRefusal>,
    },
    /// The record finalized and held.
    Finalized {
        /// The finalized record.
        txid: Id,
    },
    /// Observed and kept, as a witness or the counterparty; nothing owed.
    Observed {
        /// The step's wire kind (`wire-format.md` §7.10.1).
        kind: u64,
    },
    /// Not taken: from no party to a ceremony this client is in or
    /// witnesses, a body that does not read, or a step it cannot take.
    Refused {
        /// The step's wire kind, where the bytes named one.
        kind: u64,
        /// Why it was not taken.
        why: String,
    },
}

impl Conversation {
    fn of(c: &rhtn_client::sequence::Conversed) -> Conversation {
        use rhtn_client::sequence::Conversed as C;
        match c {
            C::Consent { query, consented } => Conversation::Consent {
                query: query.to_vec(),
                consented: *consented,
            },
            C::Consented { query } => Conversation::Consented {
                query: query.to_vec(),
            },
            C::WitnessAnswer { witness, flags } => Conversation::WitnessAnswer {
                witness: id_of(witness),
                attests: flags.is_some(),
            },
            C::Asked { flags, .. } => Conversation::Asked {
                attests: flags.is_some(),
            },
            C::Gathered { responses } => Conversation::Gathered {
                responses: *responses as u32,
            },
            C::BackPointers { signer } => Conversation::BackPointers {
                signer: id_of(signer),
            },
            C::Reviewed { refused } => Conversation::Reviewed {
                refused: refused.as_ref().map(SigningRefusal::of),
            },
            C::Signed { signer, refused } => Conversation::Signed {
                signer: id_of(signer),
                refused: refused.as_ref().map(SigningRefusal::of),
            },
            C::Finalized { txid } => Conversation::Finalized { txid: id_of(txid) },
            C::Observed { kind } => Conversation::Observed { kind: *kind },
            C::Refused { kind, why } => Conversation::Refused {
                kind: *kind,
                why: why.clone(),
            },
        }
    }
}

/// **One attachment**: a session with one node, with its own slot for a
/// failover to replace, its own status, and the tasks that read it. There
/// is no first among attachments [restructure step 3, 2026-11-14]: the
/// node attached to first is a tab like the rest, and closing it leaves
/// the others serving.
struct Attachment {
    _serving: Arc<AttachedNode>,
    current: Current,
    status: Arc<Mutex<Status>>,
    tasks: Vec<tokio::task::JoinHandle<()>>,
}

impl Drop for Attachment {
    fn drop(&mut self) {
        for t in &self.tasks {
            t.abort();
        }
    }
}

/// What a detached client carries payload with (see [`Net::stand_detached`]).
struct Detached {
    /// The socket itself, to close when the device moves.  **The one
    /// direct socket this client has**: an attach's courier carries over
    /// it too, rather than binding a second whose connection table would
    /// be empty while the shared reachable set said *held* (run
    /// 0c8c8f8-a3-node-1, 2026-10-24: every payload after the attach took
    /// the relay, and a 426 KiB blob the relay would not take went
    /// nowhere).
    direct: LightDirect,
    /// Where the socket delivers: the attach's courier while one is live,
    /// this one otherwise.
    _inlet: Inlet,
    /// The interface it was bound on: what [`Net::refresh_detached`]
    /// compares against the one the device routes out of now.
    local: std::net::IpAddr,
}

impl Drop for Detached {
    fn drop(&mut self) {
        self.direct.close();
    }
}

/// **The port a detached client's direct socket takes where it is free**,
/// the next ephemeral one otherwise.  A client's own number
/// (`light-client-requirements.md` §4), no part of the wire: a candidate a
/// contact kept (`ClientStore::direct_hints`) names an address *and a
/// port*, and a port that changed at every restart would make every kept
/// candidate stale the moment this device came back.  One above a node's
/// default (`wire-format.md` §4.4), so a node and a client on one host do
/// not contend.
const DIRECT_PORT: u16 = 7432;

/// **How often a client reaches for its peers** (design §6.3: peers keep
/// each other's current endpoint, and a peer must be reachable to be of
/// use as one).  Each round dials every peer no path is held to at the
/// candidates it last offered, and offers this side's own back, so the two
/// hold each other's present address.  A chosen value, freely tunable
/// (design §21.1.1).  **Fifteen minutes is a placeholder to be de-rated
/// before release** [author, 2026-10-25]: peering is not a bandwidth-
/// intensive feature, restoring contacts is not time-sensitive, and a
/// dataset that dribbles back from one's peers over a day is restored
/// well enough.  One minute on the bench, for the reason the witness
/// window runs thirty seconds: a test cycle at production values would
/// be prohibitively slow.
pub(crate) const PEER_CONTACT_EVERY: Duration =
    Duration::from_secs(if cfg!(feature = "fieldtest") { 60 } else { 900 });

/// How one peer stood at the end of a contact round.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Contacted {
    pub peer: Keyhash,
    /// Whether a direct path is held now.
    pub held: bool,
    /// What happened: `held` already, `dialled` now, `no hint` to dial
    /// at, `unreached` at the hint held.
    pub how: &'static str,
}

/// The session in force, read by the attached node's requests and swapped
/// by a failover without rebuilding what hangs off it.
type Current = Arc<Mutex<Option<Arc<Session>>>>;

/// **The one direct socket, behind a handle the courier keeps for its
/// lifetime**: the socket under it is replaced when the device moves
/// ([`Net::refresh_detached`]) with the courier and every attachment
/// unmoved; before a socket is bound, nothing is reachable and nothing
/// goes direct.
pub(crate) struct SwappableDirect {
    inner: Mutex<Option<Arc<dyn Direct>>>,
}

type DirectFut<'a, T> = std::pin::Pin<Box<dyn std::future::Future<Output = T> + Send + 'a>>;

impl SwappableDirect {
    fn new() -> Self {
        SwappableDirect {
            inner: Mutex::new(None),
        }
    }
    fn swap(&self, d: Option<Arc<dyn Direct>>) {
        *self.inner.lock().unwrap() = d;
    }
    fn get(&self) -> Option<Arc<dyn Direct>> {
        self.inner.lock().unwrap().clone()
    }
}

impl Direct for SwappableDirect {
    fn reachable(&self) -> Reachable {
        self.get().map(|d| d.reachable()).unwrap_or_default()
    }
    fn gather(&self, peer: Keyhash) -> DirectFut<'_, Option<Vec<Candidate>>> {
        Box::pin(async move {
            match self.get() {
                Some(d) => d.gather(peer).await,
                None => None,
            }
        })
    }
    fn open(&self, peer: Keyhash, candidates: Vec<Candidate>) -> DirectFut<'_, bool> {
        Box::pin(async move {
            match self.get() {
                Some(d) => d.open(peer, candidates).await,
                None => false,
            }
        })
    }
    fn deliver(&self, peer: Keyhash, bytes: Vec<u8>) -> DirectFut<'_, bool> {
        Box::pin(async move {
            match self.get() {
                Some(d) => d.deliver(peer, bytes).await,
                None => false,
            }
        })
    }
    fn fetch_file(
        &self,
        peer: Keyhash,
        transfer_id: String,
        save_to: std::path::PathBuf,
        expected_sha256: [u8; 32],
    ) -> DirectFut<'_, Result<u64, String>> {
        Box::pin(async move {
            match self.get() {
                Some(d) => {
                    d.fetch_file(peer, transfer_id, save_to, expected_sha256)
                        .await
                }
                None => Err("direct socket is not bound".into()),
            }
        })
    }
}

pub(crate) struct Net {
    /// Taken on the way out.  **A runtime dropped inside an asynchronous
    /// context panics**, and a shell has no way to know whether the thread
    /// it releases a participant on is inside one; shutting the runtime
    /// down in the background never blocks and so never can.
    rt: Option<tokio::runtime::Runtime>,
    endpoint: quinn::Endpoint,
    /// What this client presents in a handshake: its own classical member,
    /// held here as well as on the client's thread from the same seeds; or
    /// the delegated transport credential of a device that holds no seed
    /// (design §23.3), which the transport alone needs.
    me: Party,
    /// The one configuration every attach and failover dials with: its
    /// sibling cache, address book and TLS resumption store survive the
    /// session they were filled on, which is what makes a cold-start
    /// fallback and 0-RTT reattachment possible (§8.2, §9.2).
    cfg: ClientConfig,
    /// Every node a session is held with, in the order attached; the
    /// first in this order is what the one status slot the shell reads
    /// answers with, until the shell reads a status per attachment.
    attachments: Arc<Mutex<Vec<(Keyhash, Attachment)>>>,
    /// The one courier, made when the client first stands and never
    /// replaced: every attachment is a serving added to it.
    courier: Arc<Mutex<Option<Arc<Courier>>>>,
    forward: Mutex<Option<tokio::task::JoinHandle<()>>>,
    /// The direct socket's handle (see [`SwappableDirect`]).
    direct: Arc<SwappableDirect>,
    events_tx: UnboundedSender<Event>,
    events: Mutex<UnboundedReceiver<Event>>,
    /// Run after every inbound dispatch, whether or not the shell hears
    /// of it: the client's state written.  **A delivery moves the client's
    /// state whether or not it becomes an event**, and a verifier's whole
    /// service — the session its grant opened, the query it answered —
    /// produced none; on the bench a phone restarted and had lost every
    /// session it had served on since its last event [2026-10-12].
    persist: Mutex<Option<Arc<dyn Fn() + Send + Sync>>>,
    /// The peers a direct path is held to: shared with the client, whose
    /// route reads it, and with the socket that fills it.
    reachable: Reachable,
    /// The courier a detached client carries payload with: the direct
    /// path over a socket of its own and a serving node that is nobody
    /// (design §6.4, §12.6.3).  Built once the client's thread exists and
    /// kept for the life of the process; an attach's courier takes
    /// precedence while one is live.
    detached: Arc<Mutex<Option<Detached>>>,
    /// Nonces for what this client hands its node: the platform's random
    /// source, which is the only one this workspace has.
    nonce: Arc<dyn Fn() -> [u8; 16] + Send + Sync>,
    /// The dialler for nodes that do not serve this client, and what it
    /// has resolved.
    ///
    /// **Built once and outliving every attach**, because what it holds
    /// is about other people's nodes: a resolution thrown away because
    /// this client reattached would be asked again for no reason, and the
    /// pool it keeps is bounded in time regardless.
    beyonder: Arc<Beyonder>,
    beyond: Arc<Beyond>,
    /// Local files offered for direct peer-to-peer download, keyed by
    /// `(authorized_peer, transfer_id)`, paired with registration time so
    /// offers expire after [`FILE_OFFER_TTL`] and stay bounded by
    /// [`MAX_FILE_OFFERS`].
    file_offers: FileOffers,
}

/// Active local P2P file offers, keyed by `(authorized_peer, transfer_id)`.
type FileOffers = Arc<
    Mutex<std::collections::HashMap<(Keyhash, String), (std::path::PathBuf, std::time::Instant)>>,
>;

/// How long a local P2P file offer stays fetchable before expiring.
const FILE_OFFER_TTL: Duration = Duration::from_secs(3600);
/// Maximum concurrent local P2P file offers retained in memory.
const MAX_FILE_OFFERS: usize = 64;

/// How long one dial may take before the next endpoint is tried: the
/// client's own number (`light-client-requirements.md` §4), no part of the
/// wire.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);

/// The waits before each attempt to attach again after a loss, in seconds;
/// the last repeats (`light-client-requirements.md` §4.1).
const REATTACH_AFTER_S: [u64; 5] = [15, 30, 60, 120, 300];

impl Net {
    /// A network for a client that has not attached to anything yet.
    ///
    /// The endpoint takes an ephemeral port on the loopback interface; a
    /// light client dials and is never dialled, so nothing depends on which
    /// port it got.
    pub(crate) fn new(
        me: Party,
        pins: Pins,
        nonce: Arc<dyn Fn() -> [u8; 16] + Send + Sync>,
        sink: usize,
    ) -> Result<Net, Refused> {
        let rt = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            // the workers say whose kernel they serve, so what they log
            // reaches that kernel's diagnostics ([`crate::diag::enter`])
            .on_thread_start(move || crate::diag::enter(sink))
            .build()
            .map_err(|e| Refused::new(format!("no runtime: {e}")))?;
        // quinn binds inside a runtime, so the endpoint is built in this
        // one and not in whatever the caller happens to be on
        let endpoint = rt
            .block_on(async { tls::client_endpoint("0.0.0.0:0".parse().unwrap()) })
            .map_err(|e| Refused::new(format!("no endpoint: {e:?}")))?;
        let bind = match me.presenter.credential() {
            Some(c) => rhtn_transport::bind::Binding::default().with_credential(c.clone()),
            None => Default::default(),
        };
        let cfg = ClientConfig {
            me: me.clone(),
            pins: pins.clone(),
            bind,
            capabilities: BTreeMap::new(),
            attestation: None,
            filter: None,
            sibling_cache: Arc::new(Mutex::new(Vec::new())),
            addresses: Arc::new(Mutex::new(HashMap::new())),
            cursors: Default::default(),
            tls: Arc::new(Mutex::new(Default::default())),
            connect_timeout: CONNECT_TIMEOUT,
            on_reachability: None,
            log: Log::default(),
        };
        let (events_tx, events) = tokio::sync::mpsc::unbounded_channel();
        let beyonder = Beyonder::new(endpoint.clone(), cfg.clone());
        let beyond = Beyond::new(beyonder.clone(), nonce.clone());
        let attachments: Arc<Mutex<Vec<(Keyhash, Attachment)>>> = Arc::new(Mutex::new(Vec::new()));
        // a request to a node this kernel is attached to goes over the
        // session it holds (`wire-format.md` §7.7.1), never a second
        // connection from the same endpoint
        beyonder.use_held_sessions({
            let held = attachments.clone();
            Arc::new(move |node: &Keyhash| {
                let held = held.lock().unwrap();
                held.iter()
                    .find(|(k, _)| k == node)
                    .and_then(|(_, a)| a.current.lock().unwrap().clone())
                    .map(|s| s.conn.clone())
            })
        });
        Ok(Net {
            reachable: Reachable::default(),
            detached: Arc::new(Mutex::new(None)),
            rt: Some(rt),
            endpoint,
            me,
            cfg,
            attachments,
            courier: Arc::new(Mutex::new(None)),
            forward: Mutex::new(None),
            direct: Arc::new(SwappableDirect::new()),
            events_tx,
            events: Mutex::new(events),
            persist: Mutex::new(None),
            nonce,
            beyonder,
            beyond,
            file_offers: Arc::new(Mutex::new(std::collections::HashMap::new())),
        })
    }

    pub(crate) fn status(&self) -> Status {
        self.attachments
            .lock()
            .unwrap()
            .first()
            .map(|(_, a)| a.status.lock().unwrap().clone())
            .unwrap_or(Status::Detached)
    }

    /// The set the client's own route reads, for the client to be built on.
    pub(crate) fn reachable(&self) -> Reachable {
        self.reachable.clone()
    }

    pub(crate) fn direct_to(&self, peer: &Keyhash) -> bool {
        self.reachable.holds(peer)
    }

    /// Register a local file offered to `peer` under `transfer_id` for direct P2P download.
    pub(crate) fn register_file_offer(
        &self,
        peer: Keyhash,
        transfer_id: String,
        path: std::path::PathBuf,
    ) {
        let now = std::time::Instant::now();
        let mut map = self.file_offers.lock().unwrap();
        map.retain(|_, (_, at)| now.duration_since(*at) < FILE_OFFER_TTL);
        while map.len() >= MAX_FILE_OFFERS {
            let Some(oldest) = map
                .iter()
                .min_by_key(|(_, (_, at))| *at)
                .map(|(k, _)| k.clone())
            else {
                break;
            };
            map.remove(&oldest);
        }
        map.insert((peer, transfer_id), (path, now));
    }

    /// Download an offered file directly peer-to-peer from `peer` over a direct QUIC stream.
    pub(crate) fn download_direct_file(
        &self,
        handle: &Handle,
        peer: Keyhash,
        transfer_id: String,
        save_to: std::path::PathBuf,
        expected_sha256: [u8; 32],
    ) -> Result<u64, Refused> {
        let rt = self.rt();
        let direct = self.direct.clone();
        let courier = self.courier.lock().unwrap().clone();
        let h = handle.clone();
        rt.block_on(async move {
            if !direct.reachable().holds(&peer)
                && let Some(c) = courier
            {
                let hint = h
                    .with(move |cl| cl.store.direct_hints.get(&peer).cloned())
                    .await;
                if let Some(bytes) = hint {
                    let _ = c.open_offered(peer, &bytes).await;
                }
                if !direct.reachable().holds(&peer) {
                    c.offer(peer).await;
                    let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
                    while !direct.reachable().holds(&peer) && tokio::time::Instant::now() < deadline
                    {
                        tokio::time::sleep(Duration::from_millis(150)).await;
                    }
                }
            }
            direct
                .fetch_file(peer, transfer_id, save_to, expected_sha256)
                .await
                .map_err(Refused::new)
        })
    }

    /// Query a serving node for its custom WebP emoji list (`name = None`) or one WebP (`Some`).
    pub(crate) fn emoji_request(
        &self,
        node: Option<Keyhash>,
        name: Option<String>,
    ) -> Result<rhtn_archive::emoji::EmojiReply, Refused> {
        let rt = self.rt();
        let session = {
            let list = self.attachments.lock().unwrap();
            let chosen = match node {
                Some(n) => list.iter().find(|(k, _)| *k == n).or_else(|| list.first()),
                None => list.first(),
            };
            chosen.and_then(|(_, a)| a.current.lock().unwrap().clone())
        }
        .ok_or_else(|| Refused::new("not attached to a serving node"))?;
        let nonce = (self.nonce)();
        let body = rhtn_archive::emoji::EmojiRequest { nonce, name }.encode();
        rt.block_on(async move {
            let raw = tokio::time::timeout(
                Duration::from_secs(8),
                session.request(rhtn_archive::emoji::REQUEST_EMOJI, &body),
            )
            .await
            .map_err(|_| Refused::new("node did not answer custom emoji request in time"))?
            .map_err(|e| Refused::new(format!("node refused custom emoji request: {e:?}")))?;
            let reply = rhtn_archive::emoji::EmojiReply::decode(&raw).map_err(Refused::new)?;
            if reply.nonce != nonce {
                return Err(Refused::new("custom emoji reply nonce mismatch"));
            }
            Ok(reply)
        })
    }

    /// Sweep the serving node's catalog (`light-client-requirements.md`
    /// §8): the client's queries carried and each reply taken until the
    /// node's portion is complete or truncated.
    pub(crate) fn browse(&self, handle: &Handle, node: Keyhash) -> Result<(), Refused> {
        let courier = self.attached_courier()?;
        let carried = self.rt().block_on(async move {
            let msgs = handle.with(move |c| c.browse_at(node)).await;
            courier.carry(msgs).await
        });
        if carried
            .refused
            .iter()
            .any(|m| matches!(m, rhtn_client::ceremony::Msg::CatalogQuery(_)))
        {
            return Err(Refused::new("that node answered no catalog query"));
        }
        if !carried.refused.is_empty() {
            return Err(Refused::new("that node served no catalog page"));
        }
        Ok(())
    }

    /// **The key this device signs a board post under where it holds no
    /// seed** (`wire-format.md` §10.3.1; design §23.3): its delegated
    /// transport key, and the delegation in force to staple. Nothing on a
    /// device that presents the identity's own key.
    pub(crate) fn delegated_signer(
        &self,
    ) -> Option<(rhtn_crypto::signer::DelegatedSigner, Vec<u8>)> {
        let c = self.me.credential()?;
        Some((c.signer(), c.current()?.raw))
    }

    /// **Hand a post this client wrote to the node serving it**
    /// (`wire-format.md` §10.3): the frame carried on the session held
    /// there. A frame that did not leave is an error, and the caller
    /// forgets the post.
    pub(crate) fn board_carry(&self, msgs: Vec<rhtn_client::ceremony::Msg>) -> Result<(), Refused> {
        let courier = self.attached_courier()?;
        let carried = self.rt().block_on(async move { courier.carry(msgs).await });
        if carried.refused.is_empty() {
            Ok(())
        } else {
            Err(Refused::new(
                "the node serving that subnet did not take the post",
            ))
        }
    }

    /// The cached sibling list as it goes to storage
    /// (`light-client-requirements.md` §4: persisted across restarts,
    /// because it cannot be discovered once the serving node is dark).
    pub(crate) fn siblings(&self) -> Vec<u8> {
        encode_sibling_update(&self.cfg.sibling_cache.lock().unwrap())
    }

    /// The list back, whole or not at all: a failed or partial load means
    /// no cached siblings, never a partial list.
    pub(crate) fn restore_siblings(&self, b: &[u8]) -> usize {
        let list = decode_sibling_update(b, &self.cfg.me.keyhash).unwrap_or_default();
        for s in &list {
            if let Some(km) = &s.key_material {
                let _ = self.cfg.pins.pin(s.keyhash, km);
            }
        }
        let n = list.len();
        *self.cfg.sibling_cache.lock().unwrap() = list;
        n
    }

    pub(crate) fn presented_key(&self) -> [u8; 32] {
        self.me.presenter.presented_key()
    }

    /// Take a delegation into the run this device presents (`wire-format.md`
    /// §8.2): verified under `ids`, naming this device's key, and not
    /// overlapping a window already held.  Refused where the device holds
    /// the seed and presents no delegation.
    pub(crate) fn take_delegation(
        &self,
        ids: &[rhtn_crypto::Identity],
        raw: &[u8],
    ) -> Result<(), Refused> {
        let c = self
            .me
            .credential()
            .ok_or_else(|| Refused::new("this device holds the seed and presents no delegation"))?;
        c.add(ids, raw)
            .map(|_| ())
            .map_err(|e| Refused::new(format!("delegation refused: {e}")))
    }

    fn rt(&self) -> &tokio::runtime::Runtime {
        self.rt
            .as_ref()
            .expect("the runtime outlives every call on this side")
    }

    /// Run `f` to its end on this side's runtime: what an exchange with a
    /// machine over ssh (`rhtn_reach`) is driven by.
    pub(crate) fn drive<F: std::future::Future>(&self, f: F) -> F::Output {
        self.rt().block_on(f)
    }

    /// Close the session and drop everything hung off it.
    pub(crate) fn detach(&self) {
        let all = std::mem::take(&mut *self.attachments.lock().unwrap());
        let mut conns = Vec::new();
        for (node, a) in all {
            if let Some(s) = a.current.lock().unwrap().take() {
                s.conn.close(quinn::VarInt::from_u32(0), b"detached");
                conns.push(s.conn.clone());
            }
            if let Some(c) = self.courier.lock().unwrap().clone() {
                c.drop_serving(&node);
            }
        }
        // a clean close, so each node queues for this device
        if !conns.is_empty() {
            self.rt().block_on(async move {
                for conn in conns {
                    let _ = tokio::time::timeout(Duration::from_secs(1), conn.closed()).await;
                }
            });
        }
        if let Some(d) = self.detached.lock().unwrap().as_ref() {
            d.direct.set_stun(None);
        }
        let _ = self.events_tx.send(Event::Connection(Status::Detached));
    }

    /// **A tab closed**: its session, its place in the courier and its
    /// addresses in the client. The serving node itself is closed by
    /// [`Self::detach`].
    pub(crate) fn detach_from(&self, handle: &Handle, node: &Keyhash) {
        let taken = {
            let mut all = self.attachments.lock().unwrap();
            all.iter()
                .position(|(k, _)| k == node)
                .map(|i| all.remove(i))
        };
        let Some((_, a)) = taken else { return };
        if let Some(s) = a.current.lock().unwrap().take() {
            s.conn.close(quinn::VarInt::from_u32(0), b"detached");
        }
        if let Some(c) = self.courier.lock().unwrap().clone() {
            c.drop_serving(node);
        }
        let node = *node;
        handle.with_blocking(move |c| c.detached_from(&node));
    }

    /// Every node attached to: the serving node first, then the tabs.
    pub(crate) fn attachments(&self) -> Vec<Keyhash> {
        self.attachments
            .lock()
            .unwrap()
            .iter()
            .map(|(k, _)| *k)
            .collect()
    }

    /// The courier payload goes by: the attach's while one is live, the
    /// detached one otherwise (design §6.4).  What needs a serving node asks
    /// [`Net::attached_courier`] instead.
    fn courier(&self) -> Result<Arc<Courier>, Refused> {
        self.courier
            .lock()
            .unwrap()
            .clone()
            .ok_or_else(|| Refused::new("the client is not standing"))
    }

    /// The courier, where a node is attached; what needs a node refuses
    /// otherwise rather than carrying into nowhere.
    fn attached_courier(&self) -> Result<Arc<Courier>, Refused> {
        if self.attachments.lock().unwrap().is_empty() {
            return Err(Refused::new("no serving node is attached"));
        }
        self.courier()
    }

    /// The one courier, made the first time anything needs it: over the
    /// direct socket's handle, forwarding what arrives as events, writing
    /// after arrivals where a shell wired that, reaching beyond.
    fn courier_or_new(&self, handle: &Handle) -> Arc<Courier> {
        let mut slot = self.courier.lock().unwrap();
        if let Some(c) = slot.as_ref() {
            return c.clone();
        }
        let direct: Arc<dyn Direct> = self.direct.clone();
        let (courier, events) = Courier::new(handle.clone(), direct);
        if let Some(p) = self.persist.lock().unwrap().clone() {
            courier.write_after_arrivals(p);
        }
        courier.reach_beyond(self.beyond.clone());
        *self.forward.lock().unwrap() =
            Some(self.rt().spawn(forward(events, self.events_tx.clone())));
        *slot = Some(courier.clone());
        courier
    }

    /// **The payload path with no node** (design §6.4, §12.6.3): the direct
    /// socket bound on the interface this device routes out of, gated to
    /// contacts, and a courier over it whose serving node is nobody — so a
    /// pair that met with nothing reachable but each other, and handed
    /// candidates across the bearer, can speak afterwards; and so the legs
    /// after a record (an adoption, a peering) have a path when no node
    /// does.  Built once; a second call is a no-op.  Before this every
    /// courier was born at an attach, and a detached client refused every
    /// send with "no serving node is attached" (bench, 2026-10-24).
    pub(crate) fn stand_detached(&self, handle: &Handle) -> Result<(), Refused> {
        if self.detached.lock().unwrap().is_some() {
            return Ok(());
        }
        let cfg = self.cfg.clone();
        let reachable = self.reachable.clone();
        let handle_for_task = handle.clone();
        let courier = self.courier_or_new(handle);
        let built = self.rt().block_on(async move {
            let inlet = Inlet::default();
            let gate: Gate = {
                let h = handle_for_task.clone();
                let pins = cfg.pins.clone();
                Arc::new(move |peer| {
                    let peer = *peer;
                    let held = h.with_blocking(move |c| {
                        c.store
                            .contacts
                            .contains_key(&peer)
                            .then(|| c.known.iter().find(|i| i.keyhash == peer).cloned())
                    });
                    // **a contact's key is pinned by the time a dial of it
                    // is decided**: one made on arrival, by the card a
                    // stranger's first message carried, has passed through
                    // no call of the shell's that pins, and its candidates
                    // are dialled as they arrive
                    if let Some(Some(id)) = &held {
                        pins.pin_identity(id);
                    }
                    held.is_some()
                })
            };
            // the control stream (`wire-format.md` §9.1): this side's
            // introduction on a dial, and a dialler's taken as a cold call
            let control = {
                let h1 = handle_for_task.clone();
                let h2 = handle_for_task.clone();
                let offers = self.file_offers.clone();
                rhtn_adaptors::direct::Control {
                    introduce: Arc::new(move || {
                        let h = h1.clone();
                        Box::pin(async move { h.with(|c| c.own_introduction().ok()).await })
                    }),
                    introduced: Arc::new(move |from, bytes| {
                        let h = h2.clone();
                        Box::pin(async move {
                            h.with(move |c| {
                                c.known.iter().any(|k| k.keyhash == from)
                                    || c.take_cold_introduction(&from, &bytes)
                            })
                            .await
                        })
                    }),
                    file_serve: Some(Arc::new(move |peer, tid| {
                        let now = std::time::Instant::now();
                        let mut map = offers.lock().unwrap();
                        map.retain(|_, (_, at)| now.duration_since(*at) < FILE_OFFER_TTL);
                        map.get(&(peer, tid)).map(|(path, _)| path.clone())
                    })),
                }
            };
            // the interface the default route leaves by: a host candidate a
            // peer on the same network can dial, with no node to ask
            let local = interface_toward("1.1.1.1:443".parse().unwrap());
            // the stable port first, whatever is free otherwise
            let mut bound = None;
            for port in [DIRECT_PORT, 0] {
                match LightDirect::bind(
                    cfg.me.clone(),
                    cfg.pins.clone(),
                    cfg.bind
                        .clone()
                        .with_held(Arc::new(handle_for_task.clone())),
                    reachable.clone(),
                    SocketAddr::new(local, port),
                    None,
                    None,
                    gate.clone(),
                    inlet.inbound(),
                    control.clone(),
                ) {
                    Ok(d) => {
                        bound = Some(d);
                        break;
                    }
                    Err(e) if port != 0 => {
                        tracing::info!(target: "pay", port, error = %e, "pay.direct.port_taken");
                    }
                    Err(e) => return Err(Refused::new(format!("no direct socket: {e}"))),
                }
            }
            let direct = bound.expect("bound, or returned");
            tracing::info!(
                target: "pay",
                addr = %direct.addr().map(|a| a.to_string()).unwrap_or_default(),
                "pay.direct.bound"
            );
            inlet.bind(courier.inbound());
            Ok::<_, Refused>(Detached {
                direct,
                _inlet: inlet,
                local,
            })
        })?;
        let socket: Arc<dyn Direct> = Arc::new(built.direct.clone());
        *self.detached.lock().unwrap() = Some(built);
        self.direct.swap(Some(socket));
        Ok(())
    }

    /// **The device's network changed** (`light-client-requirements.md`
    /// §9: the hardware crosses inward).  Where the interface the device
    /// routes out of is no longer the one the direct socket was bound on,
    /// that socket reaches nothing and nothing reaches it: it is closed,
    /// every path it held forgotten, and a new one stood.  Whether a new
    /// socket was stood.
    pub(crate) fn refresh_detached(&self, handle: &Handle) -> Result<bool, Refused> {
        let now = interface_toward("1.1.1.1:443".parse().unwrap());
        let stale = {
            let d = self.detached.lock().unwrap();
            d.as_ref().map(|d| d.local != now)
        };
        match stale {
            Some(false) => Ok(false),
            Some(true) => {
                tracing::info!(target: "pay", from = %self.detached.lock().unwrap().as_ref().map(|d| d.local.to_string()).unwrap_or_default(), to = %now, "pay.direct.moved");
                // dropped outside the lock: the drop closes a socket
                let old = self.detached.lock().unwrap().take();
                drop(old);
                self.reachable.clear();
                self.stand_detached(handle)?;
                Ok(true)
            }
            None => {
                self.stand_detached(handle)?;
                Ok(true)
            }
        }
    }

    /// **Reach for every peer** (design §6.3): a path already held is left
    /// alone; a peer with no path is dialled at the candidates it last
    /// offered, and where that opens, this side's own candidates go back
    /// over it, so the peer's kept address for this device is the current
    /// one.  Refused where this client has no courier at all.
    pub(crate) fn contact_peers(&self, handle: &Handle) -> Result<Vec<Contacted>, Refused> {
        let courier = self.courier()?;
        let (peers, hints) = handle.with_blocking(|c| (c.peers(), c.store.direct_hints.clone()));
        let h = handle.clone();
        Ok(self.rt().block_on(contact_round(courier, h, peers, hints)))
    }

    /// The contact round on its own clock ([`PEER_CONTACT_EVERY`]), for
    /// as long as the process runs; the first round one interval in, the
    /// start having already dialled what it could.
    pub(crate) fn schedule_contact(
        &self,
        handle: Handle,
        every: Duration,
        after: Arc<dyn Fn() + Send + Sync>,
    ) {
        let slot = self.courier.clone();
        self.rt().spawn(async move {
            let mut tick = tokio::time::interval(every);
            tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
            tick.tick().await;
            loop {
                tick.tick().await;
                let courier = slot.lock().unwrap().clone();
                let Some(courier) = courier else {
                    continue;
                };
                let (peers, hints) = handle
                    .with(|c| (c.peers(), c.store.direct_hints.clone()))
                    .await;
                if peers.is_empty() {
                    continue;
                }
                contact_round(courier, handle.clone(), peers, hints).await;
                // a round may have taken a deposit or reconciled: written
                after();
            }
        });
    }

    /// This side's candidates for `peer`, for a carriage the shell owns
    /// (design §12.6.3); refused where the path to that party may not be
    /// direct or nothing could be gathered.
    pub(crate) fn offer_bytes(&self, peer: Keyhash) -> Result<Vec<u8>, Refused> {
        let courier = self.courier()?;
        self.rt()
            .block_on(async move { courier.offer_bytes(peer).await })
            .ok_or_else(|| Refused::new("no candidates: the path to that party may not be direct"))
    }

    /// Open the path `peer`'s candidates name; whether one is now held.
    pub(crate) fn open_offered(&self, peer: Keyhash, bytes: Vec<u8>) -> Result<bool, Refused> {
        let courier = self.courier()?;
        Ok(self
            .rt()
            .block_on(async move { courier.open_offered(peer, &bytes).await }))
    }

    /// **Whether `node` answers at `addr` as itself**: a dial that binds the
    /// key it is shown and closes, opening no session (`rhtn_transport::
    /// session::prove_at`).
    pub(crate) fn prove(&self, node: Keyhash, addr: SocketAddr) -> Proof {
        let (cfg, ep) = (self.cfg.clone(), self.endpoint.clone());
        self.rt()
            .block_on(async move { prove_at(&cfg, &ep, node, addr).await })
    }

    pub(crate) fn attach(
        &self,
        handle: &Handle,
        node: Keyhash,
        addrs: &[SocketAddr],
        population: Vec<Keyhash>,
    ) -> Result<Attached, Refused> {
        // **every attachment is a tab** [restructure step 3, 2026-11-14]:
        // a session with this node beside whatever else is held, over the
        // one courier; the same node again is the replacement it always was
        self.detach_from(handle, &node);
        self.cfg
            .addresses
            .lock()
            .unwrap()
            .insert(node, addrs.to_vec());
        // **how far this device has collected from the node** goes with the
        // attach as field 5 (`wire-format.md` §8.2): the client keeps it
        // with its own state, so a restarted process is handed what is
        // newer and not the whole queue again
        let held = handle.with_blocking(move |c| c.payload.cursors.get(&node).copied());
        {
            let mut cursors = self.cfg.cursors.lock().unwrap();
            match held {
                Some(c) => cursors.insert(node, c),
                None => cursors.remove(&node),
            };
        }
        // the one direct socket and the one courier, stood if not yet
        self.stand_detached(handle)?;
        let courier = self.courier()?;
        let courier_for_task = courier.clone();
        let socket = {
            let d = self.detached.lock().unwrap();
            d.as_ref().expect("stood a line above").direct.clone()
        };
        let cfg = self.cfg.clone();
        let (handle_for_task, ep, nonce) =
            (handle.clone(), self.endpoint.clone(), self.nonce.clone());
        let addrs = addrs.to_vec();
        let events_tx = self.events_tx.clone();
        let attachments = self.attachments.clone();
        let built = self.rt().block_on(async move {
            let (serving_node, mut session) = match attach_any(&cfg, &ep, node, &addrs, false)
                .await
            {
                AttachOutcome::Attached(s) => (node, s),
                AttachOutcome::Refused => {
                    return Err(Refused::new("the serving node refused this client"));
                }
                AttachOutcome::Unbound(why) => {
                    return Err(Refused::new(format!("no session: {why}")));
                }
                AttachOutcome::EndpointFailure(e) => match try_failover(&cfg, &ep, &handle_for_task, node).await {
                    Ok(landed) => landed,
                    Err(last) => {
                        return Err(Refused::new(format!(
                            "no session: the serving node is unreachable ({e}) and no failover answered ({last})"
                        )));
                    }
                },
            };
            let (deliveries, frames) = take_readers(&mut session);
            reopen_sealed(&handle_for_task, serving_node, &session).await;
            socket.set_stun(Some(session.conn.remote_address()));
            // the address the session landed on is the one the client
            // certainly holds for this node (`wire-format.md` §7.7.1)
            let landed = session.conn.remote_address().to_string();
            // **and where the node asked for placed this identity**
            // (`wire-format.md` §8.2 field 7): a sibling answering in
            // failover is not its patron, and its silence says nothing
            let placement = (serving_node == node).then(|| session.ack.placement.clone());
            // and whether it answered as the node this identity is served
            // by, which is whom a placement under another patron is from
            let serving = session.ack.mode == 0;
            // **ingest the serving node's delegation into the client horizon**
            // so `NodeKey` replies signed by a delegated node's transport key
            // verify immediately at attach (and after every renewal).
            let ack_delegation = session.ack.delegation.clone();
            handle_for_task
                .with(move |c| {
                    if let Some(raw) = ack_delegation {
                        let known = c.known.clone();
                        c.horizon
                            .ingest_serving_delegation(&serving_node, &raw, &known[..]);
                    }
                    c.attached_through(serving_node, vec![landed]);
                    if let Some(p) = placement
                        && let Err(why) = c.placed_by(serving_node, p, serving)
                    {
                        tracing::info!(target: "attach", node = %rhtn_client::diag::id8(&serving_node), why = %why, "attach.placement_refused");
                    }
                })
                .await;
            let (mode, queued) = (session.ack.mode, session.ack.queued);
            let session = Arc::new(session);
            let current: Current = Arc::new(Mutex::new(Some(session.clone())));
            let reads = current.clone();
            let serving = AttachedNode::new(
                serving_node,
                Arc::new(move || reads.lock().unwrap().clone()),
                nonce,
            );
            courier_for_task.serve_also(serving.clone());
            let status = Arc::new(Mutex::new(Status::Attached {
                serving: serving_node,
                primary: mode == 0,
            }));
            // **register the live session before `attach_at` sweeps**:
            // `attach_at` immediately fires minted node-key fetches and
            // profile requests that ask `beyonder.held_sessions` for this
            // node's address/connection (B-46).
            attachments.lock().unwrap().push((
                serving_node,
                Attachment {
                    _serving: serving.clone(),
                    current: current.clone(),
                    status: status.clone(),
                    tasks: Vec::new(),
                },
            ));
            let carried = courier_for_task.attach_at(serving_node, population).await;
            let tasks = vec![
                attached::follow(
                    handle_for_task.clone(),
                    serving_node,
                    courier_for_task.clone(),
                    frames,
                ),
                attached::collect(
                    serving_node,
                    courier_for_task.inbound_via(serving_node),
                    deliveries,
                ),
                tokio::spawn(watch(
                    session,
                    serving_node,
                    cfg,
                    ep,
                    handle_for_task,
                    current.clone(),
                    status.clone(),
                    events_tx,
                    courier_for_task.clone(),
                    serving.clone(),
                    attachments.clone(),
                )),
            ];
            if let Some((_, entry)) = attachments
                .lock()
                .unwrap()
                .iter_mut()
                .rev()
                .find(|(k, _)| *k == serving_node)
            {
                entry.tasks = tasks;
            } else {
                // The attachment was detached while `attach_at` was in flight:
                // abort the spawned follow/collect/watch tasks so none leak.
                for t in tasks {
                    t.abort();
                }
            }
            Ok::<_, Refused>((
                serving_node,
                mode,
                queued,
                (carried.left.len(), carried.refused.len()),
            ))
        })?;
        let (serving_node, mode, queued, (left, refused)) = built;
        // **an undelivered message does not undo the attach** [author,
        // 2026-11-23: "there should be no dropped sessions"]: what waits on
        // a node key stays with the client and maintenance asks again, and
        // what the node refused is said here and nowhere else
        if refused > 0 || left > 0 {
            tracing::warn!(
                target: "attach",
                node = %rhtn_client::diag::id8(&serving_node),
                left,
                refused,
                "attach.unsent"
            );
        }
        if let Some(p) = self.persist.lock().unwrap().clone() {
            courier.write_after_arrivals(p);
        }
        self.beyond
            .note_hops_with(self.handle_for_hops(handle.clone()));
        // the answer tells the shell; no event, as before — an event is
        // what a change the shell did not ask for raises
        Ok(Attached {
            serving: id_of(&serving_node),
            primary: mode == 0,
            queued,
        })
    }

    /// Carry whatever the client has made and not yet handed up.
    ///
    /// **Called after every step that finishes a record**, rather than
    /// left to the next maintenance: a transaction nobody has seen is one
    /// the network cannot act on, and the party that made it is the only
    /// one that can offer it.
    pub(crate) fn carry_outbox(&self, handle: &Handle) -> Result<(), Refused> {
        let Ok(courier) = self.attached_courier() else {
            return Ok(());
        };
        let carried = self.rt().block_on(async move {
            let msgs = handle.with(|c| c.outbox()).await;
            courier.carry(msgs).await
        });
        if !carried.refused.is_empty() {
            return Err(Refused::new(
                "the serving node would not take the record: it is unpropagated",
            ));
        }
        Ok(())
    }

    /// Take a conversation carriage off the bearer and put what it came
    /// to on the one event stream.
    ///
    /// **With or without a node.** Attached, the courier does it, so the
    /// two arrivals look the same to the shell. Detached, the step runs
    /// here and its outcome is put on the stream by the same hand: a
    /// formation ceremony completes with no node reachable (design §6.4)
    /// and a carriage must not wait on one.
    pub(crate) fn take_carriage(&self, handle: &Handle, bytes: Vec<u8>) -> Result<(), Refused> {
        if let Ok(courier) = self.courier() {
            self.rt()
                .block_on(async move { courier.take_carriage(bytes).await });
            return Ok(());
        }
        let (peer, taken) =
            handle.with_blocking(move |c| (c.counterparty(), c.take_conversation_carriage(&bytes)));
        // a carriage that will not open is dropped, as the courier drops
        // one: there is nobody to tell
        if let (Some(peer), Ok(conversed)) = (peer, taken)
            && let Some(e) = event_of(peer, Dispatched::Conversation(conversed))
        {
            let _ = self.events_tx.send(e);
        }
        Ok(())
    }

    /// Carry messages the client made outside its outbox: the
    /// conversation's legs to witnesses and verifiers.
    ///
    /// **Detached is not an error when nothing needed a node.** The
    /// counterparty's leg of kinds 9 to 18 crosses the local interface and
    /// no node carries it ([`Participant::carriages`]), so a ceremony with
    /// no witness and no verifier produces nothing here at all — and a
    /// formation ceremony is exactly that shape: two identities at their
    /// genesis, no witnesses, no responses (`wire-format.md` §3.2 subtype
    /// 1, design §6.4's escape).
    ///
    /// [`Net::take_carriage`] was already written both ways and says so in
    /// its own comment, *"a carriage must not wait on one"*; this half was
    /// not, so a nodeless pair crossed the optical channel and the capture
    /// and then stopped dead at the conversation with *no
    /// serving node is attached* — 49 seconds in, with everything the
    /// record needed already in hand [measured, 2026-10-07].
    ///
    /// Anything that genuinely wanted the network is still refused, and
    /// named: dropping it silently would lose a witness's request.
    /// The same, keeping what came back for a caller whose request has an
    /// answer of its own: a `ResourceResponse` (`wire-format.md` §11.1),
    /// which belongs to the application and to no state here.
    pub(crate) fn carry_for_answer(
        &self,
        msgs: Vec<rhtn_client::ceremony::Msg>,
    ) -> Result<Vec<Vec<u8>>, Refused> {
        let courier = self.attached_courier()?;
        let carried = self.rt().block_on(async move { courier.carry(msgs).await });
        if !carried.refused.is_empty() {
            return Err(Refused::new(
                "the node hosting it did not answer the request",
            ));
        }
        Ok(carried.answers)
    }

    /// Carry, and say who was not reached: the recipients of what the
    /// serving node refused, for the kernel to count as unavailable
    /// (design §7.1, a witness that does not appear).  What no path carried
    /// at all is still an error, as in [`Net::carry`].
    pub(crate) fn carry_noting(
        &self,
        msgs: Vec<rhtn_client::ceremony::Msg>,
    ) -> Result<Vec<Keyhash>, Refused> {
        let courier = match self.courier() {
            Ok(c) => c,
            Err(_) if msgs.is_empty() => return Ok(Vec::new()),
            Err(_) => {
                return Err(Refused::new(format!(
                    "no serving node is attached and {} message(s) need one",
                    msgs.len()
                )));
            }
        };
        let carried = self.rt().block_on(async move { courier.carry(msgs).await });
        if !carried.left.is_empty() {
            return Err(Refused::new(format!(
                "no path carried {} of the messages: unsent",
                carried.left.len()
            )));
        }
        Ok(unreached_recipients(&carried.refused))
    }

    /// Carry a ceremony conversation step, noting every witness, nominee, or
    /// verifier leg that could not be carried — whether a serving node
    /// refused it (`carried.refused`) or no network path existed while
    /// detached (`carried.left`, design §7.1).
    ///
    /// **Why both `carried.refused` and `carried.left` are non-fatal here
    /// [bench, 2026-11-30]:** In a nodeless sequence where A met B on LAN
    /// (opening a direct QUIC link) and then met C nodeless, A nominated B as
    /// a witness and B entered `everyone()` on C. Because C had no serving
    /// node and no direct path to B, C's `converse_gathered` emitted
    /// `Msg::NodeKeyRequest([B])` alongside the BLE carriage to A. The
    /// detached courier returned that request in `carried.left` rather than
    /// `carried.refused`. `carry_noting` treated `carried.left` as fatal,
    /// aborting C *after* BLE had already delivered C's responses to A and
    /// leaving A stranded in `REVIEW` with B's signature.
    ///
    /// Invariant: a ceremony's counterparty leg travels over the local bearer
    /// (`carriages()`); any unsent third-party leg in `msgs` means that
    /// witness/nominee will not hear from this device, never that the
    /// ceremony between the two parties present should abort. Non-ceremony
    /// acts (`propose_transfer`, `answer_transfer`) remain on [`carry_noting`]
    /// so an unsent transfer still refuses explicitly.
    pub(crate) fn carry_ceremony(&self, msgs: Vec<rhtn_client::ceremony::Msg>) -> Vec<Keyhash> {
        if msgs.is_empty() {
            return Vec::new();
        }
        let Ok(courier) = self.courier() else {
            return unreached_recipients(&msgs);
        };
        let carried = self.rt().block_on(async move { courier.carry(msgs).await });
        let mut unreached = unreached_recipients(&carried.refused);
        unreached.extend(unreached_recipients(&carried.left));
        unreached.sort_unstable();
        unreached.dedup();
        unreached
    }

    pub(crate) fn maintain(&self, handle: &Handle) -> Result<(), Refused> {
        let courier = self.attached_courier()?;
        self.rt().block_on(async move {
            let msgs = handle.with(|c| c.maintain()).await;
            courier.carry(msgs).await;
        });
        Ok(())
    }

    /// **A refusal is an answer, and reaches the caller as one.**  The
    /// serving node says whether it took a submission (`wire-format.md`
    /// §7.10), and reporting success for a message it declined would have
    /// an application believe work was done that was not
    /// (`light-client-requirements.md` §9).
    pub(crate) fn send(&self, to: Keyhash, kind: u64, bytes: Vec<u8>) -> Result<(), Refused> {
        let courier = self.courier()?;
        let carried = self
            .rt()
            .block_on(async move { courier.send(to, kind, bytes).await })
            .map_err(Refused::new)?;
        if !carried.refused.is_empty() {
            return Err(Refused::new(
                "the serving node would not take the message: it is unsent",
            ));
        }
        if !carried.left.is_empty() {
            return Err(Refused::new("no path carried the message: it is unsent"));
        }
        Ok(())
    }

    /// Pin an identity met at first contact (design §12.3), so a session
    /// to it can be authenticated from here on.
    pub(crate) fn pin_identity(&self, id: &rhtn_crypto::Identity) {
        self.cfg.pins.pin_identity(id);
    }

    pub(crate) fn wake(&self, endpoint: Option<Wake>) -> Result<(), Refused> {
        let courier = self.attached_courier()?;
        let me = courier.me();
        let ep = match endpoint {
            Some(mut w) => {
                let signing_key = <[u8; 32]>::try_from(w.signing_key.as_slice()).map_err(|_| {
                    Refused::new("the signing key is 32 bytes, a P-256 scalar (design §14.1.5)")
                });
                // **this copy is wiped either way** (the new-key-path walk,
                // 2026-11-06): the shell handed a secret across the seam, so
                // the one buffer this side owns does not outlive the call,
                // refusal included. **What the shell's own array holds is
                // the shell's to wipe** — a JVM `ByteArray` is not Rust's
                // to zero, which is a limit of the boundary and is said
                // rather than papered over.
                use zeroize::Zeroize;
                w.signing_key.zeroize();
                Some(WakeEndpoint {
                    url: w.url,
                    key: w.key,
                    signing_key: signing_key?,
                    lapses_at: w.lapses_at,
                })
            }
            None => None,
        };
        // every node held is told where to ring: each may have mail for
        // this device
        let took = self.rt().block_on(async move {
            let mut took = false;
            for s in courier.servings() {
                took |= s.wake(me, ep.clone()).await;
            }
            took
        });
        if took {
            Ok(())
        } else {
            Err(Refused::new("the serving node did not take the endpoint"))
        }
    }

    pub(crate) fn next_event(&self, timeout_ms: u64) -> Option<Event> {
        let mut rx = self.events.lock().unwrap();
        self.rt().block_on(async {
            tokio::time::timeout(Duration::from_millis(timeout_ms), rx.recv())
                .await
                .ok()
                .flatten()
        })
    }

    /// The closure the dialler calls for every hop of a descent: the
    /// client files it as a contact.
    fn handle_for_hops(&self, handle: Handle) -> rhtn_adaptors::beyond::Noting {
        Arc::new(move |node, material, endpoints| {
            handle.with_blocking(move |c| c.note_hop(node, material, endpoints));
        })
    }

    /// What to run after every inbound dispatch: the state written.
    pub(crate) fn persist_with(&self, after: Arc<dyn Fn() + Send + Sync>) {
        *self.persist.lock().unwrap() = Some(after.clone());
        if let Some(c) = self.courier.lock().unwrap().clone() {
            c.write_after_arrivals(after);
        }
    }

    /// Routine maintenance on the kernel's own clock, while the process
    /// runs and a session is held: what [`crate::client::Participant::maintain`]
    /// does when a shell calls it, done every `every` without one.  `after`
    /// runs when a round carried anything, so the state that changed is
    /// written.
    pub(crate) fn schedule_maintenance(
        &self,
        handle: Handle,
        every: Duration,
        after: Arc<dyn Fn() + Send + Sync>,
    ) {
        let slot = self.courier.clone();
        let attachments = self.attachments.clone();
        self.rt().spawn(async move {
            let mut tick = tokio::time::interval(every);
            tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
            tick.tick().await;
            loop {
                tick.tick().await;
                if attachments.lock().unwrap().is_empty() {
                    continue;
                }
                let courier = slot.lock().unwrap().clone();
                let Some(courier) = courier else {
                    continue;
                };
                let msgs = handle.with(|c| c.maintain()).await;
                if msgs.is_empty() {
                    continue;
                }
                courier.carry(msgs).await;
                after();
            }
        });
    }
}

/// The cached siblings in order (`wire-format.md` §8.2), each at the
/// endpoints its reference carried and any the address book holds: the
/// first that attaches, or why the last did not.
async fn try_siblings(
    cfg: &ClientConfig,
    ep: &quinn::Endpoint,
) -> Result<(Keyhash, Session), String> {
    let siblings = cfg.sibling_cache.lock().unwrap().clone();
    let mut last = "no cached siblings".to_string();
    for s in siblings {
        if let Some(km) = &s.key_material {
            let _ = cfg.pins.pin(s.keyhash, km);
        }
        let mut addrs = cfg
            .addresses
            .lock()
            .unwrap()
            .get(&s.keyhash)
            .cloned()
            .unwrap_or_default();
        for p in &s.endpoints {
            let a = p.socket();
            if !addrs.contains(&a) {
                addrs.push(a);
            }
        }
        match attach_any(cfg, ep, s.keyhash, &addrs, false).await {
            AttachOutcome::Attached(sess) => return Ok((s.keyhash, sess)),
            AttachOutcome::Refused => last = format!("{} refused", hex4(&s.keyhash)),
            AttachOutcome::Unbound(why) => last = format!("{}: {why}", hex4(&s.keyhash)),
            AttachOutcome::EndpointFailure(e) => last = format!("{}: {e}", hex4(&s.keyhash)),
        }
    }
    Err(last)
}

/// **Siblings first, then the node above** (design §14.1.2) [author,
/// 2026-11-17]: the cached siblings in order, and where none attaches the
/// serving node's own serving node, which the client finds in its own
/// horizon because nobody can be asked while `home` is dark. The first that
/// attaches, or why the last did not.
async fn try_failover(
    cfg: &ClientConfig,
    ep: &quinn::Endpoint,
    handle: &Handle,
    home: Keyhash,
) -> Result<(Keyhash, Session), String> {
    let siblings = match try_siblings(cfg, ep).await {
        Ok(landed) => return Ok(landed),
        Err(last) => last,
    };
    let Some(rhtn_client::horizon::Upstream::Known {
        node: above,
        endpoints: points,
        key_material: material,
    }) = handle.with(move |c| c.node_above(&home)).await
    else {
        return Err(format!("{siblings}; no node above"));
    };
    if let Some(km) = &material {
        let _ = cfg.pins.pin(above, km);
    }
    let mut addrs = cfg
        .addresses
        .lock()
        .unwrap()
        .get(&above)
        .cloned()
        .unwrap_or_default();
    for p in points
        .iter()
        .filter_map(|p| rhtn_transport::session::NetworkPoint::decode_bytes(p).ok())
    {
        let a = p.socket();
        if !addrs.contains(&a) {
            addrs.push(a);
        }
    }
    tracing::info!(target: "pay", above = %hex4(&above), "pay.failover.above");
    match attach_any(cfg, ep, above, &addrs, false).await {
        AttachOutcome::Attached(sess) => Ok((above, sess)),
        AttachOutcome::Refused => Err(format!("{siblings}; {} refused", hex4(&above))),
        AttachOutcome::Unbound(why) => Err(format!("{siblings}; {}: {why}", hex4(&above))),
        AttachOutcome::EndpointFailure(e) => Err(format!("{siblings}; {}: {e}", hex4(&above))),
    }
}

/// A session's two readers: deliveries, and the control frames beyond the
/// session's own.
type Readers = (
    UnboundedReceiver<Vec<u8>>,
    UnboundedReceiver<(u64, Vec<u8>)>,
);

/// The address of the interface the host routes to `remote` by: a socket
/// connected there and asked what it was bound on, which is how a client
/// learns its own address without enumerating interfaces.  The
/// unspecified address where the probe fails.
/// One round of [`Net::contact_peers`], as a task or a call runs it.
async fn contact_round(
    courier: Arc<Courier>,
    handle: Handle,
    peers: Vec<Keyhash>,
    hints: BTreeMap<Keyhash, Vec<u8>>,
) -> Vec<Contacted> {
    let mut out = Vec::with_capacity(peers.len());
    for peer in peers {
        let how = if courier.direct.reachable().holds(&peer) {
            "held"
        } else if let Some(h) = hints.get(&peer) {
            if courier.open_offered(peer, h).await {
                // where this side answers now, back over the path just
                // opened: the peer's kept candidates for this device are
                // then the current ones
                courier.offer(peer).await;
                "dialled"
            } else {
                "unreached"
            }
        } else {
            "no hint"
        };
        let held = courier.direct.reachable().holds(&peer);
        tracing::info!(target: "peer", peer = %hex4(&peer), how, held, "peer.contact");
        // **what peers exchange on contact** (design §6.3): the locator
        // and the request for what the peer holds on whatever path there
        // is — the relay where none is direct, which is also where a
        // peer that lost its address, or its storage, is reached at all
        // — and the deposit on a held path alone
        {
            let owed = handle
                .with(move |c| {
                    c.greet_peer(peer, held);
                    c.outbox()
                })
                .await;
            if !owed.is_empty() {
                let n = owed.len();
                let carried = courier.carry(owed).await;
                // what did not go is said, not swallowed: the deposit is
                // the one message here that can be too large for a path
                tracing::info!(
                    target: "peer",
                    peer = %hex4(&peer),
                    sent = n - carried.refused.len() - carried.left.len(),
                    refused = carried.refused.len(),
                    left = carried.left.len(),
                    "peer.carry"
                );
            }
        }
        out.push(Contacted { peer, held, how });
    }
    out
}

fn interface_toward(remote: SocketAddr) -> std::net::IpAddr {
    let any: SocketAddr = if remote.is_ipv4() {
        "0.0.0.0:0".parse().unwrap()
    } else {
        "[::]:0".parse().unwrap()
    };
    std::net::UdpSocket::bind(any)
        .and_then(|s| s.connect(remote).and_then(|_| s.local_addr()))
        .map(|a| a.ip())
        .unwrap_or(any.ip())
}

/// The two readers, taken before the session is shared.
fn take_readers(session: &mut Session) -> Readers {
    let (_, spare) = tokio::sync::mpsc::unbounded_channel();
    let deliveries = std::mem::replace(&mut session.deliveries, spare);
    let (_, spare) = tokio::sync::mpsc::unbounded_channel();
    let frames = std::mem::replace(&mut session.frames, spare);
    (deliveries, frames)
}

/// What the courier hands up, on the one event stream.
async fn forward(mut from: UnboundedReceiver<(Keyhash, Dispatched)>, to: UnboundedSender<Event>) {
    while let Some((k, d)) = from.recv().await {
        if let Some(e) = event_of(k, d) {
            let _ = to.send(e);
        }
    }
}

/// Watch a session for the three missed intervals that judge its peer
/// unreachable (`wire-format.md` §8.2), then try the cached siblings in
/// order, inside the kernel and with nothing asked of the shell but to
/// read the status.  A sibling that answers becomes the session; none
/// answering leaves the kernel with no session and says so.
#[allow(clippy::too_many_arguments)]
async fn watch(
    session: Arc<Session>,
    peer: Keyhash,
    cfg: ClientConfig,
    ep: quinn::Endpoint,
    handle: Handle,
    current: Current,
    status: Arc<Mutex<Status>>,
    events: UnboundedSender<Event>,
    courier: Arc<Courier>,
    serving: Arc<AttachedNode>,
    attachments: Arc<Mutex<Vec<(Keyhash, Attachment)>>>,
) {
    // **one watch per attachment** [restructure step 3, 2026-11-14]: its
    // own status told and raised as an event, its own failover to a
    // sibling and its own retry chain (`light-client-requirements.md`
    // §4.1), and the attachment re-keyed by the node it lands on
    let mut session = session;
    let home = peer;
    let mut peer = peer;
    loop {
        loop {
            if *session.reach.lock().unwrap() == Reachability::Unreachable {
                break;
            }
            // the slot holds another session, or none: this one was
            // detached or replaced, and the watch is over
            let same = current
                .lock()
                .unwrap()
                .as_ref()
                .is_some_and(|c| Arc::ptr_eq(c, &session));
            if !same {
                return;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        let tell = |s: Status| {
            *status.lock().unwrap() = s.clone();
            let _ = events.send(Event::Connection(s));
        };
        tell(Status::Reconnecting { from: peer });
        session.conn.close(quinn::VarInt::from_u32(0), b"failover");
        *current.lock().unwrap() = None;
        let landed = try_failover(&cfg, &ep, &handle, home).await;
        let (to, mut sess) = match landed {
            Ok(l) => l,
            Err(last) => {
                tell(Status::Lost {
                    from: peer,
                    reason: last,
                });
                // **attach again after a loss, without the person's hand**:
                // the home node at the address agreed, then any sibling,
                // seconds growing to minutes, then steady
                let mut attempt = 0usize;
                loop {
                    let wait = REATTACH_AFTER_S[attempt.min(REATTACH_AFTER_S.len() - 1)];
                    tokio::time::sleep(Duration::from_secs(wait)).await;
                    attempt += 1;
                    if current.lock().unwrap().is_some() {
                        return;
                    }
                    let addrs = cfg
                        .addresses
                        .lock()
                        .unwrap()
                        .get(&home)
                        .cloned()
                        .unwrap_or_default();
                    if !addrs.is_empty()
                        && let AttachOutcome::Attached(s) =
                            attach_any(&cfg, &ep, home, &addrs, false).await
                    {
                        tracing::info!(target: "pay", attempt, "pay.reattach.landed");
                        break (home, s);
                    }
                    if let Ok(l) = try_failover(&cfg, &ep, &handle, home).await {
                        tracing::info!(target: "pay", attempt, "pay.reattach.landed");
                        break l;
                    }
                    tracing::info!(target: "pay", attempt, wait, "pay.reattach.missed");
                }
            }
        };
        let (deliveries, frames) = take_readers(&mut sess);
        reopen_sealed(&handle, to, &sess).await;
        let mode = sess.ack.mode;
        let ack_delegation = sess.ack.delegation.clone();
        let sess = Arc::new(sess);
        *current.lock().unwrap() = Some(sess.clone());
        serving.moved_to(to);
        let from = peer;
        handle
            .with(move |c| {
                if let Some(raw) = ack_delegation {
                    let known = c.known.clone();
                    c.horizon.ingest_serving_delegation(&to, &raw, &known[..]);
                }
                c.moved_tab(from, to);
            })
            .await;
        if from != to {
            let mut all = attachments.lock().unwrap();
            if let Some(i) = all.iter().position(|(k, _)| *k == from) {
                all[i].0 = to;
            }
        }
        tokio::spawn(attached::follow(
            handle.clone(),
            to,
            courier.clone(),
            frames,
        ));
        tokio::spawn(attached::collect(to, courier.inbound_via(to), deliveries));
        tell(Status::Attached {
            serving: to,
            primary: mode == 0,
        });
        session = sess;
        peer = to;
    }
}

/// **Reopen what the node says is sealed and closed** (`wire-format.md`
/// §8.2 field 8, control frame 8) [author, 2026-11-22]: a node tells its own
/// operator alone which of its packages' storage is closed, and this
/// client answers each with the package's key, derived from the signing
/// seed and the resource, **on this session**: its handshake pinned the
/// node's key under the operator's own delegation at the address their
/// records name, so an image run anywhere else is never given one, and
/// nothing of it crosses the network in the clear. Every attach and every
/// reattach asks, which is every new network connection.
async fn reopen_sealed(handle: &Handle, node: Keyhash, session: &Session) {
    if session.ack.closed.is_empty() {
        return;
    }
    let closed = session.ack.closed.clone();
    let keys = handle
        .with(move |c| match c.signer() {
            Ok(id) => closed
                .iter()
                .map(|r| (*r, id.package_seal_key(r)))
                .collect::<Vec<_>>(),
            Err(_) => Vec::new(),
        })
        .await;
    if keys.is_empty() {
        tracing::info!(target: "attach", node = %rhtn_client::diag::id8(&node), why = "this device holds no seed", "attach.reopen_skipped");
    }
    for (resource, key) in keys {
        let sent = session.send_control(
            rhtn_transport::session::REOPEN,
            &rhtn_transport::session::reopen_body(&resource, &key),
        );
        tracing::info!(
            target: "attach",
            node = %rhtn_client::diag::id8(&node),
            resource = %rhtn_client::diag::id8(&resource),
            sent,
            "attach.reopened"
        );
    }
}

fn hex4(k: &Keyhash) -> String {
    k[..4].iter().map(|b| format!("{b:02x}")).collect()
}

fn event_of(from: Keyhash, d: Dispatched) -> Option<Event> {
    let from = id_of(&from);
    match d {
        Dispatched::Application { kind, bytes } => Some(Event::Payload { from, kind, bytes }),
        Dispatched::Unverified {
            sender,
            alias,
            kind,
            bytes,
        } => Some(Event::Unverified {
            from: id_of(&sender),
            alias,
            kind,
            bytes,
        }),
        Dispatched::Peer(what) => Some(Event::Peer { from, what }),
        // the kernel's own exchange: what waits on the person is held
        // there and read through `transfers_awaiting` when the lines
        // change, and what follows an agreement runs there
        Dispatched::Transfer(_) => None,
        Dispatched::ResponseCopy(Ok(q)) => Some(Event::ResponseCopy {
            from,
            query: Some(q.to_vec()),
            refused: None,
        }),
        Dispatched::ResponseCopy(Err(why)) => Some(Event::ResponseCopy {
            from,
            query: None,
            refused: Some(why),
        }),
        Dispatched::Late(Ok(txid)) => Some(Event::Late {
            from,
            record: Some(txid.to_vec()),
            refused: None,
        }),
        Dispatched::Late(Err(why)) => Some(Event::Late {
            from,
            record: None,
            refused: Some(why),
        }),
        // handled inside the adaptors and never the shell's; an archive
        // fetch is the kernel answering and evaluating for itself
        // (`light-client-requirements.md` §2), and its result reaches the
        // shell as the standing it changes rather than as an event
        Dispatched::Response(Ok((q, v))) => Some(Event::Answered {
            from,
            query: Some(id_of(&q)),
            answer: Some(crate::types::Answer::of(v)),
            refused: None,
        }),
        Dispatched::Response(Err(why)) => Some(Event::Answered {
            from,
            query: None,
            answer: None,
            refused: Some(why),
        }),
        Dispatched::Conversation(c) => Some(Event::Conversed {
            from,
            step: Conversation::of(&c),
            record: match &c {
                rhtn_client::sequence::Conversed::Finalized { txid } => Some(id_of(txid)),
                _ => None,
            },
            what: c.to_string(),
        }),
        // answered by the kernel on the path it came, or waiting on a grant
        Dispatched::Query { .. }
        | Dispatched::Grant(_)
        | Dispatched::Candidates(_)
        | Dispatched::Served { .. }
        | Dispatched::Fetched(_) => None,
    }
}

impl Drop for Net {
    fn drop(&mut self) {
        self.beyonder.close();
        if let Some(rt) = self.rt.take() {
            // what is in flight is abandoned, which is what releasing a
            // client means; nothing here waits
            rt.shutdown_background();
        }
    }
}

/// So a caller need not name `Keyhash` to build a pin set.
pub(crate) fn pins_for(known: &[rhtn_crypto::Identity]) -> Pins {
    let p = Pins::new();
    for k in known {
        p.pin_identity(k);
    }
    p
}

/// Recipients named by unsent or refused ceremony messages (`Msg::Payload`,
/// `Msg::Sealed`, and `Msg::NodeKeyRequest`), sorted and deduplicated.
fn unreached_recipients(msgs: &[rhtn_client::ceremony::Msg]) -> Vec<Keyhash> {
    use rhtn_client::ceremony::Msg;
    let mut out = Vec::new();
    for m in msgs {
        match m {
            Msg::Payload { to, .. } | Msg::Sealed { to, .. } => out.push(*to),
            Msg::NodeKeyRequest(recipients) => out.extend_from_slice(recipients),
            _ => {}
        }
    }
    out.sort_unstable();
    out.dedup();
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use rhtn_client::ceremony::Msg;

    #[test]
    fn unreached_recipients_collects_payload_sealed_and_node_key_requests() {
        let a = [0x11u8; 32];
        let b = [0x22u8; 32];
        let c = [0x33u8; 32];
        let msgs = vec![
            Msg::NodeKeyRequest(vec![c, a]),
            Msg::Payload {
                to: b,
                bytes: vec![1, 2],
            },
            Msg::Sealed {
                to: a,
                sealed: vec![3],
                plain: vec![4],
            },
            Msg::Record(vec![5]),
        ];
        assert_eq!(unreached_recipients(&msgs), vec![a, b, c]);
    }
}
