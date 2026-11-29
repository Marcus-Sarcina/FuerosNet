//! The kernel a shell binds to, over real nodes: failover driven inside
//! it, the status a screen reads, the sibling list kept across a restart,
//! and a cold start from that list with the serving node dark.

mod common;

use common::*;
use rhtn_ffi::client::Participant;
use rhtn_ffi::device::*;
use rhtn_ffi::net::{Event, Status};
use rhtn_ffi::types::*;
use rhtn_node::resolution::{AnchorTable, Ingestion};
use rhtn_node::runtime::LiveNode;
use rhtn_transport::session::NetworkPoint;
use std::sync::{Arc, Mutex};

/// A phone with nothing to measure and app-private storage.
#[derive(Default)]
struct Shell {
    store: Mutex<std::collections::BTreeMap<String, Vec<u8>>>,
}

impl Camera for Shell {
    fn capture(&self, _: Ask) -> Vec<u8> {
        vec![7; 64]
    }

    fn probe(&self) -> Vec<u8> {
        vec![7; 64]
    }
}
impl Clock for Shell {
    fn now_ms(&self) -> u64 {
        SIM_EPOCH * 1000
    }
    fn wait_ms(&self, _: u64) {}
}
impl Random for Shell {
    fn fill(&self, n: u32) -> Vec<u8> {
        let mut out = Vec::with_capacity(n as usize);
        while out.len() < n as usize {
            out.extend_from_slice(&rhtn_transport::tls::random_bytes::<64>());
        }
        out.truncate(n as usize);
        out
    }
}
impl Operator for Shell {
    fn ask(&self, _: String) -> bool {
        true
    }
}
impl Notices for Shell {
    fn told(&self, _: Told) {}
}
impl Storage for Shell {
    fn read(&self, name: String) -> Option<Vec<u8>> {
        self.store.lock().unwrap().get(&name).cloned()
    }
    fn write(&self, name: String, bytes: Vec<u8>) -> bool {
        self.store.lock().unwrap().insert(name, bytes);
        true
    }
    // this shell keeps no threads: nothing is appended through it
    fn append(&self, _: String, _: Vec<u8>) -> bool {
        false
    }
    fn size(&self, _: String) -> u64 {
        0
    }
    fn read_at(&self, _: String, _: u64, _: u32) -> Option<Vec<u8>> {
        None
    }
}

impl Custody for Shell {
    // unsealed by declaration: this fixture's assertions read the store's
    // bytes as the kernel wrote them
    fn key(&self) -> Option<Vec<u8>> {
        None
    }
    fn keep(&self, _key: Vec<u8>) -> bool {
        false
    }
    fn unsealed(&self) -> bool {
        true
    }
}

fn platform_of(s: Arc<Shell>) -> Arc<Platform> {
    Arc::new(Platform {
        camera: s.clone(),
        clock: s.clone(),
        random: s.clone(),
        operator: s.clone(),
        notices: s.clone(),
        storage: s.clone(),
        custody: s,
        diagnostics: Arc::new(Silent),
        engine: None,
    })
}

/// No sessions at all: for a view that is only being set up.
struct Quiet;
impl rhtn_node::Adjacency for Quiet {
    fn peers(&self) -> Vec<rhtn_archive::Keyhash> {
        Vec::new()
    }
    fn send(&self, _: &rhtn_archive::Keyhash, _: u64, _: &[u8]) {}
    fn request(&self, _: &rhtn_archive::Keyhash, _: u64, _: &[u8]) -> bool {
        false
    }
}

fn anchors() -> AnchorTable {
    AnchorTable::new(0, Ingestion::UnverifiedGossip)
}

fn material(n: &str) -> Vec<u8> {
    id(n).public.key_material()
}

/// The same, as the model carries an id.
fn id32(n: &str) -> [u8; 32] {
    idv(n).try_into().expect("32 bytes")
}

fn idv(n: &str) -> Vec<u8> {
    kh(n).to_vec()
}

/// Failover is the kernel's (`light-client-requirements.md` §4): three
/// missed intervals move the session to the sibling the serving node
/// named, with nothing asked of the shell, which reads the change as
/// events and then as the status; the list is written with the state, and
/// a fresh process whose serving node is dark attaches to the sibling from
/// it, cold; a list that does not load whole is no list.
// acceptance: DMN-13
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_kernel_fails_over_to_the_named_sibling_and_starts_cold_from_the_list_it_kept() {
    let _serial = serial().await;
    // R (alice2) is the root; N (bob) and S (carol) are its infra
    // children, so siblings; alice is a light client under N
    let mut sg = Signers::new();
    let a_n = sg.adopt("bob", "alice2", "alice2", &[0], 1);
    let a_s = sg.adopt("carol", "alice2", "alice2", &[1], 2);
    let a_c = sg.adopt("alice", "bob", "alice2", &[0, 0], 3);
    let infra = ["alice2", "bob", "carol"];
    let records = [&a_n, &a_s, &a_c];
    let s_view = view_of(
        "carol",
        table_of("carol", &sg, &records, &infra),
        "alice2",
        &[1],
        sg.clock,
    );
    let s = LiveNode::start(node_cfg("carol", 1), s_view, ids(), anchors());
    let mut n_view = view_of(
        "bob",
        table_of("bob", &sg, &records, &infra),
        "alice2",
        &[0],
        sg.clock,
    );
    n_view.set_slot(0, Some(kh("alice")), sg.clock);
    n_view.attached.insert(kh("alice"));
    // N holds S's endpoint record: what makes S a sibling it can name with
    // an address, which is the only kind the ack carries
    let s_record = rhtn_node::resolution::endpoint_record(
        &id("carol"),
        &[NetworkPoint::from_socket(s.addr).unwrap()],
        rhtn_archive::tx::Seqno {
            series: 1,
            counter: 1,
        },
    );
    n_view.take_object(
        &Quiet,
        &kh("carol"),
        rhtn_node::store::KIND_ENDPOINT_RECORD,
        &s_record,
        &ids(),
    );
    // and then N goes silent: its heartbeats (frame type 3) are dropped on
    // the way out, so alice misses three one-second intervals
    let mut n_cfg = node_cfg("bob", 1);
    n_cfg.filter = Some(drop_heartbeats());
    let n = LiveNode::start(n_cfg, n_view, ids(), anchors());
    let n_addr = n.addr.to_string();
    let known: Vec<Vec<u8>> = ["alice", "bob", "carol", "alice2"]
        .iter()
        .map(|x| material(x))
        .collect();
    let seeds = |name: &str| {
        let mut b =
            rhtn_codec::cose::sha256(format!("rhtn-test-vectors:{name}:ed25519-seed").as_bytes())
                .to_vec();
        b.extend_from_slice(&rhtn_codec::cose::sha256(
            format!("rhtn-test-vectors:{name}:ml-dsa-65-seed").as_bytes(),
        ));
        b
    };
    let shell = Arc::new(Shell::default());
    let start = |shell: Arc<Shell>| {
        let (known, seeds) = (known.clone(), seeds("alice"));
        tokio::task::spawn_blocking(move || {
            Participant::start(seeds, known, platform_of(shell)).expect("starts")
        })
    };
    let alice = Arc::new(start(shell.clone()).await.unwrap());
    assert_eq!(alice.status(), Status::Detached);
    let a = {
        let (q, addr) = (alice.clone(), n_addr.clone());
        tokio::task::spawn_blocking(move || q.attach(idv("bob"), vec![addr], vec![]))
            .await
            .unwrap()
            .expect("attaches to N")
    };
    assert!(a.primary, "in N's subtree");
    assert_eq!(
        alice.status(),
        Status::Attached {
            serving: id32("bob"),
            primary: true
        }
    );
    let list = shell
        .read("siblings".into())
        .expect("the list N pushed is written");
    assert_eq!(
        rhtn_transport::session::decode_sibling_update(&list, &[9u8; 32])
            .unwrap()
            .iter()
            .map(|r| r.keyhash)
            .collect::<Vec<_>>(),
        vec![kh("carol")],
        "S, with its address and material"
    );

    // a cold start from that list: a second process, N's address answering
    // nothing, attaches to S from what the first run kept, never having
    // held a session itself
    {
        let q = alice.clone();
        tokio::task::spawn_blocking(move || q.detach())
            .await
            .unwrap()
            .expect("detaches");
    }
    drop(alice);
    let alice2 = Arc::new(start(shell.clone()).await.unwrap());
    let a = {
        let q = alice2.clone();
        tokio::task::spawn_blocking(move || {
            q.attach(idv("bob"), vec!["127.0.0.1:1".into()], vec![])
        })
        .await
        .unwrap()
        .expect("attaches to the cached sibling, cold")
    };
    assert_eq!(a.serving, idv("carol"));
    assert!(!a.primary, "degraded, and the shell is told so");
    assert_eq!(
        alice2.status(),
        Status::Attached {
            serving: id32("carol"),
            primary: false
        }
    );
    {
        let q = alice2.clone();
        tokio::task::spawn_blocking(move || q.detach())
            .await
            .unwrap()
            .expect("detaches");
    }
    drop(alice2);

    // back on N, from the same storage, for the failover N's silence
    // forces
    let alice = Arc::new(start(shell.clone()).await.unwrap());
    {
        let (q, addr) = (alice.clone(), n_addr.clone());
        tokio::task::spawn_blocking(move || q.attach(idv("bob"), vec![addr], vec![]))
            .await
            .unwrap()
            .expect("attaches to N again");
    }

    // the failover happens inside the kernel; the shell sees it as events
    // and then as the status
    let next = |p: Arc<Participant>| tokio::task::spawn_blocking(move || p.next_event(15_000));
    assert_eq!(
        next(alice.clone()).await.unwrap(),
        Some(Event::Connection(Status::Reconnecting {
            from: id32("bob")
        })),
        "judged unreachable after three missed intervals"
    );
    assert_eq!(
        next(alice.clone()).await.unwrap(),
        Some(Event::Connection(Status::Attached {
            serving: id32("carol"),
            primary: false
        })),
        "landed on S, degraded: alice is not in S's subtree"
    );
    assert_eq!(
        alice.status(),
        Status::Attached {
            serving: id32("carol"),
            primary: false
        }
    );
    assert!(alice.attached());
    // the degraded session carries traffic: maintenance is a conversation
    // with the node now serving
    {
        let q = alice.clone();
        tokio::task::spawn_blocking(move || q.maintain())
            .await
            .unwrap()
            .expect("maintains on S");
    }
    {
        let q = alice.clone();
        tokio::task::spawn_blocking(move || q.detach())
            .await
            .unwrap()
            .expect("detaches");
    }
    assert_eq!(alice.status(), Status::Detached);
    drop(alice);

    // a list that does not load whole is no list: with it damaged and N
    // dark, the attach is refused and says why
    let broken = Arc::new(Shell::default());
    broken.write("siblings".into(), b"\xa1\x01\x81\x00".to_vec());
    let alice3 = Arc::new(start(broken).await.unwrap());
    let e = {
        let q = alice3.clone();
        tokio::task::spawn_blocking(move || {
            q.attach(idv("bob"), vec!["127.0.0.1:1".into()], vec![])
        })
        .await
        .unwrap()
        .expect_err("nothing to fail over to")
    };
    assert!(e.reason().contains("no cached siblings"), "{e}");
    assert_eq!(alice3.status(), Status::Detached);
    let _ = (n, s);
}

/// The direct path is joined behind the boundary (design §14.1.1,
/// `light-client-requirements.md` §5): two clients of one node that hold
/// each other as contacts open it from their own sends and the node relays
/// none of what follows; the person's override holds in both directions,
/// and the catalog sweep rides the same session.
// acceptance: DMN-13
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_kernel_joins_the_direct_path_honours_the_override_and_sweeps_the_catalog() {
    let _serial = serial().await;
    // alice and carol are light clients under bob, siblings in its subtree
    // and inside each other's horizon; w1 is under w2, outside it
    let mut sg = Signers::new();
    let a_a = sg.adopt("alice", "bob", "bob", &[0], 1);
    let a_c = sg.adopt("carol", "bob", "bob", &[1], 2);
    let a_w = sg.adopt("w1", "w2", "w2", &[0], 3);
    let records = [&a_a, &a_c, &a_w];
    let mut view = view_of(
        "bob",
        table_of("bob", &sg, &records, &["bob", "w2"]),
        "bob",
        &[],
        sg.clock,
    );
    view.set_slot(0, Some(kh("alice")), sg.clock);
    view.set_slot(1, Some(kh("carol")), sg.clock);
    view.attached.insert(kh("alice"));
    view.attached.insert(kh("carol"));
    // bob serves one catalog entry: a resource of alice's, registered by
    // her
    let entry = rhtn_archive::catalog::CatalogEntry::build(
        &id("alice"),
        &rhtn_archive::catalog::EntryFields {
            resource: kh("w1"),
            service_type: "_rhtn-files._tcp".into(),
            instance: "alice's files".into(),
            endpoint: b"files.alice.example:4433".to_vec(),
            connect_scope: None,
            metadata: None,
            data_practice: Some(0),
        },
    );
    let registration = rhtn_archive::catalog::ResourceRegistration {
        entry,
        scope: None,
        nonce: [9; 16],
    }
    .encode();
    assert!(
        view.catalog
            .register(&ids(), &kh("alice"), &registration)
            .is_some(),
        "registered"
    );
    let n = LiveNode::start(node_cfg("bob", 30), view, ids(), anchors());
    for r in records {
        n.originate_transaction(&r.bytes);
    }
    // bob's store holds the records its table folded, so the shape reaches
    // the clients it serves at attach and their horizons place each other
    for r in records {
        n.originate_transaction(&r.bytes);
    }
    let n_addr = n.addr.to_string();
    let known: Vec<Vec<u8>> = ["alice", "bob", "carol", "w1", "w2"]
        .iter()
        .map(|x| material(x))
        .collect();
    let seeds = |name: &str| {
        let mut b =
            rhtn_codec::cose::sha256(format!("rhtn-test-vectors:{name}:ed25519-seed").as_bytes())
                .to_vec();
        b.extend_from_slice(&rhtn_codec::cose::sha256(
            format!("rhtn-test-vectors:{name}:ml-dsa-65-seed").as_bytes(),
        ));
        b
    };
    let start = |name: &'static str| {
        let (known, seeds) = (known.clone(), seeds(name));
        tokio::task::spawn_blocking(move || {
            Participant::start(seeds, known, platform_of(Arc::new(Shell::default())))
                .expect("starts")
        })
    };
    let alice = Arc::new(start("alice").await.unwrap());
    let carol = Arc::new(start("carol").await.unwrap());
    let attach = |p: Arc<Participant>, pop: Vec<Vec<u8>>| {
        let addr = n_addr.clone();
        tokio::task::spawn_blocking(move || p.attach(idv("bob"), vec![addr], pop))
    };
    attach(carol.clone(), vec![])
        .await
        .unwrap()
        .expect("carol attaches");
    attach(alice.clone(), vec![idv("carol")])
        .await
        .unwrap()
        .expect("alice attaches");
    attach(carol.clone(), vec![idv("alice")])
        .await
        .unwrap()
        .expect("carol sweeps");
    // **what bob replays is its own acts**: it countersigned both
    // adoptions, so they are its to keep and to hand a client that
    // attaches after they passed (`infra-client-requirements.md` §4.3
    // [author, 2026-09-23]), and the two clients place each other from them
    assert!(
        until(8000, || alice.distance(idv("carol")).is_some()
            && carol.distance(idv("alice")).is_some())
        .await,
        "each places the other in its horizon, from the acts bob is a party to"
    );
    assert!(!alice.direct_to(idv("carol")), "nothing offered yet");
    // **and each holds the other as a contact**, which is what licenses the
    // direct path (design §12.6.3, the contact rule of 2026-10-24): the
    // horizon places them but no longer decides it
    for (p, q) in [(&alice, &carol), (&carol, &alice)] {
        let (p, card) = (p.clone(), q.own_introduction().expect("a card"));
        tokio::task::spawn_blocking(move || p.take_introduction(card))
            .await
            .unwrap()
            .expect("each holds the other's card");
    }

    // the first send offers candidates over the relay and the path opens
    // both ways; what follows on the shell's own kind goes around the node,
    // and a direct message, kind 0, passes the recipient's node always
    // (design §14.2.2)
    let send_as = |p: Arc<Participant>, to: Vec<u8>, kind: u64, what: &'static [u8]| {
        tokio::task::spawn_blocking(move || p.send(to, kind, what.to_vec()))
    };
    let send = |p: Arc<Participant>, to: Vec<u8>, what: &'static [u8]| {
        send_as(p, to, KIND_APPLICATION, what)
    };
    const SHELL: u64 = 100;
    let next = |p: Arc<Participant>| tokio::task::spawn_blocking(move || p.next_event(5000));
    send(alice.clone(), idv("carol"), b"first")
        .await
        .unwrap()
        .expect("sent");
    assert_eq!(
        next(carol.clone()).await.unwrap(),
        Some(Event::Payload {
            from: idv("alice"),
            kind: 0,
            bytes: b"first".to_vec()
        })
    );
    assert!(
        until(4000, || alice.direct_to(idv("carol"))
            && carol.direct_to(idv("alice")))
        .await,
        "both hold the path"
    );
    let relayed = n.node.relayed();
    assert!(
        relayed >= 1,
        "the candidates and the first message went through bob"
    );
    send_as(alice.clone(), idv("carol"), SHELL, b"second")
        .await
        .unwrap()
        .expect("sent");
    assert_eq!(
        next(carol.clone()).await.unwrap(),
        Some(Event::Payload {
            from: idv("alice"),
            kind: SHELL,
            bytes: b"second".to_vec()
        })
    );
    send_as(carol.clone(), idv("alice"), SHELL, b"third")
        .await
        .unwrap()
        .expect("sent");
    assert_eq!(
        next(alice.clone()).await.unwrap(),
        Some(Event::Payload {
            from: idv("carol"),
            kind: SHELL,
            bytes: b"third".to_vec()
        })
    );
    assert_eq!(n.node.relayed(), relayed, "bob relayed none of it");
    // and a direct message, with the path held, still passes bob
    send(alice.clone(), idv("carol"), b"sealed")
        .await
        .unwrap()
        .expect("sent");
    assert_eq!(
        next(carol.clone()).await.unwrap(),
        Some(Event::Payload {
            from: idv("alice"),
            kind: 0,
            bytes: b"sealed".to_vec()
        })
    );
    assert_eq!(n.node.relayed(), relayed + 1, "sealed through bob");
    let relayed = relayed + 1;

    // the catalog: swept over the session, held with the node that served
    // it, and shown as values
    {
        let q = alice.clone();
        tokio::task::spawn_blocking(move || q.browse(idv("bob")))
            .await
            .unwrap()
            .expect("swept");
    }
    let items = alice.resources();
    assert_eq!(items.len(), 1);
    let it = &items[0];
    assert_eq!(it.node, id32("bob"));
    assert_eq!(it.resource, id32("w1"));
    assert_eq!(it.owner, id32("alice"));
    assert_eq!(it.service_type, "_rhtn-files._tcp");
    assert_eq!(it.data_practice, Some(0));
    assert!(!it.truncated && !it.stale);

    // carol leaves: the held path dies with her socket, and the next
    // message takes the fallback — through bob, queued for carol — with
    // nobody choosing anything [author, 2026-09-27]: direct is preferred,
    // the relay is the fallback, and there is no override
    {
        let q = carol.clone();
        tokio::task::spawn_blocking(move || q.detach())
            .await
            .unwrap()
            .expect("detaches");
    }
    drop(carol);
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    let held = n.node.queued(&kh("carol"));
    send_as(alice.clone(), idv("carol"), SHELL, b"fourth")
        .await
        .unwrap()
        .expect("relayed");
    assert_eq!(n.node.relayed(), relayed + 1);
    assert_eq!(
        n.node.queued(&kh("carol")),
        held + 1,
        "sealed, and waiting for carol at bob"
    );
}

/// **A sender with no node, holding only a card** [author, 2026-11-26:
/// *"it is fine for an unattached identity holding a user's card to
/// contact that user, we do not need to prevent it"*]: w1 is in no subnet
/// and has never attached anywhere, and holds carol's card and nothing
/// else. Its message reaches carol through carol's node, which holds no
/// session with it, and carol attributes it by the introduction inside
/// the seal. The sender offered where its device answers beside that
/// message, so carol, who holds it as a contact from then, dials it and
/// what is not a message goes between the two devices. **A message back
/// does not arrive**: it goes through its recipient's serving node in
/// every case (design §14.2.2), and this recipient has none.
// functional: PAY-021
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_sender_with_no_node_reaches_a_stranger_by_their_card() {
    let _serial = serial().await;
    let mut sg = Signers::new();
    let a_c = sg.adopt("carol", "bob", "bob", &[0], 1);
    let records = [&a_c];
    let mut view = view_of(
        "bob",
        table_of("bob", &sg, &records, &["bob"]),
        "bob",
        &[],
        sg.clock,
    );
    view.set_slot(0, Some(kh("carol")), sg.clock);
    view.attached.insert(kh("carol"));
    let n = LiveNode::start(node_cfg("bob", 30), view, ids(), anchors());
    for r in records {
        n.originate_transaction(&r.bytes);
    }
    let seeds = |name: &str| {
        let mut b =
            rhtn_codec::cose::sha256(format!("rhtn-test-vectors:{name}:ed25519-seed").as_bytes())
                .to_vec();
        b.extend_from_slice(&rhtn_codec::cose::sha256(
            format!("rhtn-test-vectors:{name}:ml-dsa-65-seed").as_bytes(),
        ));
        b
    };
    let start = |name: &'static str, known: Vec<Vec<u8>>| {
        let seeds = seeds(name);
        tokio::task::spawn_blocking(move || {
            Participant::start(seeds, known, platform_of(Arc::new(Shell::default())))
                .expect("starts")
        })
    };
    // carol is bob's member: she holds where bob answers, and attaches
    let carol = Arc::new(
        start("carol", vec![material("carol"), material("bob")])
            .await
            .unwrap(),
    );
    let std::net::SocketAddr::V4(at) = n.addr else {
        panic!("the node answers on IPv4");
    };
    let mut point = Vec::new();
    NetworkPoint::new(at.ip().octets(), Some(u64::from(at.port()))).encode(&mut point);
    let record = rhtn_archive::endpoint::endpoint_record(
        &id("bob"),
        &[point],
        rhtn_archive::tx::Seqno {
            series: 1,
            counter: 1,
        },
    );
    {
        let (q, record, addr) = (carol.clone(), record.clone(), n.addr.to_string());
        tokio::task::spawn_blocking(move || {
            q.take_endpoint(record).expect("bob's own record");
            q.attach(idv("bob"), vec![addr], vec![])
        })
        .await
        .unwrap()
        .expect("carol attaches");
    }
    assert!(
        until(8000, || carol.own_card().is_ok()).await,
        "carol has a card once she sits under bob and holds where bob answers: {:?}",
        carol.own_card().err()
    );
    let card = carol.own_card().unwrap();

    // w1 knows nobody: the card is everything it holds of carol or of bob
    let lone = Arc::new(start("w1", vec![material("w1")]).await.unwrap());
    {
        let q = lone.clone();
        let took = tokio::task::spawn_blocking(move || q.take_intake(card))
            .await
            .unwrap()
            .expect("the card is taken");
        assert_eq!(took.who, idv("carol"));
    }
    let next_payload = |p: Arc<Participant>| {
        tokio::task::spawn_blocking(move || {
            loop {
                match p.next_event(5000) {
                    Some(Event::Payload { from, kind, bytes }) => break Some((from, kind, bytes)),
                    Some(_) => continue,
                    None => break None,
                }
            }
        })
    };
    let send = |p: Arc<Participant>, to: Vec<u8>, kind: u64, what: &'static [u8]| {
        tokio::task::spawn_blocking(move || p.send(to, kind, what.to_vec()))
    };
    send(lone.clone(), idv("carol"), KIND_APPLICATION, b"cold")
        .await
        .unwrap()
        .expect("sent, with no node of its own");
    assert_eq!(
        next_payload(carol.clone()).await.unwrap(),
        Some((idv("w1"), 0, b"cold".to_vec())),
        "carol attributes it to a party she never held"
    );
    assert!(
        !n.node.sessions().contains(&kh("w1")),
        "carol's node holds no session with the sender"
    );

    // **what carol can send back**. The sender offered where its device
    // answers beside its first message, and both are on one host here, so
    // carol's dial of that address opens: she pins the key of a party she
    // took as a contact on arrival before she dials it
    assert!(
        until(6000, || carol.direct_to(idv("w1"))).await,
        "carol holds a path to the device that wrote to her"
    );
    const SHELL: u64 = 100;
    let relayed = n.node.relayed();
    send(carol.clone(), idv("w1"), SHELL, b"own kind")
        .await
        .unwrap()
        .expect("sent");
    assert_eq!(
        next_payload(lone.clone()).await.unwrap(),
        Some((idv("carol"), SHELL, b"own kind".to_vec())),
        "what is not a message goes between the two devices"
    );
    assert_eq!(n.node.relayed(), relayed, "and bob relayed none of it");
    // a message is the recipient's node's to deliver, and there is none
    send(carol.clone(), idv("w1"), KIND_APPLICATION, b"back")
        .await
        .unwrap()
        .expect("taken by her own client");
    assert_eq!(
        next_payload(lone.clone()).await.unwrap(),
        None,
        "a message back waits for a node its recipient does not have"
    );
}
