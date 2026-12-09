//! The node's decisions bound to live sessions.  A [`LiveNode`] owns a
//! transport node, a [`NodeView`], and the currency and anchor state, and
//! installs the hooks that carry stream-0 topology frames and request
//! streams into the decision layer and the decision layer's frames back
//! out on the sessions the node holds.
//!
//! Adjacency here is what `wire-format.md` §10.1.1 says it is: the sessions
//! the node has anyway — the ones attached to it, and the ones it holds
//! upstream to its own patron or serving node.

use crate::currency::{CurrencyRequest, CurrencyState};
use crate::propagation::decode_push;
use crate::resolution::{
    AnchorTable, ClientResolution, NetworkPoint, REQUEST_RESOLVE, Resolution, ResolveReply,
    ResolveRequest, Step,
};
use crate::store::{Decision, KIND_ENDPOINT_RECORD, KIND_TRANSACTION};
use crate::view::NodeView;
use crate::{Adjacency, Keyhash};
use rhtn_archive::record::Record;
use rhtn_archive::topology::Supersession;
use rhtn_codec::schema::Family;
use rhtn_crypto::Identity;
use rhtn_transport::session::{
    AttachOutcome, ClientConfig, ControlHandler, Node, NodeConfig, RequestHandler, Session,
    fresh_attach,
};
use rhtn_transport::tls;
use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::mpsc;

/// A session this node holds upstream: where its control frames go, and
/// the connection its request streams open on.
struct UpstreamSession {
    outbound: mpsc::UnboundedSender<(u64, Vec<u8>)>,
    conn: quinn::Connection,
}

/// A handle into each session this node holds upstream, by peer.
type Upstream = Arc<Mutex<HashMap<Keyhash, UpstreamSession>>>;

/// The topology store as what the transport binds by: one delegation per
/// keyhash, the newest (`wire-format.md` §10.1.1).
struct HeldInStore(Arc<Mutex<NodeView>>);

impl rhtn_transport::bind::Held for HeldInStore {
    fn delegation(&self, keyhash: &[u8; 32]) -> Option<rhtn_crypto::verify::Delegation> {
        self.0.lock().unwrap().store.delegation(keyhash).cloned()
    }
    fn by_key(&self, key: &[u8; 32]) -> Option<rhtn_crypto::verify::Delegation> {
        self.0.lock().unwrap().store.delegation_by_key(key).cloned()
    }
}

/// Where the reply to a request this node sent goes: the peer that
/// answered, the request type, and the reply body.
pub type ReplyHandler = Arc<dyn Fn(Keyhash, u64, Vec<u8>) + Send + Sync>;

/// Send one request on `conn` and hand the reply to `hook`, off the caller's
/// thread.  No reply, or no hook, and the request concludes nothing.
fn request_and_reply(
    conn: quinn::Connection,
    peer: Keyhash,
    request_type: u64,
    body: &[u8],
    hook: Arc<Mutex<Option<ReplyHandler>>>,
) {
    let body = body.to_vec();
    tokio::spawn(async move {
        if let Ok(reply) = rhtn_transport::session::request_on(&conn, request_type, &body).await {
            let hook = hook.lock().unwrap().clone();
            if let Some(h) = hook {
                h(peer, request_type, reply);
            }
        }
    });
}

/// The frames a node can send: into an attached session, or up a session
/// it holds as a client; and the requests it can make, on the sessions it
/// holds as a client alone.
#[derive(Clone)]
pub struct LiveAdjacency {
    node: Arc<Mutex<Option<Arc<Node>>>>,
    upstream: Upstream,
    on_reply: Arc<Mutex<Option<ReplyHandler>>>,
}

impl Adjacency for LiveAdjacency {
    fn peers(&self) -> Vec<Keyhash> {
        let mut out: Vec<Keyhash> = self
            .node
            .lock()
            .unwrap()
            .as_ref()
            .map(|n| n.sessions())
            .unwrap_or_default();
        out.extend(self.upstream.lock().unwrap().keys().copied());
        out
    }
    fn send(&self, peer: &Keyhash, frame_type: u64, body: &[u8]) {
        if let Some(u) = self.upstream.lock().unwrap().get(peer) {
            let _ = u.outbound.send((frame_type, body.to_vec()));
            return;
        }
        if let Some(n) = self.node.lock().unwrap().as_ref() {
            n.send_control(peer, frame_type, body);
        }
    }
    /// A request goes up a session this node holds as the client.  A
    /// session it serves carries none: a light client answers no request
    /// stream, so a party attached below cannot be asked [author,
    /// 2026-09-11].
    fn request(&self, peer: &Keyhash, request_type: u64, body: &[u8]) -> bool {
        let Some(conn) = self
            .upstream
            .lock()
            .unwrap()
            .get(peer)
            .map(|u| u.conn.clone())
        else {
            return false;
        };
        request_and_reply(conn, *peer, request_type, body, self.on_reply.clone());
        true
    }
}

/// Carry a supersession the view has just stored into the serving state
/// (`infra-client-requirements.md` §2, design §12.6.5): a validated rotation
/// or reissue ends the old credential's sessions and queue at the transport
/// as it does in the table.  Anything but a verified transaction of those
/// two kinds carries nothing.
/// **A `TopologyPush` from `peer`, on a session either side dialled**:
/// the key material it carries learned first, then the storage decision,
/// then whatever was held for it.  One path for a peer that dialled this
/// node and for the node above on the session this node dialled, so the
/// two cannot learn differently.
///
/// **Key material before anything is verified** [author, 2026-11-03],
/// because verification is what wants it: a record is `Unverifiable`
/// until every signer's identity is known, and a subnet's records are
/// signed by the members they introduce.
///
/// **From a node in this node's horizon** [author, 2026-11-18: "All
/// identities within the trust horizon are trusted"]: its operator on
/// another device (§4.4) above all, and a patron relaying a sibling's
/// member, who fails over here. The sender is the one the session
/// proved. **Pinned at once from the operator, and from anyone else once
/// the record is stored** — the condition every held record is pinned
/// under at start. **And only what certifies itself** —
/// `Record::carried_identity` accepts the material only where it hashes
/// to the keyhash the record names, so a record introduces an identity
/// under its own hash and under no other.  Whether it was stored.
fn take_push(
    view: &mut NodeView,
    ids: &mut Vec<Identity>,
    pins: &rhtn_transport::tls::Pins,
    a: &dyn crate::Adjacency,
    slot: &Arc<Mutex<Option<Arc<Node>>>>,
    peer: &Keyhash,
    body: &[u8],
) -> bool {
    let own = *peer == view.me();
    let in_horizon =
        own || view.attached.contains(peer) || view.table.distance(&view.me(), peer, 2).is_some();
    let carried = in_horizon
        .then(|| decode_push(body).ok())
        .flatten()
        .filter(|(kind, _)| *kind == KIND_TRANSACTION)
        .and_then(|(_, object)| {
            rhtn_archive::record::Record::parse(&object)
                .ok()
                .and_then(|r| r.carried_identity())
        });
    let learned = match carried {
        Some(id) if !ids.iter().any(|k| k.keyhash == id.keyhash) => {
            tracing::debug!(
                target: "node",
                who8 = %crate::diag::id8(&id.keyhash),
                "node.learned"
            );
            // **and pinned**: a member a record introduces may attach
            // from now on (`infra-client-requirements.md` §1) — learned
            // into the verifying set alone, a node refused an invited
            // member Unbound [bench, 2026-11-12]
            if own {
                pins.pin_identity(&id);
            }
            ids.push(id.clone());
            Some(id)
        }
        _ => None,
    };
    let stored = view.receive_push(a, peer, body, &*ids) == Decision::Stored;
    if stored && let Ok((kind, object)) = decode_push(body) {
        carry_supersession(slot, ids, kind, &object);
    }
    // **what was held for this may now be ready** [2026-11-03]: an
    // object's arrival is the only thing that makes a prerequisite come
    // good, and before this nothing in a running node drained the held
    // set at all (`Propagation::settle`). A key learned counts as an
    // arrival too: it is exactly what a held object was waiting for.
    if stored || learned.is_some() {
        view.settle(a, &*ids);
    }
    if !own
        && let Some(id) = learned
        && view
            .store
            .introduced()
            .iter()
            .any(|k| k.keyhash == id.keyhash)
    {
        pins.pin_identity(&id);
    }
    stored
}

fn carry_supersession(
    node: &Arc<Mutex<Option<Arc<Node>>>>,
    ids: &[Identity],
    kind: u64,
    object: &[u8],
) {
    if kind != KIND_TRANSACTION {
        return;
    }
    let Ok(rec) = Record::parse(object) else {
        return;
    };
    let Ok(sup) = Supersession::from_record(&rec, ids) else {
        return;
    };
    if let Some(n) = node.lock().unwrap().as_ref() {
        n.supersede(sup);
    }
}

/// A light client's one session, as an adjacency: control frames on stream
/// 0, requests on fresh bidirectional streams of the same connection, and
/// the replies back through `on_reply`.
pub struct SessionAdjacency {
    /// The peer this adjacency speaks to.
    pub peer: Keyhash,
    /// Frames to send it, by type and body.
    pub outbound: mpsc::UnboundedSender<(u64, Vec<u8>)>,
    /// The connection, where one is still up.
    pub conn: Option<quinn::Connection>,
    /// Where a reply to a request stream is delivered.
    pub on_reply: Arc<Mutex<Option<ReplyHandler>>>,
}

impl Adjacency for SessionAdjacency {
    fn peers(&self) -> Vec<Keyhash> {
        vec![self.peer]
    }
    fn send(&self, peer: &Keyhash, frame_type: u64, body: &[u8]) {
        if *peer == self.peer {
            let _ = self.outbound.send((frame_type, body.to_vec()));
        }
    }
    fn request(&self, peer: &Keyhash, request_type: u64, body: &[u8]) -> bool {
        let Some(conn) = self.conn.clone().filter(|_| *peer == self.peer) else {
            return false;
        };
        request_and_reply(conn, *peer, request_type, body, self.on_reply.clone());
        true
    }
}

/// The reply path into a view: a currency reply settles the ask it answers,
/// a resolve reply steps the repair it answers.
fn reply_handler(
    view: Arc<Mutex<NodeView>>,
    ids: Arc<Mutex<Vec<Identity>>>,
    adj: Arc<dyn Adjacency + Send + Sync>,
) -> ReplyHandler {
    Arc::new(move |_peer, request_type, bytes| {
        let mut v = view.lock().unwrap();
        let i = ids.lock().unwrap();
        match request_type {
            crate::resolution::REQUEST_CURRENCY => {
                v.take_currency_reply(&*adj, &*i, &bytes);
            }
            REQUEST_RESOLVE => {
                v.take_resolve_reply(&*adj, &bytes);
            }
            _ => {}
        }
    })
}

/// Requests per requester per window (`wire-format.md` §7.1: rate-limit
/// per requester as with any other query).  Over the limit a request
/// stream fails; the values are the operator's.
pub struct RateLimit {
    /// How many are allowed in a window.
    pub per_window: u32,
    /// How long the window is.
    pub window: Duration,
    buckets: Mutex<HashMap<Keyhash, (tokio::time::Instant, u32)>>,
}

impl RateLimit {
    /// A limit of `per_window` per `window`.
    pub fn new(per_window: u32, window: Duration) -> Self {
        RateLimit {
            per_window,
            window,
            buckets: Mutex::new(HashMap::new()),
        }
    }

    /// Whether one more request from `peer` is within its allowance now.
    pub fn allow(&self, peer: &Keyhash) -> bool {
        let now = tokio::time::Instant::now();
        let mut b = self.buckets.lock().unwrap();
        let e = b.entry(*peer).or_insert((now, 0));
        if now.duration_since(e.0) >= self.window {
            *e = (now, 0);
        }
        if e.1 >= self.per_window {
            return false;
        }
        e.1 += 1;
        true
    }
}

/// A running node: transport, view, and the state the request handlers
/// read.
/// Payload that arrived on the direct path, with the peer it came from.
pub type DirectInbox = mpsc::UnboundedReceiver<(Keyhash, Vec<u8>)>;

/// A verifier this process hosts: a node that is a participant answering
/// for its own key, or a light client beside its serving node.  Given the
/// authenticated requester and a type-4 body, the signed response for the
/// stream, or nothing, which fails the stream (`wire-format.md` §9.2).
pub type LocalVerifier = Arc<
    dyn Fn(
            Keyhash,
            Vec<u8>,
        ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Option<Vec<u8>>> + Send>>
        + Send
        + Sync,
>;

/// The state of the direct path to one peer (design §14.1.1): held, or
/// failed and not retried until the next path opening.
pub enum DirectState {
    /// A direct connection is held.
    Connected(quinn::Connection),
    /// The direct path failed at this instant, and is not retried until the
    /// next path opening.
    Failed(std::time::Instant),
}

/// Where live payload went.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LiveDelivery {
    /// Over the direct path.
    Direct,
    /// Through the serving nodes.
    Relayed,
}

/// A node running on a real endpoint: everything it holds, and the socket
/// it holds it behind.
pub struct LiveNode {
    /// The session layer's node.
    pub node: Arc<Node>,
    /// Its own view of the topology.
    pub view: Arc<Mutex<NodeView>>,
    /// Its currency attestations and their ladder.
    pub currency: Arc<Mutex<CurrencyState>>,
    /// Its anchor table.
    pub anchors: Arc<Mutex<AnchorTable>>,
    /// The identities it has pinned.
    pub ids: Arc<Mutex<Vec<Identity>>>,
    /// The sessions it can reach peers on.
    pub adjacency: LiveAdjacency,
    /// The QUIC endpoint it listens on.
    pub endpoint: quinn::Endpoint,
    /// The address that endpoint is bound to.
    pub addr: SocketAddr,
    /// The endpoint this node dials out on: upstream attaches, and the hops
    /// of a resolution it runs for a client.
    pub client_ep: quinn::Endpoint,
    /// How long one dial may take on a proxied resolution.
    pub dial_timeout: Duration,
    /// What it will accept per requester per window.
    pub limits: Arc<RateLimit>,
    /// The socket this node serves and dials on: QUIC, STUN answered for
    /// the clients it serves, and STUN asked of its own serving node.
    pub traversal: Arc<rhtn_transport::traversal::TraversalSocket>,
    /// Where this node's serving node is, once attached: the STUN server
    /// its candidates are gathered against.
    pub upstream_addr: Mutex<Option<SocketAddr>>,
    /// The direct path per peer.
    direct: Mutex<HashMap<Keyhash, DirectState>>,
    /// Payload that arrived on the direct path, for the caller to take.
    direct_deliveries: Mutex<Option<DirectInbox>>,
    /// The verifiers this process hosts, answering request type 4 for the
    /// key a query names; none installed, and such a request fails the
    /// stream.
    pub verifier: Arc<Mutex<Option<LocalVerifier>>>,
}

/// **A node stopped gives back what it held**: its session layer's own
/// handlers reach it through the slot its adjacency shares, so without this
/// the node kept itself alive, and with it the socket it served on, for as
/// long as the process ran.  Emptying the slot breaks that cycle, and
/// closing the two endpoints ends the tasks serving them.
impl Drop for LiveNode {
    fn drop(&mut self) {
        if let Ok(mut held) = self.adjacency.node.lock() {
            held.take();
        }
        self.endpoint.close(0u32.into(), b"stopped");
        self.client_ep.close(0u32.into(), b"stopped");
    }
}

impl LiveNode {
    /// Start a node on loopback.  The hooks are installed on `cfg` before
    /// the transport node is built, so the first session already carries.
    pub fn start(
        cfg: NodeConfig,
        view: NodeView,
        ids: Vec<Identity>,
        anchors: AnchorTable,
    ) -> Arc<LiveNode> {
        Self::start_with(
            cfg,
            view,
            ids,
            anchors,
            RateLimit::new(120, Duration::from_secs(60)),
        )
    }

    /// `start`, with the request allowance the operator chose.
    pub fn start_with(
        mut cfg: NodeConfig,
        mut view: NodeView,
        ids: Vec<Identity>,
        anchors: AnchorTable,
        limits: RateLimit,
    ) -> Arc<LiveNode> {
        let limits = Arc::new(limits);
        // one clock for the node: the configuration's, read by every
        // decision the view takes from here on
        view.clock = cfg.clock.clone();
        // the credential the transport presents is the one the view signs
        // under and pushes (design §23.3)
        view.credential = cfg.bind.credential.clone();
        let view = Arc::new(Mutex::new(view));
        // the delegations the store holds are what bind a delegated peer
        // with no frame (`wire-format.md` §9.1)
        cfg.bind = cfg.bind.with_held(Arc::new(HeldInStore(view.clone())));
        let currency = Arc::new(Mutex::new(CurrencyState::default()));
        let anchors = Arc::new(Mutex::new(anchors));
        let ids = Arc::new(Mutex::new(ids));
        let slot: Arc<Mutex<Option<Arc<Node>>>> = Arc::default();
        let adjacency = LiveAdjacency {
            node: slot.clone(),
            upstream: Arc::default(),
            on_reply: Arc::default(),
        };
        // replies to this node's own requests come back into the view
        *adjacency.on_reply.lock().unwrap() = Some(reply_handler(
            view.clone(),
            ids.clone(),
            Arc::new(adjacency.clone()),
        ));

        // stream 0: topology frames into the forwarding rule and the memo
        let (v, i, a, s) = (view.clone(), ids.clone(), adjacency.clone(), slot.clone());
        let pins = cfg.pins.clone();
        let on_control: ControlHandler = Arc::new(move |peer, ft, body| {
            let mut view = v.lock().unwrap();
            let ids = i.lock().unwrap();
            match ft {
                5 => {
                    let mut ids = ids;
                    take_push(&mut view, &mut ids, &pins, &a, &s, &peer, &body);
                }
                6 => {
                    view.receive_memo(&a, &peer, &body);
                }
                // a post on the subnet's board (`wire-format.md` §10.3)
                10 => {
                    view.receive_board(&a, &peer, &body);
                }
                _ => {}
            }
        });
        cfg.on_control = Some(on_control);

        // **a client that attaches is one this node forwards to.**
        // `wire-format.md` §10.1.1 counts the clients attached to a node
        // among its adjacencies, and nothing below the transport can see an
        // attach: a node never told holds an empty set, forwards the flood
        // to nobody it serves, and stores none of their own transactions
        // either, since §10.1.1's `h_store` counts them too.
        //
        // **And a new adjacency is where reconciliation belongs.**
        // §10.1.3 makes reconciliation a replay of the same frames rather
        // than a mechanism of its own, and a session coming up is the
        // moment two stores have never been compared: without this the
        // party that attaches sees nothing this node already holds, and an
        // endpoint record made before the session existed reaches nobody.
        // The section's *second* repair path, the periodic replay with
        // siblings and the patron, is [`reconcile_every`]: the daemon
        // starts it, because the interval is an operator's number and no
        // document states one.
        let attached = view.clone();
        let reconcile = adjacency.clone();
        // a client is attached while any of its devices holds a session
        // (`wire-format.md` §8.2): the sessions each device holds are what
        // say when the last has gone. **Counted, not a set** [review,
        // 2026-11-25]: a device that attaches again before its earlier
        // session is seen to end holds two, and the earlier one ending
        // took the client out of the view while the later one was live
        type Sessions = std::collections::BTreeMap<[u8; 32], usize>;
        let devices: Arc<Mutex<HashMap<Keyhash, Sessions>>> = Arc::default();
        cfg.on_attach = Some(Arc::new(move |peer, device, up| {
            let mut v = attached.lock().unwrap();
            let mut ds = devices.lock().unwrap();
            if up {
                *ds.entry(peer).or_default().entry(device).or_insert(0) += 1;
                v.attached.insert(peer);
                // **a node that says nothing about this cannot explain an
                // `OutOfStore`** [bench, 2026-11-10]: an attached client
                // is within the store at any distance, so whether one was
                // held is the whole of why an object was kept or refused —
                // and on run `18521b9-new-universe-1` the log could not
                // say.
                tracing::debug!(
                    target: "node",
                    peer8 = %crate::diag::id8(&peer),
                    devices = ds.get(&peer).map_or(0, |s| s.len()),
                    attached = v.attached.len(),
                    "node.attached"
                );
            } else {
                let left = ds.get_mut(&peer).map(|s| {
                    if let Some(n) = s.get_mut(&device) {
                        *n = n.saturating_sub(1);
                        if *n == 0 {
                            s.remove(&device);
                        }
                    }
                    s.len()
                });
                if left.unwrap_or(0) == 0 {
                    ds.remove(&peer);
                    v.attached.remove(&peer);
                }
                tracing::debug!(
                    target: "node",
                    peer8 = %crate::diag::id8(&peer),
                    devices = left.unwrap_or(0),
                    attached = v.attached.len(),
                    "node.detached"
                );
                return;
            }
            drop(ds);
            drop(v);
            // **the replay is spawned, not run here.**  This hook is on
            // the accept path, between the ack and the session being
            // handed back; writing a store's worth of frames from it races
            // the ack on the same stream, and a client that reads a known
            // frame before the ack is entitled to refuse the attach. It
            // also holds the view lock for as long as the store is large.
            let (v, a) = (attached.clone(), reconcile.clone());
            tokio::spawn(async move {
                // snapshot under the lock, send outside it
                let frames = v.lock().unwrap().client_replay_frames(&peer);
                for frame in frames {
                    a.send(&peer, crate::propagation::FRAME_TOPOLOGY_PUSH, &frame);
                }
            });
        }));

        // **what a client fails over to, named at the moment it attaches**
        // (`wire-format.md` §8.2, design §14.1.2).  A sibling is unusable
        // to a client that lacks its key material — §4 says treat it so
        // rather than dial it unauthenticated, and there is no fetch path
        // because the party that would serve one is the node that is down
        // — so the material goes with the name, and the addresses come
        // from the endpoint records this node holds. **A sibling this node
        // has no address for is not named at all**: §8.2 gives a
        // `SiblingRef` one to eight `NetworkPoint`s and no way to say
        // none, which is the wire agreeing that a failover target nobody
        // can reach is not one.
        // **the mode is this node's determination from its own topology**
        // (`wire-format.md` §8.2): a client is in failover unless this node
        // is the nearest infrastructure node on its patron chain [author,
        // 2026-11-17].  Primary: this node itself, a slot's occupant, or a
        // party whose patron chain in the table reaches this node before
        // any other infrastructure.  A chain that meets another node first
        // is that node's client failing over here — the node above's case,
        // where the subtree test alone would have answered primary.
        let iv = view.clone();
        cfg.in_subtree = Arc::new(move |k| {
            let v = iv.lock().unwrap();
            let me = v.me();
            *k == me || v.slot_of(k).is_some() || v.table.nearest_infra_is(&me, k)
        });
        // the adoption that placed an attaching identity here (§8.2 field 7)
        let pv = view.clone();
        cfg.placement = Some(Arc::new(move |k| pv.lock().unwrap().placement_of(k)));
        let (sv, si) = (view.clone(), ids.clone());
        cfg.siblings = Arc::new(move || {
            let v = sv.lock().unwrap();
            let known = si.lock().unwrap();
            let me = v.me();
            v.table
                .siblings(&me)
                .into_iter()
                .filter_map(|k| {
                    let mut endpoints: Vec<NetworkPoint> = v
                        .store
                        .endpoint(&k)
                        .map(|e| {
                            e.endpoints
                                .iter()
                                .filter_map(|p| NetworkPoint::decode_bytes(p).ok())
                                .collect()
                        })
                        .unwrap_or_default();
                    endpoints.truncate(8);
                    if endpoints.is_empty() {
                        return None;
                    }
                    Some(rhtn_transport::session::SiblingRef {
                        keyhash: k,
                        endpoints,
                        key_material: known
                            .iter()
                            .find(|i| i.keyhash == k)
                            .map(rhtn_crypto::Identity::key_material),
                    })
                })
                .collect()
        });

        // request streams: resolution and currency, answered from the view
        let (v, c, an, s) = (
            view.clone(),
            currency.clone(),
            anchors.clone(),
            slot.clone(),
        );
        let identity = cfg.me.clone();
        // the detector's verdicts on the sessions this node serves feed the
        // ladder, stamped with the node's own clock (design §12.6.5.1), and
        // then go wherever the operator sent them
        let (ladder, clock, prev) = (currency.clone(), view.clone(), cfg.replicate.clone());
        cfg.replicate = Some(Arc::new(move |kh, r| {
            let now = clock.lock().unwrap().now();
            let mut cur = ladder.lock().unwrap();
            match r {
                rhtn_transport::session::Reachability::Unreachable => cur.dark(kh, now),
                rhtn_transport::session::Reachability::Reachable => cur.back(&kh),
            }
            drop(cur);
            if let Some(f) = &prev {
                f(kh, r);
            }
        }));
        // the outward dials sit behind the same NAT as the served socket on
        // a harness; control traffic needs no traversal (`wire-format.md`
        // §9.2), so this socket never asks STUN of anyone.  It takes an
        // ephemeral port on the same interface the node serves, so a host
        // with several does not dial out of one it was not given.
        let outward = cfg
            .listen
            .map(|a| std::net::SocketAddr::new(a.ip(), 0))
            .unwrap_or_else(|| "127.0.0.1:0".parse().unwrap());
        let client_socket = rhtn_transport::traversal::TraversalSocket::bind(outward, cfg.nat)
            .expect("client socket");
        let client_ep =
            rhtn_transport::traversal::endpoint(client_socket, None).expect("client endpoint");
        let dial_ep = client_ep.clone();
        let lim = limits.clone();
        let ids_for_requests = ids.clone();
        let verifier: Arc<Mutex<Option<LocalVerifier>>> = Arc::default();
        let hosted_verifier = verifier.clone();
        let on_request: RequestHandler = Arc::new(move |peer, device, family, body| {
            let (v, c, an, s, identity, dial_ep, lim, ids_for_requests, hosted_verifier) = (
                v.clone(),
                c.clone(),
                an.clone(),
                s.clone(),
                identity.clone(),
                dial_ep.clone(),
                lim.clone(),
                ids_for_requests.clone(),
                hosted_verifier.clone(),
            );
            Box::pin(async move {
                // over the requester's allowance the stream fails, and nothing
                // about the request is kept — but the refusal is said: a bench
                // node cut a ceremony's trace off at its 118th event and the
                // daemon's log held not one line about it (run 58a6883-a5-2,
                // 2026-10-24). **Mail is not service** [author, 2026-10-24]: a
                // payload handed over for a party this node serves, or
                // carried as the relay traversal fell back to, is outside the
                // allowance — a serving node holds no policy over what flows
                // to its own clients (design §12.6.3)
                //
                // **A minted connection has no allowance to spend**: it
                // names nobody (`wire-format.md` §9.1), so one bucket would
                // be every sender's at once. Its two requests are the mail
                // and a key that is not consumed by being served (§7.8)
                if peer != rhtn_transport::session::MINTED
                    && !matches!(family, Family::RelaySubmission)
                    && !lim.allow(&peer)
                {
                    tracing::info!(target: "node", peer8 = %crate::diag::id8(&peer), "node.allowance");
                    return None;
                }
                match family {
                    Family::CurrencyRequest => {
                        let req = CurrencyRequest::decode(&body).ok()?;
                        let reply = v.lock().unwrap().answer_currency(&c.lock().unwrap(), &req);
                        Some(reply.encode())
                    }
                    // read-only to the asker, who is not recorded; a key
                    // is made or rotated here, on demand (`wire-format.md`
                    // §7.8)
                    Family::NodeKeyRequestOrBatch => {
                        let node = s.lock().unwrap().clone()?;
                        let mut view = v.lock().unwrap();
                        let now = view.now();
                        let signer = view.ack_signer()?;
                        let serves = node.cfg.serves.clone();
                        view.node_keys.answer(&*signer, &|r| serves(r), &body, now)
                    }
                    Family::ArchiveRequest => {
                        // this node serves its own archive; a subject it is
                        // not gets an empty batch, which says nothing about
                        // that archive (`wire-format.md` §7.9)
                        let req = rhtn_archive::chain::ArchiveRequest::decode(&body).ok()?;
                        let view = v.lock().unwrap();
                        Some(view.archive.serve(&req).encode())
                    }
                    Family::VerifierQuery => {
                        // the query names its verifier (field 7): one hosted
                        // in this process answers.  The leg from a serving
                        // node to a client attached over the wire is not
                        // written (`wire-format.md` §7.7.2), so with no
                        // hosted verifier the stream fails
                        let hosted = hosted_verifier.lock().unwrap().clone();
                        match hosted {
                            Some(answer) => answer(peer, body).await,
                            None => None,
                        }
                    }
                    Family::CatalogQuery => {
                        let view = v.lock().unwrap();
                        let me = view.me();
                        let scopes = crate::catalog::TableScopes {
                            table: &view.table,
                            me,
                        };
                        view.catalog.answer(&peer, &body, &scopes)
                    }
                    Family::ResourceRegistration => {
                        let mut view = v.lock().unwrap();
                        let i = ids_for_requests.lock().unwrap();
                        view.catalog.register(&*i, &peer, &body)
                    }
                    // **the asker's page** (`wire-format.md` §6.9): what it
                    // holds a grant on here, entry or none; an asker outside
                    // the horizon closes the stream, as a catalog query does
                    Family::CatalogPageRequest => {
                        let req = rhtn_archive::catalog::CatalogPageRequest::decode(&body).ok()?;
                        let view = v.lock().unwrap();
                        let me = view.me();
                        if !view.table.horizon(&me, 2).contains(&peer) {
                            return None;
                        }
                        let items = view.resources.page(&peer, &view.catalog);
                        tracing::debug!(target: "node", peer8 = %crate::diag::id8(&peer), items = items.len(), "node.catalog.page");
                        Some(
                            rhtn_archive::catalog::CatalogPage {
                                nonce: req.nonce,
                                items,
                            }
                            .encode(),
                        )
                    }
                    // **what a member missed on the board** (`wire-format.md`
                    // §10.3): the posts in its own band after the number it
                    // holds; an asker holding no session here closes the
                    // stream
                    Family::BoardRequest => {
                        let view = v.lock().unwrap();
                        view.answer_board(&peer, &body)
                    }
                    Family::EmojiRequest => {
                        let view = v.lock().unwrap();
                        let me = view.me();
                        if peer != me && !view.table.horizon(&me, 2).contains(&peer) {
                            return None;
                        }
                        view.emoji.answer(&body)
                    }
                    Family::ResourceRequest => {
                        // never in early data: the transport defers every
                        // request stream past the handshake; one request
                        // per stream: the transport reads one and answers
                        //
                        // **decided under the lock, carried holding nothing**
                        // (`infra-client-requirements.md` §9.2): a package
                        // may take all of its patience to answer, and under
                        // the lock that stopped every other request, the
                        // queue and the operator's page for as long. The
                        // call blocks, so it is off the runtime's workers
                        // too; and what it brought back is answered only if
                        // the grant it was admitted under still stands
                        let decided = {
                            let mut view = v.lock().unwrap();
                            let me = view.me();
                            let table = view.table.clone_for(me);
                            let now = view.now();
                            view.resources.decide(&me, &table, &peer, &body, now)
                        };
                        let response = match decided {
                            crate::resources::Decided::Answered(r) => r,
                            crate::resources::Decided::Handoff(h) => {
                                let (resource, requester, session) =
                                    (*h.resource(), *h.requester(), *h.session());
                                let carried = tokio::task::spawn_blocking(move || h.carry())
                                    .await
                                    .unwrap_or_else(|_| {
                                        rhtn_archive::catalog::ResourceResponse::code(
                                            rhtn_archive::catalog::STATUS_UNAVAILABLE,
                                        )
                                    });
                                let view = v.lock().unwrap();
                                match view
                                    .resources
                                    .moved_under_handoff(&resource, &requester, &session)
                                {
                                    Some(code) => {
                                        rhtn_archive::catalog::ResourceResponse::code(code)
                                    }
                                    None => carried,
                                }
                            }
                        };
                        Some(response.encode())
                    }
                    // what a client hands a node (`wire-format.md` §7.10): a
                    // sealed message from nobody it can name, and the wake
                    // endpoint and profile of the peer that sent them
                    Family::RelaySubmission => {
                        let node = s.lock().unwrap().clone();
                        crate::submissions::relay(&v, node.as_ref(), &body)
                    }
                    Family::WakeRegistration => {
                        let mut view = v.lock().unwrap();
                        crate::submissions::wake(&mut view, &peer, &device, &body)
                    }
                    // **the one a client hands its node that names
                    // another party** (`wire-format.md` §7.12), which is
                    // why it is the one bounded by where the sender sits
                    // rather than by the sender being the subject
                    Family::HorizonAssertion => {
                        let node = s.lock().unwrap().clone();
                        let mut view = v.lock().unwrap();
                        let mut i = ids_for_requests.lock().unwrap();
                        crate::submissions::horizon(
                            &mut view,
                            node.as_ref().map(|n| &n.cfg.pins),
                            &mut i,
                            &peer,
                            &body,
                        )
                    }
                    Family::ProfilePublication => {
                        let mut view = v.lock().unwrap();
                        let i = ids_for_requests.lock().unwrap();
                        crate::submissions::profile(&mut view, &i, &peer, &body)
                    }
                    // read-only: horizon-gated where field 8 (`EncryptionKey`)
                    // is present (`wire-format.md` §7.11)
                    Family::ProfileRequest => {
                        let view = v.lock().unwrap();
                        view.answer_profile(&peer, &body)
                    }
                    Family::ResolveRequest => {
                        let req = ResolveRequest::decode(&body).ok()?;
                        let started = v
                            .lock()
                            .unwrap()
                            .resolve_for_client(&an.lock().unwrap(), &req);
                        match started {
                            Ok(ClientResolution::Answered(reply)) => Some(reply.encode()),
                            Ok(ClientResolution::Proxied(r)) => {
                                let node = s.lock().unwrap().clone()?;
                                let (r, last, heard) =
                                    drive(r, &dial_ep, &identity, &node, Duration::from_secs(3))
                                        .await;
                                let mut view = v.lock().unwrap();
                                // what the replies showed of the subnet
                                // (design §15.2.3), read by no resolution
                                view.note_lookup(&r.request, &heard);
                                let reply = view.reply_for_client(&r, last.as_ref());
                                Some(reply.encode())
                            }
                            // no anchor to start from: the client is told this
                            // node is not authoritative and cannot refer
                            Err(_) => Some(
                                ResolveReply::Failure {
                                    nonce: req.nonce,
                                    code: crate::resolution::FAIL_NOT_AUTHORITATIVE,
                                }
                                .encode(),
                            ),
                        }
                    }
                    _ => None,
                }
            })
        });
        cfg.on_request = Some(on_request);
        // **the node's half at delivery** (`wire-format.md` §7.10), and the
        // private half deleted with the last message that needs it (design
        // §14.2.4.3)
        let v = view.clone();
        cfg.open_half = Some(Arc::new(move |recipient, item| {
            let sealed = rhtn_archive::sealed::Sealed::decode(&item.sealed).ok()?;
            v.lock()
                .unwrap()
                .node_keys
                .open_half(recipient, item.n, &sealed.ct_n)
        }));
        let (v, q) = (view.clone(), cfg.queue.clone());
        cfg.on_removed = Some(Arc::new(move |recipient, _n| {
            let held: Vec<u64> = q.list(recipient).iter().map(|m| m.n).collect();
            let mut view = v.lock().unwrap();
            let now = view.now();
            view.node_keys.prune(recipient, &|n| held.contains(&n), now);
        }));

        // payload delivered on the direct path reaches the caller through
        // a channel; the peer is the connection's authenticated identity
        let (dtx, drx) = mpsc::unbounded_channel();
        cfg.on_direct = Some(Arc::new(move |peer, bytes| {
            let _ = dtx.send((peer, bytes));
        }));
        // and the same decision on the way in: a connection this node
        // would not have dialled is refused before it is read, which is
        // where the address would otherwise be disclosed (design §12.6.3)
        let av = view.clone();
        cfg.accepts_direct = Arc::new(move |peer| permits_direct(&av, peer));
        // one socket for QUIC and STUN (design §14.1.1): the node answers
        // Binding Requests at the address it serves on, which the operator
        // chooses (`infra-client-requirements.md` §7)
        let served = cfg.listen.unwrap_or_else(|| "127.0.0.1:0".parse().unwrap());
        let traversal = rhtn_transport::traversal::TraversalSocket::bind(served, cfg.nat)
            .expect("traversal socket");
        let endpoint = {
            let crypto = quinn::crypto::rustls::QuicServerConfig::try_from(tls::server_config(
                cfg.presenter(),
            ))
            .expect("quinn accepts the profile");
            let mut qcfg = quinn::ServerConfig::with_crypto(Arc::new(crypto));
            qcfg.transport_config(Arc::new(tls::transport_config()));
            rhtn_transport::traversal::endpoint(traversal.clone(), Some(qcfg))
                .expect("server endpoint")
        };
        let addr = traversal.addr().expect("bound");
        // an infra node publishes its own endpoint record per relationship
        // line (`wire-format.md` §7.6, `infra-client-requirements.md` §4.4):
        // the record it holds where the address is unchanged, the next
        // counter where it moved; into its own store now, and onto the
        // flood as sessions come
        if let Some(point) = NetworkPoint::from_socket(addr) {
            let mut v = view.lock().unwrap();
            let me = v.me();
            let i = ids.lock().unwrap();
            for anchor in v.anchors() {
                if let Some(record) = v.publish_own_endpoints(&anchor, std::slice::from_ref(&point))
                {
                    v.take_object(&adjacency, &me, KIND_ENDPOINT_RECORD, &record, &*i);
                }
            }
        }
        let node = Node::new(cfg);
        *slot.lock().unwrap() = Some(node.clone());
        // what the store already holds about supersession reaches the
        // serving state before the first session: a restarted node serves
        // nothing under a credential it knew superseded
        {
            let v = view.lock().unwrap();
            let i = ids.lock().unwrap();
            for (kind, object) in v.store.objects() {
                carry_supersession(&slot, &i, kind, &object);
            }
        }
        tokio::spawn(node.clone().serve(endpoint.clone()));
        Arc::new(LiveNode {
            node,
            view,
            currency,
            anchors,
            ids,
            adjacency,
            endpoint,
            addr,
            client_ep,
            dial_timeout: Duration::from_secs(3),
            limits,
            traversal,
            upstream_addr: Mutex::new(None),
            direct: Mutex::new(HashMap::new()),
            direct_deliveries: Mutex::new(Some(drx)),
            verifier,
        })
    }

    /// This node's own identity.
    pub fn me(&self) -> Keyhash {
        self.node.cfg.me.keyhash
    }

    /// Attach upstream, to this node's patron or serving node, and carry
    /// what arrives on that session into the decision layer.  The session
    /// is returned for the caller to hold.
    pub async fn attach_upstream(&self, cfg: &ClientConfig, serving: Keyhash) -> AttachOutcome {
        // what the detector settles about the party upstream feeds the
        // ladder too: a patron gone dark is what opens the next rung
        let mut cfg = cfg.clone();
        let (c, v) = (self.currency.clone(), self.view.clone());
        cfg.on_reachability = Some(Arc::new(move |r| {
            let now = v.lock().unwrap().now();
            let mut cur = c.lock().unwrap();
            match r {
                rhtn_transport::session::Reachability::Unreachable => cur.dark(serving, now),
                rhtn_transport::session::Reachability::Reachable => cur.back(&serving),
            }
        }));
        match fresh_attach(&cfg, &self.client_ep, serving, false).await {
            AttachOutcome::Attached(mut session) => {
                *self.upstream_addr.lock().unwrap() = Some(session.conn.remote_address());
                self.adjacency.upstream.lock().unwrap().insert(
                    serving,
                    UpstreamSession {
                        outbound: session.outbound.clone(),
                        conn: session.conn.clone(),
                    },
                );
                // the same reconciliation from the attaching side: the
                // patron accepted a session and holds nothing this node
                // has, including the endpoint record that says this node
                // is infrastructure (`wire-format.md` §7.6, §10.1.3)
                // snapshot under the lock, send outside it — the same
                // discipline the accept-hook replay uses (2026-10-01): a
                // store-sized replay must not hold the view for its length
                let frames = self.view.lock().unwrap().replay_frames();
                for frame in frames {
                    self.adjacency
                        .send(&serving, crate::propagation::FRAME_TOPOLOGY_PUSH, &frame);
                }
                // and that this position runs a node, for every downline
                // table above it (`wire-format.md` §10.2; design §15.2.2)
                self.view.lock().unwrap().announce_node(&self.adjacency);
                let (_, dummy) = mpsc::unbounded_channel();
                let mut frames = std::mem::replace(&mut session.frames, dummy);
                let (v, i, a, s, pins) = (
                    self.view.clone(),
                    self.ids.clone(),
                    self.adjacency.clone(),
                    self.adjacency.node.clone(),
                    self.node.cfg.pins.clone(),
                );
                tokio::spawn(async move {
                    while let Some((ft, body)) = frames.recv().await {
                        let mut view = v.lock().unwrap();
                        let mut ids = i.lock().unwrap();
                        match ft {
                            // **the node above relays as any horizon
                            // peer does** [bench, 2026-11-18]: this pump
                            // stored without learning, so a sibling's
                            // member its patron relayed was held here
                            // for a key the record itself carried
                            5 => {
                                take_push(&mut view, &mut ids, &pins, &a, &s, &serving, &body);
                            }
                            6 => {
                                view.receive_memo(&a, &serving, &body);
                            }
                            10 => {
                                view.receive_board(&a, &serving, &body);
                            }
                            _ => {}
                        }
                    }
                });
                AttachOutcome::Attached(session)
            }
            other => other,
        }
    }

    /// Gather this node's candidates for the direct path (design §14.1.1):
    /// its host address, and the reflexive address its serving node
    /// reports, asked of the STUN server at the address it attached to.
    pub async fn gather(&self) -> Vec<rhtn_transport::traversal::Candidate> {
        let stun = *self.upstream_addr.lock().unwrap();
        let found = self.traversal.gather(stun, Duration::from_secs(2)).await;
        tracing::debug!(
            target: "node",
            candidates = found.len(),
            reflexive = found
                .iter()
                .any(|c| c.kind == rhtn_transport::traversal::CandidateKind::ServerReflexive),
            stun = stun.is_some(),
            "node.gather"
        );
        found
    }

    /// Prepare the direct path to `peer`: candidates gathered only where
    /// design §12.6.3's decision says the path may be direct, which is
    /// inside the horizon absent an override; outside it nothing is
    /// gathered, nothing exchanged and nothing dialled.
    pub async fn prepare_direct(
        &self,
        peer: &Keyhash,
    ) -> Option<Vec<rhtn_transport::traversal::Candidate>> {
        let path = self.view.lock().unwrap().payload_path(peer);
        match path {
            // an empty gather is no offer, not an offer of nothing: a
            // candidate exchange carries one to eight (`wire-format.md`
            // §14.3.2)
            crate::peering::PayloadPath::Direct => {
                Some(self.gather().await).filter(|c| !c.is_empty())
            }
            crate::peering::PayloadPath::Relayed => None,
        }
    }

    /// Open the direct path to `peer` on its candidates: every candidate
    /// dialled at once, the first handshake under the pinned key kept.
    /// Whether it opened; a failure is remembered and not retried until
    /// the next opening.
    pub async fn open_direct(
        &self,
        peer: Keyhash,
        pins: &rhtn_transport::tls::Pins,
        candidates: &[rhtn_transport::traversal::Candidate],
    ) -> bool {
        // The decision is this node's own (design §12.6.3).  Candidates
        // arrive from the peer, and a peer willing to connect is not
        // permission to connect to it, so the same question `prepare_direct`
        // asks before gathering is asked again here, which is the entry
        // every caller reaches.
        if !permits_direct(&self.view, &peer) {
            return false;
        }
        let me = self.node.cfg.presenter();
        let conn = rhtn_transport::traversal::connect_direct(
            &self.endpoint,
            &me,
            pins,
            &self.node.cfg.bind,
            &peer,
            candidates,
            self.dial_timeout,
            &self.node.log,
        )
        .await;
        let mut d = self.direct.lock().unwrap();
        match conn {
            Some(c) => {
                d.insert(peer, DirectState::Connected(c));
                true
            }
            None => {
                d.insert(peer, DirectState::Failed(std::time::Instant::now()));
                false
            }
        }
    }

    /// Whether a direct path with `peer` is one this node permits: inside
    /// the horizon absent an override (design §12.6.3).
    pub fn permits_direct(&self, peer: &Keyhash) -> bool {
        permits_direct(&self.view, peer)
    }

    /// The direct path's state toward `peer`: `Some(true)` held,
    /// `Some(false)` failed, `None` never opened.
    pub fn direct_state(&self, peer: &Keyhash) -> Option<bool> {
        match self.direct.lock().unwrap().get(peer) {
            Some(DirectState::Connected(_)) => Some(true),
            Some(DirectState::Failed(_)) => Some(false),
            None => None,
        }
    }

    /// The connection the direct path to `peer` holds, where one is held.
    pub fn direct_connection(&self, peer: &Keyhash) -> Option<quinn::Connection> {
        match self.direct.lock().unwrap().get(peer) {
            Some(DirectState::Connected(c)) => Some(c.clone()),
            _ => None,
        }
    }

    /// Payload arriving on the direct path, once: the receiver.
    pub fn take_direct_deliveries(&self) -> DirectInbox {
        self.direct_deliveries
            .lock()
            .unwrap()
            .take()
            .expect("taken once")
    }

    /// Send live payload to `peer`: on the direct path where it is held,
    /// and otherwise through `relay`, which hands the bytes to the serving
    /// node.  A direct path that failed is not retried here; a send never
    /// waits on one.
    pub async fn send_payload_live(
        &self,
        peer: Keyhash,
        bytes: Vec<u8>,
        relay: &dyn Fn(Vec<u8>),
    ) -> LiveDelivery {
        let conn = match self.direct.lock().unwrap().get(&peer) {
            Some(DirectState::Connected(c)) => Some(c.clone()),
            _ => None,
        };
        let had_direct = conn.is_some();
        if let Some(c) = conn
            && rhtn_transport::session::deliver(&c, bytes.clone()).await
        {
            tracing::debug!(target: "node", to8 = %crate::diag::id8(&peer), bytes = bytes.len(), path = "direct", "node.payload");
            return LiveDelivery::Direct;
        }
        // relayed: either no direct path was held, or the one held failed
        // the send and the bytes fall back to the serving node
        tracing::debug!(
            target: "node",
            to8 = %crate::diag::id8(&peer),
            bytes = bytes.len(),
            path = "relayed",
            direct_failed = had_direct,
            "node.payload"
        );
        relay(bytes);
        LiveDelivery::Relayed
    }

    /// Originate a topology object this node is a party to.  A recovery or
    /// reissue it stores ends the old credential's service at once.
    pub fn originate(&self, kind: u64, object: &[u8]) -> Decision {
        // view before ids, the order every other site in this node takes:
        // the reverse here was the one AB-BA pair, needing no adversary to
        // deadlock against a concurrent fold
        let mut view = self.view.lock().unwrap();
        let ids = self.ids.lock().unwrap();
        let decision = view.originate_push(&self.adjacency, kind, object, &*ids);
        drop(view);
        if decision == Decision::Stored {
            carry_supersession(&self.adjacency.node, &ids, kind, object);
        }
        decision
    }

    /// Originate a transaction.
    pub fn originate_transaction(&self, object: &[u8]) -> crate::store::Decision {
        self.originate(KIND_TRANSACTION, object)
    }

    /// What this node replicates to a sibling: its topology store and the
    /// trust-bearing history in it.  The transport's mailbox is not read.
    pub fn replication_payload(&self) -> Vec<crate::peering::Replicated> {
        self.view.lock().unwrap().replication_payload()
    }

    /// **Populate `KIND_OWN` display profiles for granted members of hosted
    /// `rhtn/1:members` resources** (`infra-client-requirements.md` §9.3,
    /// `wire-format.md` §7.11).
    ///
    /// Queries peer infrastructure nodes via `REQUEST_PROFILE` (`14`), reusing
    /// open upstream sessions where available and otherwise opening one
    /// short-lived session per candidate node per rank. Every returned profile
    /// is verified against pinned identities via [`crate::profiles::ProfileStore::cache_own_profile`]
    /// before being stored.
    ///
    /// When `only_missing` is true, members for whom this node already holds a
    /// non-empty `KIND_OWN` alias are skipped; when false, existing members are
    /// refreshed so alias updates propagate. Returns the number of profiles
    /// newly stored or updated.
    pub async fn populate_member_profiles(&self, only_missing: bool) -> usize {
        use rhtn_archive::profile::{KIND_OWN, ProfileReply, ProfileRequest, REQUEST_PROFILE};
        use std::collections::{BTreeMap, BTreeSet};

        const MAX_REQUESTS_PER_PASS: usize = 64;
        const MAX_RANKS: usize = 8;

        let upstream_conns: HashMap<Keyhash, quinn::Connection> = self
            .adjacency
            .upstream
            .lock()
            .unwrap()
            .iter()
            .map(|(k, u)| (*k, u.conn.clone()))
            .collect();

        // Plan under the view lock; release before any network I/O.
        let (targets, endpoints) = {
            let v = self.view.lock().unwrap();
            let me = v.me();
            let granted = v.resources.granted_member_identities();
            if granted.is_empty() {
                return 0;
            }
            let mut targets: Vec<(Keyhash, Vec<crate::Txid>, Vec<Keyhash>)> = Vec::new();
            let mut distinct_sources: BTreeSet<Keyhash> = BTreeSet::new();
            for member in granted {
                if only_missing && v.profiles.alias_for(&member, None).is_some() {
                    continue;
                }
                let subnets = v.known_subnets_for(&member);
                if subnets.is_empty() {
                    continue;
                }
                let mut sources = v.profile_sources_for(&member);
                for &up in upstream_conns.keys() {
                    if up != me && !sources.contains(&up) {
                        sources.push(up);
                    }
                }
                sources.truncate(MAX_RANKS);
                if sources.is_empty() {
                    continue;
                }
                for &s in &sources {
                    distinct_sources.insert(s);
                }
                targets.push((member, subnets, sources));
            }
            let mut endpoints: HashMap<Keyhash, Vec<SocketAddr>> = HashMap::new();
            for src in distinct_sources {
                if let Some(er) = v.store.endpoint(&src) {
                    let addrs: Vec<SocketAddr> = er
                        .endpoints
                        .iter()
                        .filter_map(|p| NetworkPoint::decode_bytes(p).ok())
                        .map(|p| p.socket())
                        .collect();
                    if !addrs.is_empty() {
                        endpoints.insert(src, addrs);
                    }
                }
            }
            (targets, endpoints)
        };

        if targets.is_empty() {
            return 0;
        }

        let cfg = ClientConfig {
            me: self.node.cfg.me.clone(),
            pins: self.node.cfg.pins.clone(),
            bind: self.node.cfg.bind.clone(),
            capabilities: Default::default(),
            attestation: None,
            filter: None,
            sibling_cache: Arc::new(Mutex::new(Vec::new())),
            addresses: Arc::new(Mutex::new(HashMap::new())),
            cursors: Default::default(),
            tls: Arc::new(Mutex::new(HashMap::new())),
            connect_timeout: self.dial_timeout,
            on_reachability: None,
            log: rhtn_transport::session::Log::default(),
        };

        let mut resolved: BTreeSet<Keyhash> = BTreeSet::new();
        let mut updated = 0usize;
        let mut requests_sent = 0usize;

        for rank in 0..MAX_RANKS {
            if resolved.len() >= targets.len() || requests_sent >= MAX_REQUESTS_PER_PASS {
                break;
            }
            // Group unresolved members by their candidate source at `rank` so
            // we open at most one session per peer node per rank.
            let mut by_source: BTreeMap<Keyhash, Vec<(Keyhash, Vec<crate::Txid>)>> =
                BTreeMap::new();
            for (member, subnets, sources) in &targets {
                if resolved.contains(member) {
                    continue;
                }
                if let Some(&src) = sources.get(rank) {
                    by_source
                        .entry(src)
                        .or_default()
                        .push((*member, subnets.clone()));
                }
            }
            if by_source.is_empty() {
                continue;
            }
            for (src, batch) in by_source {
                if requests_sent >= MAX_REQUESTS_PER_PASS {
                    break;
                }
                let mut ephemeral: Option<Session> = None;
                let conn: quinn::Connection = if let Some(c) = upstream_conns.get(&src) {
                    c.clone()
                } else if let Some(addrs) = endpoints.get(&src) {
                    let AttachOutcome::Attached(s) = rhtn_transport::session::attach_any(
                        &cfg,
                        &self.client_ep,
                        src,
                        addrs,
                        false,
                    )
                    .await
                    else {
                        continue;
                    };
                    let c = s.conn.clone();
                    ephemeral = Some(s);
                    c
                } else {
                    continue;
                };

                for (member, subnets) in batch {
                    if resolved.contains(&member) || requests_sent >= MAX_REQUESTS_PER_PASS {
                        continue;
                    }
                    for subnet in subnets {
                        if requests_sent >= MAX_REQUESTS_PER_PASS {
                            break;
                        }
                        requests_sent += 1;
                        let nonce = tls::random_bytes::<16>();
                        let req = ProfileRequest {
                            subject: member,
                            subnet,
                            kind: KIND_OWN,
                            nonce,
                        }
                        .encode();
                        let Ok(Ok(reply_bytes)) = tokio::time::timeout(
                            self.dial_timeout,
                            rhtn_transport::session::request_on(&conn, REQUEST_PROFILE, &req),
                        )
                        .await
                        else {
                            break;
                        };
                        let Ok(reply) = ProfileReply::decode(&reply_bytes) else {
                            continue;
                        };
                        if reply.nonce != nonce {
                            continue;
                        }
                        let Some(profile_bytes) = reply.profile else {
                            continue;
                        };
                        // Lock order: view before ids (matching `originate`).
                        let cached = {
                            let mut view = self.view.lock().unwrap();
                            let ids = self.ids.lock().unwrap();
                            view.profiles
                                .cache_own_profile(&*ids, &member, &profile_bytes)
                        };
                        match cached {
                            Ok(_) => {
                                updated += 1;
                                resolved.insert(member);
                                tracing::debug!(
                                    target: "node",
                                    member8 = %crate::diag::id8(&member),
                                    source8 = %crate::diag::id8(&src),
                                    subnet8 = %crate::diag::id8(&subnet),
                                    "node.profile.fetched"
                                );
                                break;
                            }
                            Err(ref why) if why == "not later than the profile held" => {
                                resolved.insert(member);
                                break;
                            }
                            Err(why) => {
                                tracing::debug!(
                                    target: "node",
                                    member8 = %crate::diag::id8(&member),
                                    source8 = %crate::diag::id8(&src),
                                    why = %why,
                                    "node.profile.fetch_rejected"
                                );
                            }
                        }
                    }
                }
                if let Some(s) = ephemeral {
                    s.conn.close(0u32.into(), b"profiles");
                }
            }
        }
        updated
    }
}

/// Run a proxied resolution to its end: open a session with each hop at an
/// endpoint from its list, ask on a request stream, and follow referrals
/// until a serving answer or a failure.  A session is what a party opens
/// with any node it needs to request from (design §14.1.2); the hop's
/// answer says where this node stands, and nothing is served on it.  Each
/// reply comes back with the indices consumed before it, for the local
/// map (design §15.2.3).
async fn drive(
    mut r: Resolution,
    ep: &quinn::Endpoint,
    me: &rhtn_transport::tls::Party,
    node: &Node,
    per_endpoint: Duration,
) -> (Resolution, Option<ResolveReply>, Vec<(usize, ResolveReply)>) {
    let cfg = ClientConfig {
        me: me.clone(),
        pins: node.cfg.pins.clone(),
        bind: Default::default(),
        capabilities: Default::default(),
        attestation: None,
        filter: None,
        sibling_cache: Arc::new(Mutex::new(Vec::new())),
        addresses: Arc::new(Mutex::new(HashMap::new())),
        cursors: Default::default(),
        tls: Arc::new(Mutex::new(HashMap::new())),
        connect_timeout: per_endpoint,
        on_reachability: None,
        log: rhtn_transport::session::Log::default(),
    };
    let mut last: Option<ResolveReply> = None;
    let mut heard = Vec::new();
    for _ in 0..16 {
        let (hop, endpoints) = r.next_hop();
        let addrs: Vec<SocketAddr> = endpoints.iter().map(|e| e.socket()).collect();
        let AttachOutcome::Attached(session) =
            rhtn_transport::session::attach_any(&cfg, ep, hop, &addrs, false).await
        else {
            break;
        };
        let Ok(bytes) = session.request(REQUEST_RESOLVE, &r.request.encode()).await else {
            break;
        };
        session.conn.close(0u32.into(), b"resolved");
        let Ok(reply) = ResolveReply::decode(&bytes) else {
            break;
        };
        heard.push((r.consumed, reply.clone()));
        let step = r.take(&reply);
        tracing::debug!(
            target: "node",
            subject8 = %crate::diag::id8(&r.request.subject),
            step = %crate::diag::step(&step),
            hops = r.hops.len(),
            "node.resolve"
        );
        last = Some(reply);
        match step {
            Step::Continue(_) => continue,
            _ => break,
        }
    }
    (r, last, heard)
}

/// Replay this node's store to its siblings and its patron every
/// `interval` (`wire-format.md` §10.1.3's second repair path).
///
/// **A replay of the same frames, not a mechanism of its own.** §10.1.3 is
/// explicit that there is no repair protocol to specify beyond what
/// propagation already defines, so this sends what [`NodeView::replay_to`]
/// sends on a new adjacency — the duplicate suppression at the far end is
/// what makes repeating it cheap, and what a peer already holds it
/// neither stores again nor forwards (§10.1.2).
///
/// **Siblings and the patron, and nobody else.** Those are the parties
/// §10.1.3 names: a node that missed something it ought to hold is missing
/// it from the ball it shares with them. Sessions it does not hold are
/// skipped rather than dialled — a replay is repair, not a reason to open
/// a connection.
///
/// **The interval is the operator's** (design §21.1's posture for every
/// such number), which is why this is started by the daemon from its
/// configuration rather than fixed here.
pub fn reconcile_every(
    view: Arc<Mutex<NodeView>>,
    adjacency: impl Adjacency + Clone + Send + 'static,
    interval: std::time::Duration,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        loop {
            tokio::time::sleep(interval).await;
            let targets: Vec<Keyhash> = {
                let v = view.lock().unwrap();
                let me = v.me();
                let mut t: Vec<Keyhash> = v.table.siblings(&me).into_iter().collect();
                t.extend(v.patron());
                t
            };
            for peer in targets {
                if !adjacency.has_session(&peer) {
                    continue;
                }
                let frames = view.lock().unwrap().replay_frames();
                for frame in frames {
                    adjacency.send(&peer, crate::propagation::FRAME_TOPOLOGY_PUSH, &frame);
                }
            }
        }
    })
}

/// Drain the frames a client session delivers into a light client's own
/// view, so the client keeps its horizon (`wire-format.md` §10.1.1: a
/// client's floods enter and leave through the node that serves it).
pub fn pump_client(
    session: &mut Session,
    serving: Keyhash,
    view: Arc<Mutex<NodeView>>,
    ids: Arc<Mutex<Vec<Identity>>>,
) -> SessionAdjacency {
    let (_, dummy) = mpsc::unbounded_channel();
    let mut frames = std::mem::replace(&mut session.frames, dummy);
    let on_reply: Arc<Mutex<Option<ReplyHandler>>> = Arc::default();
    let adj = SessionAdjacency {
        peer: serving,
        outbound: session.outbound.clone(),
        conn: Some(session.conn.clone()),
        on_reply: on_reply.clone(),
    };
    let pump_adj = SessionAdjacency {
        peer: serving,
        outbound: session.outbound.clone(),
        conn: Some(session.conn.clone()),
        on_reply: on_reply.clone(),
    };
    let reply_adj = SessionAdjacency {
        peer: serving,
        outbound: session.outbound.clone(),
        conn: Some(session.conn.clone()),
        on_reply: on_reply.clone(),
    };
    *on_reply.lock().unwrap() = Some(reply_handler(
        view.clone(),
        ids.clone(),
        Arc::new(reply_adj),
    ));
    tokio::spawn(async move {
        while let Some((ft, body)) = frames.recv().await {
            let mut v = view.lock().unwrap();
            let i = ids.lock().unwrap();
            match ft {
                5 => {
                    v.receive_push(&pump_adj, &serving, &body, &*i);
                }
                6 => {
                    v.receive_memo(&pump_adj, &serving, &body);
                }
                10 => {
                    v.receive_board(&pump_adj, &serving, &body);
                }
                _ => {}
            }
        }
    });
    adj
}

/// Whether a direct payload path with `peer` is one this node permits:
/// inside the horizon absent an override (design §12.6.3).
///
/// **Asked at the gather, at the dial and at the accept.** The decision is
/// this node's own and the same in every direction: candidates arrive from
/// the peer, and a peer willing to connect is not permission to connect to
/// it, nor to accept what it opens.
fn permits_direct(view: &Arc<Mutex<NodeView>>, peer: &Keyhash) -> bool {
    let view = view.lock().unwrap();
    view.payload_path(peer) == crate::peering::PayloadPath::Direct
}
