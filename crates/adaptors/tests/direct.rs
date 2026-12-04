//! The direct path from the client's own send (design §12.6.3, §14.1.1):
//! candidates offered as their own payload kind over the relay, the peer's
//! dialled, and payload crossing the connection with the serving node
//! carrying none of it.  For light clients on sockets of their own, and
//! for nodes that are participants on the nodes' own.

mod common;

use common::*;
use rhtn_adaptors::actor::Handle;
use rhtn_adaptors::courier::{Courier, Inlet};
use rhtn_adaptors::direct::{Control, Direct, Gate, LightDirect, NodeDirect, Reachable};
use rhtn_adaptors::serving::{Answer, Inboxes, LocalNode, Serving};
use rhtn_archive::Keyhash;
use rhtn_archive::submission::WakeEndpoint;
use rhtn_client::ceremony::{Config, Dispatched};
use rhtn_client::payload::{KIND_APPLICATION, KIND_ARCHIVE_REQUEST};
use rhtn_node::runtime::LiveNode;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;
use tokio::sync::mpsc::UnboundedReceiver;

struct Party {
    handle: Handle,
    courier: Arc<Courier>,
    app: UnboundedReceiver<(Keyhash, Dispatched)>,
    reachable: Reachable,
}

/// A serving node that counts what it relays.
struct Counting {
    inner: Arc<dyn Serving>,
    relays: AtomicUsize,
    asked: AtomicUsize,
}

impl Counting {
    fn over(inner: Arc<dyn Serving>) -> Arc<Counting> {
        Arc::new(Counting {
            inner,
            relays: AtomicUsize::new(0),
            asked: AtomicUsize::new(0),
        })
    }
    fn relayed(&self) -> usize {
        self.relays.load(Ordering::SeqCst)
    }
    /// Every request put as nobody: fetches and submissions alike.
    fn asked(&self) -> usize {
        self.asked.load(Ordering::SeqCst)
    }
}

impl Serving for Counting {
    fn me(&self) -> Keyhash {
        self.inner.me()
    }
    fn serves(&self, client: &Keyhash) -> bool {
        self.inner.serves(client)
    }
    /// Nothing to teach: this stub is a node for the direct path's sake
    /// and holds no topology at all.
    fn teach<'a>(&'a self, _: Vec<Vec<u8>>) -> Answer<'a, usize> {
        Box::pin(async { 0 })
    }

    fn catalog<'a>(&'a self, from: Keyhash, body: &'a [u8]) -> Answer<'a, Option<Vec<u8>>> {
        self.inner.catalog(from, body)
    }
    fn publish_profile<'a>(&'a self, bytes: &'a [u8]) -> Answer<'a, bool> {
        self.inner.publish_profile(bytes)
    }
    fn assert_horizon<'a>(&'a self, bytes: &'a [u8], nonce: [u8; 16]) -> Answer<'a, bool> {
        self.inner.assert_horizon(bytes, nonce)
    }
    fn profile<'a>(&'a self, body: &'a [u8]) -> Answer<'a, Option<Vec<u8>>> {
        self.inner.profile(body)
    }
    fn resource<'a>(&'a self, from: Keyhash, body: &'a [u8]) -> Answer<'a, Option<Vec<u8>>> {
        self.inner.resource(from, body)
    }
    /// Every sealed message handed over as nobody is counted.
    fn minted<'a>(&'a self, request: u64, body: Vec<u8>) -> Answer<'a, Option<Vec<u8>>> {
        self.asked.fetch_add(1, Ordering::SeqCst);
        if request == rhtn_archive::submission::REQUEST_RELAY {
            self.relays.fetch_add(1, Ordering::SeqCst);
        }
        self.inner.minted(request, body)
    }
    fn wake<'a>(&'a self, client: Keyhash, endpoint: Option<WakeEndpoint>) -> Answer<'a, bool> {
        self.inner.wake(client, endpoint)
    }

    fn propagate<'a>(&'a self, bytes: Vec<u8>) -> Answer<'a, bool> {
        self.inner.propagate(bytes)
    }
}

/// A light client beside `node` on a socket of its own; whether the path
/// may be direct is whether the client holds the peer as a contact.
fn light(
    name: &'static str,
    _node: &Arc<LiveNode>,
    serving: &Arc<dyn Serving>,
    inboxes: &Inboxes,
) -> Party {
    let inlet = Inlet::default();
    // the gate is the contact rule (design §12.6.3): a party this client
    // holds a contact for may be dialled, and a path opens to one that
    // holds this client — read from the client's own table, bound once
    // the client exists
    let slot: Arc<std::sync::Mutex<Option<rhtn_adaptors::actor::Handle>>> = Arc::default();
    let gate: Gate = {
        let slot = slot.clone();
        Arc::new(move |peer| {
            let peer = *peer;
            match slot.lock().unwrap().clone() {
                Some(h) => h.with_blocking(move |c| c.store.contacts.contains_key(&peer)),
                None => false,
            }
        })
    };
    let direct = LightDirect::bind(
        rhtn_transport::tls::Party::of(Arc::new(id(name))),
        pins(),
        Default::default(),
        Reachable::default(),
        loopback(),
        None,
        None,
        gate,
        inlet.inbound(),
        Control::none(),
    )
    .expect("bound");
    let reachable = direct.reachable();
    let handle = spawn_client(name, Config::default(), reachable.clone());
    *slot.lock().unwrap() = Some(handle.clone());
    let (courier, app) = Courier::new(handle.clone(), Arc::new(direct));
    courier.serve_also(serving.clone());
    inlet.bind(courier.inbound());
    inboxes.host(kh(name), courier.inbound_via(serving.me()));
    Party {
        handle,
        courier,
        app,
        reachable,
    }
}

/// `p` holds `who` as a contact (design §12.6.3): what licenses the direct
/// path, each side for itself.
fn hold(p: &Party, who: &str) {
    let i = id(who).public.clone();
    // with the encryption key every introduction carries, which a sealed
    // message to the contact needs (`wire-format.md` §2.3)
    let ek = rhtn_crypto::encryption_key::own(&id(who));
    p.handle.with_blocking(move |c| {
        c.contact(&i, rhtn_client::contacts::How::Introduced, true);
        if let Some(contact) = c.store.contacts.get_mut(&i.keyhash) {
            contact.encryption_key = Some(ek);
        }
    });
}

/// A light client whose local decision refuses every direct path: what a
/// user choosing the relay leaves the client with.
fn light_refusing(name: &'static str, serving: &Arc<dyn Serving>, inboxes: &Inboxes) -> Party {
    let inlet = Inlet::default();
    let gate: Gate = Arc::new(|_| false);
    let direct = LightDirect::bind(
        rhtn_transport::tls::Party::of(Arc::new(id(name))),
        pins(),
        Default::default(),
        Reachable::default(),
        loopback(),
        None,
        None,
        gate,
        inlet.inbound(),
        Control::none(),
    )
    .expect("bound");
    let reachable = direct.reachable();
    let handle = spawn_client(name, Config::default(), reachable.clone());
    let (courier, app) = Courier::new(handle.clone(), Arc::new(direct));
    courier.serve_also(serving.clone());
    inlet.bind(courier.inbound());
    inboxes.host(kh(name), courier.inbound_via(serving.me()));
    Party {
        handle,
        courier,
        app,
        reachable,
    }
}

/// A node that is a participant: its client on the node's own socket.
fn infra(
    name: &'static str,
    node: &Arc<LiveNode>,
    serving: &Arc<dyn Serving>,
    inboxes: &Inboxes,
) -> Party {
    let inlet = Inlet::default();
    let direct = NodeDirect::new(node.clone(), pins(), inlet.inbound());
    let reachable = direct.reachable();
    let handle = spawn_client(name, Config::default(), reachable.clone());
    let (courier, app) = Courier::new(handle.clone(), direct);
    courier.serve_also(serving.clone());
    inlet.bind(courier.inbound());
    inboxes.host(kh(name), courier.inbound_via(serving.me()));
    Party {
        handle,
        courier,
        app,
        reachable,
    }
}

/// **What a test sends to show the direct path carrying something**: an
/// archive request for the recipient's own archive (`wire-format.md` §7.9,
/// kind 5). Application payload is a direct message and always passes the
/// recipient's node, sealed (design §14.2.2); a protocol object between
/// contacts takes the direct path where one is held.
fn archive_request(of: &str) -> Vec<u8> {
    rhtn_archive::chain::ArchiveRequest {
        subject: kh(of),
        frontier: Vec::new(),
        max_records: 4,
        stop_before: None,
        nonce: [0x2c; 16],
    }
    .encode()
}

/// Whether `d` is the recipient's side of [`archive_request`]: served.
fn served(d: &Dispatched) -> bool {
    matches!(d, Dispatched::Served { .. })
}

async fn next(
    app: &mut UnboundedReceiver<(Keyhash, Dispatched)>,
    ms: u64,
) -> Option<(Keyhash, Dispatched)> {
    tokio::time::timeout(Duration::from_millis(ms), app.recv())
        .await
        .ok()
        .flatten()
}

// functional: PAY-005
// acceptance: TRV-07
/// **A sweep reaches each serving node as one batch** (design §14.2.4.5;
/// `wire-format.md` §7.8): two contacts served by the same node are asked
/// of it in one request, which the node sees as a sweep and not a person,
/// and both keys are held from its answer.
// functional: MAIL-023
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_sweep_asks_each_serving_node_once_for_everyone_it_serves() {
    let mut scene = Scene::new();
    scene.adopt("carol", "bob", "bob", &[0]);
    scene.adopt("w1", "bob", "bob", &[1]);
    scene.adopt("w2", "bob", "bob", &[2]);
    let node = live_node("bob", scene.table("bob", &["bob"]), "bob", &[]);
    let inboxes = Inboxes::default();
    let counting = Counting::over(LocalNode::new(node.clone(), inboxes.clone()));
    let serving: Arc<dyn Serving> = counting.clone();
    let carol = light("carol", &node, &serving, &inboxes);
    let _w1 = light("w1", &node, &serving, &inboxes);
    let _w2 = light("w2", &node, &serving, &inboxes);
    hold(&carol, "w1");
    hold(&carol, "w2");
    carol.courier.attach(Vec::new()).await;
    let before = counting.asked();
    carol.courier.sweep(vec![kh("w1"), kh("w2")]).await;
    assert_eq!(counting.asked() - before, 1, "one request for both");
    assert!(
        carol
            .handle
            .with_blocking(|c| c.payload.node_keys.contains_key(&kh("w1"))
                && c.payload.node_keys.contains_key(&kh("w2"))),
        "and both keys held from its answer"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn two_light_clients_beside_their_serving_node_join_the_direct_path_from_their_own_sends() {
    // carol and w1 adopted under bob, and each holds the other as a
    // contact, which is what licenses the direct path (design §12.6.3)
    let mut scene = Scene::new();
    scene.adopt("carol", "bob", "bob", &[0]);
    scene.adopt("w1", "bob", "bob", &[1]);
    let node = live_node("bob", scene.table("bob", &["bob"]), "bob", &[]);
    let inboxes = Inboxes::default();
    let counting = Counting::over(LocalNode::new(node.clone(), inboxes.clone()));
    let serving: Arc<dyn Serving> = counting.clone();
    let carol = light("carol", &node, &serving, &inboxes);
    let mut w1 = light("w1", &node, &serving, &inboxes);
    hold(&carol, "w1");
    hold(&w1, "carol");
    carol.courier.attach(vec![kh("w1")]).await;
    w1.courier.attach(vec![kh("carol")]).await;
    carol.courier.sweep(vec![kh("w1")]).await;
    // carol offers: her candidates go as their own kind over the relay;
    // w1 dials them, and offers its own back
    assert!(carol.courier.offer(kh("w1")).await);
    assert!(
        until(4000, || carol.reachable.holds(&kh("w1"))
            && w1.reachable.holds(&kh("carol")))
        .await,
        "both hold the path"
    );
    let relayed = counting.relayed();
    assert!(relayed >= 1, "the candidates went through the serving node");
    // a protocol object from the client's own send takes the direct path,
    // and the serving node carries none of it
    carol
        .courier
        .send(kh("w1"), KIND_ARCHIVE_REQUEST, archive_request("w1"))
        .await
        .expect("sent");
    let (from, d) = next(&mut w1.app, 3000).await.expect("delivered");
    assert_eq!(from, kh("carol"));
    assert!(served(&d), "{d:?}");
    assert_eq!(counting.relayed(), relayed, "nothing more relayed");
    assert!(
        carol
            .handle
            .with_blocking(|c| c.device.direct.reachable(&kh("w1"))),
        "the client's own interface says so"
    );
    // a peer this client holds no contact for gets no offer at all:
    // nothing gathered, nothing sent (design §12.6.3)
    assert!(!carol.courier.offer(kh("w2")).await);
    assert_eq!(counting.relayed(), relayed);
}

// acceptance: TRV-07
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn two_nodes_that_are_participants_join_the_direct_path_on_their_own_sockets() {
    // w2 adopted under w1: each inside the other's horizon
    let mut scene = Scene::new();
    scene.adopt("w2", "w1", "w1", &[0]);
    let n1 = live_node("w1", scene.table("w1", &["w1", "w2"]), "w1", &[]);
    let n2 = live_node("w2", scene.table("w2", &["w1", "w2"]), "w1", &[0]);
    // each node is its own serving node, and reaches the other for what
    // it does not hold
    // **each hosts its own client**: a seal opens under the node that
    // holds its key, so what is for w2 is queued and delivered at w2's
    // node, which w1's reaches beyond itself to hand it over
    let (i1, i2) = (Inboxes::default(), Inboxes::default());
    let s1 = LocalNode::new(n1.clone(), i1.clone());
    let s2 = LocalNode::new(n2.clone(), i2.clone());
    s1.reach_beyond(s2.clone());
    s2.reach_beyond(s1.clone());
    let (c1, c2) = (Counting::over(s1), Counting::over(s2));
    let (serving1, serving2): (Arc<dyn Serving>, Arc<dyn Serving>) = (c1.clone(), c2.clone());
    let p1 = infra("w1", &n1, &serving1, &i1);
    let mut p2 = infra("w2", &n2, &serving2, &i2);
    // each holds the other's card, so the offer can be sealed to it; and
    // each holds a session with the other's node as well, which serves the
    // other and takes what is for it — neither client has been taught the
    // topology that would place the other, so the session is the way
    hold(&p1, "w2");
    hold(&p2, "w1");
    p1.courier.serve_also(serving2.clone());
    p2.courier.serve_also(serving1.clone());
    p1.courier.attach(vec![kh("w2")]).await;
    p2.courier.attach(vec![kh("w1")]).await;
    p1.courier.sweep(vec![kh("w2")]).await;
    assert!(p1.courier.offer(kh("w2")).await);
    assert!(
        until(4000, || p1.reachable.holds(&kh("w2"))
            && p2.reachable.holds(&kh("w1")))
        .await,
        "both hold the path"
    );
    let relayed = c1.relayed() + c2.relayed();
    p1.courier
        .send(kh("w2"), KIND_ARCHIVE_REQUEST, archive_request("w2"))
        .await
        .expect("sent");
    let (from, d) = next(&mut p2.app, 3000).await.expect("delivered");
    assert_eq!(from, kh("w1"));
    assert!(served(&d), "{d:?}");
    assert_eq!(c1.relayed() + c2.relayed(), relayed, "nothing more relayed");
    assert_eq!(n1.direct_state(&kh("w2")), Some(true));
    assert!(
        p2.handle
            .with_blocking(|c| c.device.direct.reachable(&kh("w1")))
    );
}

// functional: PAY-005
// acceptance: TRV-08
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_direct_path_the_local_decision_refuses_opens_in_neither_direction() {
    // w1 holds carol as a contact, so the rule would allow it; the gate
    // installed on carol's side refuses anyway — the local decision design
    // §12.6.3 leaves each side, which a future blacklist would be
    let mut scene = Scene::new();
    scene.adopt("carol", "bob", "bob", &[0]);
    scene.adopt("w1", "bob", "bob", &[1]);
    let node = live_node("bob", scene.table("bob", &["bob"]), "bob", &[]);
    let inboxes = Inboxes::default();
    let counting = Counting::over(LocalNode::new(node.clone(), inboxes.clone()));
    let serving: Arc<dyn Serving> = counting.clone();
    let carol = light_refusing("carol", &serving, &inboxes);
    let mut w1 = light("w1", &node, &serving, &inboxes);
    hold(&w1, "carol");
    // carol holds w1's card, which her refusing gate does not consult:
    // a sealed message needs it, the direct path is hers to refuse
    hold(&carol, "w1");
    carol.courier.attach(vec![kh("w1")]).await;
    w1.courier.attach(vec![kh("carol")]).await;
    // w1's address under bob is served by bob's node — set by hand: a
    // scene's client holds none of its own records, so nothing derives it
    // as a device's attach does
    w1.handle
        .with_blocking(|c| c.serve_at(kh("bob"), kh("bob")));
    carol.courier.sweep(vec![kh("w1")]).await;
    // carol gathers nothing, so offers nothing
    assert!(
        !carol.courier.offer(kh("w1")).await,
        "nothing gathered for a peer the gate refuses"
    );
    // w1 offers its own: carol dials none of them
    assert!(w1.courier.offer(kh("carol")).await);
    assert!(
        !until(2500, || carol.reachable.holds(&kh("w1"))).await,
        "carol opens nothing"
    );
    // and w1 dialling carol directly is closed unheld
    assert!(
        !until(2500, || w1.reachable.holds(&kh("carol"))).await,
        "carol accepts nothing either"
    );
    // the payload still arrives, over the relay
    let relayed = counting.relayed();
    carol
        .courier
        .send(kh("w1"), KIND_APPLICATION, b"over the relay".to_vec())
        .await
        .expect("sent");
    let (from, d) = next(&mut w1.app, 3000).await.expect("delivered");
    assert_eq!(from, kh("carol"));
    assert!(
        matches!(&d, Dispatched::Application { bytes, .. } if bytes == b"over the relay"),
        "{d:?}"
    );
    assert!(counting.relayed() > relayed, "the serving node carried it");
    // **and the arrival by the serving node is the subnet the reply goes
    // back by** [review, 2026-11-13: recorded on a tab's path alone before].
    assert_eq!(
        w1.handle.with_blocking(|c| c.last_from(&kh("carol"))),
        Some(kh("bob")),
        "the serving node's delivery records the subnet it serves w1 under"
    );
}

// acceptance: TRV-09
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_infrastructure_node_opens_no_direct_path_it_would_not_have_gathered_for() {
    // two roots with no relationship between them: each is outside the
    // other's horizon, and each holds the other's transport pin
    let scene = Scene::new();
    let n1 = live_node("w1", scene.table("w1", &["w1"]), "w1", &[]);
    let n2 = live_node("w2", scene.table("w2", &["w2"]), "w2", &[]);
    assert!(!n1.permits_direct(&kh("w2")), "outside the horizon");
    assert!(
        !n2.permits_direct(&kh("w1")),
        "and in the other direction too"
    );
    // n2 gathers for itself, by asking for a peer it does permit: its own
    // candidates are what n1 would be given
    let cands = n2.gather().await;
    assert!(!cands.is_empty(), "n2 has candidates of its own");
    // n1 gathers nothing for n2, and opening on n2's candidates by hand
    // dials nothing either
    assert!(
        n1.prepare_direct(&kh("w2")).await.is_none(),
        "nothing gathered"
    );
    assert!(
        !n1.open_direct(kh("w2"), &pins(), &cands).await,
        "and nothing dialled"
    );
    assert_eq!(
        n1.direct_state(&kh("w2")),
        None,
        "no path was even attempted"
    );
    // nor does n2 accept what n1 opens: the same decision on the way in
    let c1 = n1.gather().await;
    assert!(!n2.open_direct(kh("w1"), &pins(), &c1).await);
    assert!(until(2000, || n2.direct_state(&kh("w1")).is_none()).await);
    // the adaptor above it reports the same, and its payload takes the relay
    let inboxes = Inboxes::default();
    let serving: Arc<dyn Serving> = LocalNode::new(n1.clone(), inboxes.clone());
    let p1 = infra("w1", &n1, &serving, &inboxes);
    assert!(
        !p1.courier.offer(kh("w2")).await,
        "no offer for a peer it may not reach"
    );
    assert!(!p1.reachable.holds(&kh("w2")));
}

/// A light client whose direct path binds by what its own horizon view
/// holds (`light-client-requirements.md` §4.2), presenting `credential`
/// where it is a delegated desktop.
fn light_holding(
    name: &'static str,
    _node: &Arc<LiveNode>,
    serving: &Arc<dyn Serving>,
    inboxes: &Inboxes,
    credential: Option<Arc<rhtn_transport::tls::Credential>>,
) -> Party {
    let inlet = Inlet::default();
    // the gate is the contact rule (design §12.6.3): a party this client
    // holds a contact for may be dialled, and a path opens to one that
    // holds this client — read from the client's own table, bound once
    // the client exists
    let slot: Arc<std::sync::Mutex<Option<rhtn_adaptors::actor::Handle>>> = Arc::default();
    let gate: Gate = {
        let slot = slot.clone();
        Arc::new(move |peer| {
            let peer = *peer;
            match slot.lock().unwrap().clone() {
                Some(h) => h.with_blocking(move |c| c.store.contacts.contains_key(&peer)),
                None => false,
            }
        })
    };
    let reachable_cell: Arc<std::sync::Mutex<Option<Reachable>>> = Arc::default();
    // the client first, so its view is what the socket binds by
    let handle = {
        let cell = reachable_cell.clone();
        let placeholder = Reachable::default();
        *cell.lock().unwrap() = Some(placeholder.clone());
        spawn_client(name, Config::default(), placeholder)
    };
    *slot.lock().unwrap() = Some(handle.clone());
    let mut binding = rhtn_transport::bind::Binding::default().with_held(Arc::new(handle.clone()));
    if let Some(c) = &credential {
        binding = binding.with_credential(c.clone());
    }
    let direct = LightDirect::bind(
        rhtn_transport::tls::Party::of(Arc::new(id(name))),
        pins(),
        binding,
        Reachable::default(),
        loopback(),
        None,
        None,
        gate,
        inlet.inbound(),
        Control::none(),
    )
    .expect("bound");
    let reachable = direct.reachable();
    let (courier, app) = Courier::new(handle.clone(), Arc::new(direct));
    courier.serve_also(serving.clone());
    inlet.bind(courier.inbound());
    inboxes.host(kh(name), courier.inbound_via(serving.me()));
    Party {
        handle,
        courier,
        app,
        reachable,
    }
}

// acceptance: TOP-43
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn top_43_a_light_client_holds_delegations_and_binds_a_direct_peer_by_one() {
    use rhtn_crypto::delegation::issue;
    use rhtn_transport::tls::Credential;
    // carol and w1 adopted under bob and each other's contact; w1 runs
    // a delegated desktop under key k
    let mut scene = Scene::new();
    scene.adopt("carol", "bob", "bob", &[0]);
    scene.adopt("w1", "bob", "bob", &[1]);
    let node = live_node("bob", scene.table("bob", &["bob"]), "bob", &[]);
    let inboxes = Inboxes::default();
    let serving: Arc<dyn Serving> = LocalNode::new(node.clone(), inboxes.clone());
    // the earlier credential's window closed a minute ago; the later one,
    // opening then, is the one in force by the wall clock the bind reads
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let t = now - 172_800 - 60;
    let w1 = id("w1");
    let desktop_key = Arc::new(Credential::from_seed(&[41; 32], kh("w1")));
    let d1 = issue(&w1, &desktop_key.public(), t);
    let d2 = issue(&w1, &desktop_key.public(), t + 172_800);
    desktop_key
        .add(std::slice::from_ref(&w1.public), &d2)
        .unwrap();
    let carol = light_holding("carol", &node, &serving, &inboxes, None);
    let mut desktop = light_holding("w1", &node, &serving, &inboxes, Some(desktop_key.clone()));
    hold(&carol, "w1");
    hold(&desktop, "carol");
    carol.courier.attach(vec![kh("w1")]).await;
    desktop.courier.attach(vec![kh("carol")]).await;
    carol.courier.sweep(vec![kh("w1")]).await;
    // A's view holds the neighbourhood the node pushed: the adoptions that
    // place w1 inside it
    let records: Vec<Vec<u8>> = scene.records.iter().map(|r| r.bytes.clone()).collect();
    carol
        .handle
        .with(move |c| {
            let known = c.known.clone();
            for r in &records {
                c.horizon.ingest(r, &known);
            }
            assert!(c.horizon.distance(&kh("w1")).is_some(), "w1 is placed");
        })
        .await;
    // N pushes D's delegation, then a later one over the same key: A's
    // horizon view holds one, the later
    let (a, b) = (d1.clone(), d2.clone());
    let (first, second, held, newest) = carol
        .handle
        .with(move |c| {
            let known = c.known.clone();
            let first = c.horizon.ingest_delegation(&a, &known);
            let second = c.horizon.ingest_delegation(&b, &known);
            (
                first,
                second,
                c.horizon.delegations(),
                c.horizon.delegation(&kh("w1")).map(|d| d.not_before),
            )
        })
        .await;
    assert_eq!(
        (first, second),
        (
            rhtn_client::horizon::Took::Applied,
            rhtn_client::horizon::Took::Applied
        )
    );
    assert_eq!(held, 1, "one delegation for D");
    assert_eq!(newest, Some(t + 172_800), "the later one");
    // and the earlier one arriving again is nothing new
    let a = d1.clone();
    assert_eq!(
        carol
            .handle
            .with(move |c| {
                let known = c.known.clone();
                c.horizon.ingest_delegation(&a, &known)
            })
            .await,
        rhtn_client::horizon::Took::Duplicate
    );
    // A dials D's desktop on the direct path: the key it presents, k, is
    // bound to D from the held delegation before any frame arrives, and
    // the desktop's own socket binds A by her pinned member
    assert!(carol.courier.offer(kh("w1")).await);
    assert!(
        until(4000, || carol.reachable.holds(&kh("w1"))
            && desktop.reachable.holds(&kh("carol")))
        .await,
        "both hold the path"
    );
    carol
        .courier
        .send(kh("w1"), KIND_ARCHIVE_REQUEST, archive_request("w1"))
        .await
        .expect("sent");
    let (from, d) = next(&mut desktop.app, 3000).await.expect("delivered");
    assert_eq!(from, kh("carol"));
    assert!(served(&d), "{d:?}");
}

/// A light client whose direct path runs the control streams off its own
/// kernel (`wire-format.md` §9.1): it introduces itself on a dial and
/// takes a dialler's introduction as a cold call.  `forget` names the parties this
/// client is to know nothing of — neither pinned nor among what it
/// verifies by — which is what a client restored from its phrase is to
/// everybody.
fn light_with(
    name: &'static str,
    serving: &Arc<dyn Serving>,
    inboxes: &Inboxes,
    forget: &[&str],
) -> (Party, LightDirect) {
    let inlet = Inlet::default();
    let slot: Arc<std::sync::Mutex<Option<rhtn_adaptors::actor::Handle>>> = Arc::default();
    let gate: Gate = {
        let slot = slot.clone();
        Arc::new(move |peer| {
            let peer = *peer;
            match slot.lock().unwrap().clone() {
                Some(h) => h.with_blocking(move |c| c.store.contacts.contains_key(&peer)),
                None => false,
            }
        })
    };
    let pins = rhtn_transport::tls::Pins::new();
    for n in NAMES {
        if !forget.contains(&n) {
            pins.pin_identity(&id(n).public);
        }
    }
    let control = {
        let (s1, s2) = (slot.clone(), slot.clone());
        Control {
            introduce: Arc::new(move || {
                let h = s1.lock().unwrap().clone();
                Box::pin(async move {
                    match h {
                        Some(h) => h.with(|c| c.own_introduction().ok()).await,
                        None => None,
                    }
                })
            }),
            introduced: Arc::new(move |from, bytes| {
                let h = s2.lock().unwrap().clone();
                Box::pin(async move {
                    match h {
                        Some(h) => {
                            h.with(move |c| {
                                c.known.iter().any(|k| k.keyhash == from)
                                    || c.take_cold_introduction(&from, &bytes)
                            })
                            .await
                        }
                        None => false,
                    }
                })
            }),
            file_serve: None,
        }
    };
    let direct = LightDirect::bind(
        rhtn_transport::tls::Party::of(Arc::new(id(name))),
        pins,
        Default::default(),
        Reachable::default(),
        loopback(),
        None,
        None,
        gate,
        inlet.inbound(),
        control,
    )
    .expect("bound");
    let reachable = direct.reachable();
    let handle = spawn_client(name, Config::default(), reachable.clone());
    let gone: Vec<Keyhash> = forget.iter().map(|n| kh(n)).collect();
    handle.with_blocking(move |c| c.known.retain(|k| !gone.contains(&k.keyhash)));
    *slot.lock().unwrap() = Some(handle.clone());
    let (courier, app) = Courier::new(handle.clone(), Arc::new(direct.clone()));
    courier.serve_also(serving.clone());
    inlet.bind(courier.inbound());
    inboxes.host(kh(name), courier.inbound_via(serving.me()));
    (
        Party {
            handle,
            courier,
            app,
            reachable,
        },
        direct,
    )
}

/// **A dialler the acceptor cannot bind presents its introduction first on
/// the connection, is taken as a cold call, and is asked for nothing
/// more** (`wire-format.md` §9.1, §7.10.1; author, 2026-10-30: no node is
/// needed for a recovery).  Bob knows nothing of alice — not pinned, not
/// among what he verifies by — and holds no node.  Alice, holding bob as
/// a contact, dials his socket: the handshake presents a key bob binds by
/// nothing, her introduction follows on the first control stream, bob
/// takes it, pins her and holds the path; and the application payload
/// she sends on it, a kind and its bytes with no seal around them,
/// reaches his application as hers. The introduction is all the path
/// needed: nothing else was asked of either side or of any node.
// acceptance: TRN-29
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_stranger_that_introduces_itself_on_the_dial_is_held_and_asked_for_nothing_more() {
    let inboxes = Inboxes::default();
    let nobody = Counting::over(Arc::new(rhtn_adaptors::serving::Nobody));
    let serving: Arc<dyn Serving> = nobody.clone();
    let (bob, bob_direct) = light_with("bob", &serving, &inboxes, &["alice"]);
    let (alice, alice_direct) = light_with("alice", &serving, &inboxes, &[]);
    hold(&alice, "bob");
    assert!(
        !bob.handle
            .with_blocking(|c| c.known.iter().any(|k| k.keyhash == kh("alice"))),
        "bob has never heard of alice"
    );
    // bob's gate would gather nothing for a stranger, so alice is handed
    // his host address as a candidate exchange would carry it
    let cand = rhtn_transport::traversal::Candidate {
        kind: rhtn_transport::traversal::CandidateKind::Host,
        addr: bob_direct.addr().expect("bound"),
    };
    assert!(
        alice_direct.open(kh("bob"), vec![cand]).await,
        "alice holds the path: bob took her introduction"
    );
    assert!(
        until(3000, || bob.reachable.holds(&kh("alice"))).await,
        "and so does bob"
    );
    assert!(
        bob.handle.with_blocking(|c| c
            .store
            .contacts
            .get(&kh("alice"))
            .is_some_and(|c| c.encryption_key.is_some())),
        "alice is a contact of bob's now, by the cold call, her encryption \
         key with her: the introduction carries everything a reply needs"
    );
    // application payload on the path: `uint kind || bytes`, the transport
    // the only seal (`wire-format.md` §7.10.1)
    assert!(
        alice_direct
            .deliver(
                kh("bob"),
                rhtn_client::payload::wrap(KIND_APPLICATION, b"with nothing between us"),
            )
            .await,
        "delivered on the path alice holds"
    );
    let mut bob = bob;
    let (from, d) = next(&mut bob.app, 5000).await.expect("delivered");
    assert_eq!(
        from,
        kh("alice"),
        "attributed to the dialler the path bound"
    );
    assert!(
        matches!(&d, Dispatched::Application { bytes, .. } if bytes == b"with nothing between us"),
        "{d:?}"
    );
    // **asked for nothing more**: no node exists here, and nothing was put
    // to one as nobody either — no fetch, no submission
    assert_eq!(nobody.relayed(), 0);
    assert_eq!(nobody.asked(), 0, "no node was asked anything");
}

// functional: PAY-017
// acceptance: TRV-12
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn candidates_handed_over_on_the_ceremony_s_own_interfaces_open_the_direct_path() {
    // alice and w1 are served by bob and **neither has written to the
    // other**: no offer has ridden the relay, no payload has moved, and
    // the only thing between them is that they are standing in the same
    // room (design §12.6.3)
    let mut scene = Scene::new();
    scene.adopt("alice", "bob", "bob", &[0]);
    scene.adopt("w1", "bob", "bob", &[1]);
    let node = live_node("bob", scene.table("bob", &["bob"]), "bob", &[]);
    let inboxes = Inboxes::default();
    let counting = Counting::over(LocalNode::new(node.clone(), inboxes.clone()));
    let serving: Arc<dyn Serving> = counting.clone();
    // **`light_with`, so each introduces itself on the path it dials**:
    // two parties who have never written to each other open one without
    // the node being asked for anything at all
    let (alice, _alice_direct) = light_with("alice", &serving, &inboxes, &[]);
    let (mut w1, _w1_direct) = light_with("w1", &serving, &inboxes, &[]);
    hold(&alice, "w1");
    hold(&w1, "alice");

    // the ceremony, by hand as `conversation.rs` drives it: what fixes the
    // id both carriages are anchored to.  **The local interface is the
    // test's own hands**, which is what it is on the bench as well — the
    // shell carries opaque bytes and this crate never learns which bearer
    // moved them (`client::local`)
    let ia = alice
        .handle
        .with_blocking(|c| c.begin(Some(kh("w1")), vec![], true))
        .expect("alice begins");
    let ib = w1
        .handle
        .with_blocking(|c| c.begin(Some(kh("alice")), vec![], false))
        .expect("w1 begins");
    let cid_a = alice
        .handle
        .with_blocking(move |c| c.take_intent(kh("w1"), &ib))
        .expect("alice takes w1's intent");
    let cid_b = w1
        .handle
        .with_blocking(move |c| c.take_intent(kh("alice"), &ia))
        .expect("w1 takes alice's intent");
    assert_eq!(cid_a, cid_b, "one ceremony");

    // nothing has gone through the node for the sake of the direct path,
    // and the count is taken here so the assertion below is about the
    // handover and not about whatever attaching cost
    let before = counting.relayed();

    // each side gathers its own candidates and seals them to this
    // ceremony; the bearer carries the sealed bytes across
    let mine = alice
        .courier
        .offer_bytes(kh("w1"))
        .await
        .expect("alice gathers candidates");
    let bare = mine.clone();
    let carriage_a = alice
        .handle
        .with_blocking(move |c| c.candidate_carriage(mine))
        .expect("alice seals hers");
    let theirs = w1
        .courier
        .offer_bytes(kh("alice"))
        .await
        .expect("w1 gathers candidates");
    let carriage_b = w1
        .handle
        .with_blocking(move |c| c.candidate_carriage(theirs))
        .expect("w1 seals its own");
    let hers = w1
        .handle
        .with_blocking(move |c| c.take_candidate_carriage(&carriage_a))
        .expect("w1 opens alice's");
    let its = alice
        .handle
        .with_blocking(move |c| c.take_candidate_carriage(&carriage_b))
        .expect("alice opens w1's");
    assert_eq!(hers, bare, "what came out is the array that went in");

    // alice dials w1 at the candidates w1 handed her, and the path opens
    // without the node being asked for anything
    assert!(
        alice.courier.open_offered(kh("w1"), &its).await,
        "alice opens the path w1's candidates name"
    );
    assert!(
        until(4000, || alice.reachable.holds(&kh("w1"))
            && w1.reachable.holds(&kh("alice")))
        .await,
        "both hold the path"
    );
    assert_eq!(
        counting.relayed(),
        before,
        "the candidates crossed the bearer: the serving node carried none of them"
    );

    // and what the two now say to each other directly takes that path
    alice
        .courier
        .send(kh("w1"), KIND_ARCHIVE_REQUEST, archive_request("w1"))
        .await
        .expect("sent");
    let (from, d) = next(&mut w1.app, 3000).await.expect("delivered");
    assert_eq!(from, kh("alice"));
    assert!(served(&d), "{d:?}");
    assert_eq!(
        counting.relayed(),
        before,
        "nothing of this was relayed either"
    );

    // **open nothing from candidates that did not come from the party they
    // name** (`light-client-requirements.md` §4): the bare array is what a
    // relay carries, and handed to the anchored intake it is not a
    // carriage at all
    assert!(
        alice
            .handle
            .with_blocking(move |c| c.take_candidate_carriage(&bare))
            .is_err(),
        "an unsealed array is not an anchored handover"
    );
}

// acceptance: TRV-13
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn nothing_else_is_taken_as_local_and_no_local_carriage_travels_the_network() {
    // **The property is unenforceable against a peer** (design §1.1,
    // `wire-format.md` §14.1): what is checked here is this
    // implementation's own two paths, which is all the MUST can bind.
    let mut scene = Scene::new();
    scene.adopt("alice", "bob", "bob", &[0]);
    scene.adopt("w1", "bob", "bob", &[1]);
    scene.adopt("w2", "bob", "bob", &[2]);
    let node = live_node("bob", scene.table("bob", &["bob"]), "bob", &[]);
    let inboxes = Inboxes::default();
    let counting = Counting::over(LocalNode::new(node.clone(), inboxes.clone()));
    let serving: Arc<dyn Serving> = counting.clone();
    let alice = light("alice", &node, &serving, &inboxes);
    let w1 = light("w1", &node, &serving, &inboxes);
    let w2 = light("w2", &node, &serving, &inboxes);
    hold(&alice, "w1");
    hold(&w1, "alice");

    let ia = alice
        .handle
        .with_blocking(|c| c.begin(Some(kh("w1")), vec![], true))
        .expect("alice begins");
    let ib = w1
        .handle
        .with_blocking(|c| c.begin(Some(kh("alice")), vec![], false))
        .expect("w1 begins");
    alice
        .handle
        .with_blocking(move |c| c.take_intent(kh("w1"), &ib))
        .expect("alice takes w1's intent");
    w1.handle
        .with_blocking(move |c| c.take_intent(kh("alice"), &ia))
        .expect("w1 takes alice's intent");

    let bare = alice
        .courier
        .offer_bytes(kh("w1"))
        .await
        .expect("alice gathers candidates");
    let sealed = {
        let b = bare.clone();
        alice
            .handle
            .with_blocking(move |c| c.candidate_carriage(b))
            .expect("alice seals hers")
    };

    // **Nothing is treated as locally delivered that did not arrive on a
    // local interface.**  What the network carries is the bare array
    // (`KIND_CANDIDATES`); the anchored intake refuses it, so an address
    // that came over the wide-area network cannot present itself as one
    // handed across a room.
    let b = bare.clone();
    assert!(
        w1.handle
            .with_blocking(move |c| c.take_candidate_carriage(&b))
            .is_err(),
        "a bare array is not an anchored handover"
    );

    // **And the claim is checked, not taken**: w2 was in no ceremony with
    // alice, so alice's carriage does not open for it — the per-ceremony
    // key separates the two before any anchor is compared.
    let s = sealed.clone();
    assert!(
        w2.handle
            .with_blocking(move |c| c.take_candidate_carriage(&s))
            .is_err(),
        "a carriage from a ceremony this client was not in is refused"
    );

    // **No local interface is carried remotely.**  The anchored object has
    // no kind of its own on the wire and nothing dials from it: a shell
    // that pushed one over the network — the "pair remotely" §14.1 names —
    // would be bridging nothing, rather than silently converting the
    // ceremony's guarantees into assumptions.
    assert!(
        !alice.courier.open_offered(kh("w1"), &sealed).await,
        "the local carriage opens no path when it arrives as candidates"
    );
    assert!(
        !w1.reachable.holds(&kh("alice")) && !alice.reachable.holds(&kh("w1")),
        "and no path was opened by any of it"
    );
    assert_eq!(counting.relayed(), 0, "none of this went through the node");
}

// functional: SES-017
/// **A payload goes over the tab serving the address the last message
/// came by** (design §12.9; SES-017): carol holds a session with bob's
/// node and a tab to alice's; w1 has an address in both subnets. Before
/// anything of w1's has arrived, carol's first message floods — and the
/// tab carries it, alice's node being the one known with an address. An
/// arrival by alice's node makes that the way back.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_payload_goes_over_the_tab_serving_the_address_the_last_message_came_by() {
    let mut scene = Scene::new();
    scene.adopt("carol", "bob", "bob", &[0]);
    scene.adopt("w1", "bob", "bob", &[1]);
    scene.adopt("w1", "alice", "alice", &[0]);
    // and carol has one there too, which is what her tab serves
    scene.adopt("carol", "alice", "alice", &[1]);
    let node = live_node("bob", scene.table("bob", &["bob"]), "bob", &[]);
    let other = live_node("alice", scene.table("alice", &["alice"]), "alice", &[]);
    // **two nodes, each delivering what it holds a key for**: a seal opens
    // under the node it was sealed to, so each node hosts its own view of
    // the clients it serves
    let inboxes = Inboxes::default();
    let tab_inboxes = Inboxes::default();
    let primary = Counting::over(LocalNode::new(node.clone(), inboxes.clone()));
    let tab = Counting::over(LocalNode::new(other.clone(), tab_inboxes.clone()));
    let serving: Arc<dyn Serving> = primary.clone();
    let mut carol = light_refusing("carol", &serving, &inboxes);
    let mut w1 = light("w1", &node, &serving, &inboxes);
    hold(&w1, "carol");
    hold(&carol, "w1");
    // what carol's horizon knows of w1: both addresses, as the records say
    let recs: Vec<Vec<u8>> = scene.records.iter().map(|r| r.bytes.clone()).collect();
    carol.handle.with_blocking(move |c| {
        for r in &recs {
            c.horizon.ingest(r, &ids());
        }
    });
    carol.courier.attach(vec![kh("w1")]).await;
    w1.courier.attach(vec![kh("carol")]).await;
    // the tab: alice's node, known with an address and serving carol there
    let tab_serving: Arc<dyn Serving> = tab.clone();
    carol.courier.serve_also(tab_serving);
    let point = rhtn_transport::session::NetworkPoint::new([127, 0, 0, 1], Some(7301));
    let rec = rhtn_node::resolution::endpoint_record(
        &id("alice"),
        std::slice::from_ref(&point),
        rhtn_archive::tx::Seqno {
            series: 1,
            counter: 1,
        },
    );
    let w1_rec = rec.clone();
    carol.handle.with_blocking(move |c| {
        c.take_endpoint(&rec).expect("alice's address taken");
        c.serve_at(kh("alice"), kh("alice"));
    });
    // and w1's: both of carol's addresses, alice's node known by address,
    // and w1's own address there served by it
    let recs: Vec<Vec<u8>> = scene.records.iter().map(|r| r.bytes.clone()).collect();
    w1.handle.with_blocking(move |c| {
        for r in &recs {
            c.horizon.ingest(r, &ids());
        }
        c.take_endpoint(&w1_rec).expect("alice's address taken");
        c.serve_at(kh("alice"), kh("alice"));
    });
    // carol and w1 each have an address alice's node serves: what it
    // holds for them it delivers as itself, and w1 reaches it by a tab of
    // its own
    tab_inboxes.host(kh("carol"), carol.courier.inbound_via(kh("alice")));
    tab_inboxes.host(kh("w1"), w1.courier.inbound_via(kh("alice")));
    let w1_tab: Arc<dyn Serving> = tab.clone();
    w1.courier.serve_also(w1_tab);

    carol.courier.sweep(vec![kh("w1")]).await;

    // a first message: nothing of w1's has arrived, so every address is
    // tried, and the one with a node known by address is the tab's
    let (p0, t0) = (primary.relayed(), tab.relayed());
    carol
        .courier
        .send(kh("w1"), KIND_APPLICATION, b"first".to_vec())
        .await
        .expect("sent");
    let (from, d) = next(&mut w1.app, 3000).await.expect("delivered");
    assert_eq!(from, kh("carol"));
    assert!(
        matches!(&d, Dispatched::Application { bytes, .. } if bytes == b"first"),
        "{d:?}"
    );
    assert!(tab.relayed() > t0, "the tab carried the first message");
    assert_eq!(primary.relayed(), p0, "the serving node did not");

    // w1 answers; it arrives by the tab, which is where the next goes
    w1.courier
        .send(kh("carol"), KIND_APPLICATION, b"back".to_vec())
        .await
        .expect("sent");
    let (from, _) = next(&mut carol.app, 3000).await.expect("delivered");
    assert_eq!(from, kh("w1"));
    assert_eq!(
        carol.handle.with_blocking(|c| c.last_from(&kh("w1"))),
        Some(kh("alice")),
        "the subnet the message came by is recorded"
    );
    let (p1, t1) = (primary.relayed(), tab.relayed());
    carol
        .courier
        .send(kh("w1"), KIND_APPLICATION, b"again".to_vec())
        .await
        .expect("sent");
    let (_, d) = next(&mut w1.app, 3000).await.expect("delivered");
    assert!(
        matches!(&d, Dispatched::Application { bytes, .. } if bytes == b"again"),
        "{d:?}"
    );
    assert_eq!(tab.relayed(), t1 + 1, "one carry, over the tab");
    assert_eq!(primary.relayed(), p1);
}
