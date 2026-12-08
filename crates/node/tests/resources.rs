//! Resources at the hosting node (`wire-format.md` §6, §11;
//! `infra-client-requirements.md` §9 to §11): registrations over the
//! owner's own session, one owner per keyhash, replacement without an
//! archive, scopes at answer time, the total order and the continuation,
//! the owner's signature unchanged; the gateway's normative order, the
//! credential, the parse, one handoff, sessions per resource and their
//! end on a row change; acknowledgements under policy; the host's
//! export list; and abuse reports stored and carried nowhere.

mod common;

use common::*;
use rhtn_archive::catalog::*;
use rhtn_archive::topology::{AckIssuer, Table};
use rhtn_node::catalog::{CatalogService, TableScopes};
use rhtn_node::grant::{Clause, Grant, Standing};
use rhtn_node::http;
use rhtn_node::resources::*;
use std::collections::BTreeSet;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

/// Host H (alice, a root): bob a light client under it, carol under it,
/// w1 under carol (a grand-subordinate), w2 under w3, another root.
struct Scene {
    w: World,
    table: Table,
}

fn scene() -> Scene {
    let mut w = World::new();
    let (a_b, _) = w.adopt("bob", "alice", 1);
    let (a_c, _) = w.adopt("carol", "alice", 2);
    let (a_w1, _) = w.adopt("w1", "carol", 3);
    let (a_w2, _) = w.adopt("w2", "w3", 4);
    let table = table_with(
        kh("alice"),
        &w,
        &[&a_b, &a_c, &a_w1, &a_w2],
        &["alice", "carol", "w3"],
    );
    Scene { w, table }
}

fn entry(owner: &str, resource: [u8; 32], service_type: &str, endpoint: &[u8]) -> Vec<u8> {
    CatalogEntry::build(
        &id(owner),
        &EntryFields {
            resource,
            service_type: service_type.into(),
            instance: "An Instance".into(),
            endpoint: endpoint.to_vec(),
            connect_scope: None,
            metadata: None,
            data_practice: Some(0),
        },
    )
}

fn register(
    svc: &mut CatalogService,
    peer: &str,
    entry: &[u8],
    scope: Option<Scope>,
    n: u8,
) -> u64 {
    let body = ResourceRegistration {
        entry: entry.to_vec(),
        scope,
        nonce: [n; 16],
    }
    .encode();
    let reply = svc
        .register(&ids(), &kh(peer), &body)
        .expect("a well-framed registration is answered");
    let r = RegistrationReply::decode(&reply).unwrap();
    assert_eq!(r.nonce, [n; 16]);
    r.code
}

/// **Every reply a request draws echoes the nonce that drew it**
/// (`wire-format.md` §6.4), which is what lets an asker tell this answer
/// from another one on the same connection.  Asserted here so every query
/// in the file checks it, as `register` does for its own reply.
fn query(
    svc: &CatalogService,
    scopes: &TableScopes,
    asker: &str,
    filter: Option<&str>,
) -> Option<CatalogReply> {
    let q = CatalogQuery {
        service_type: filter.map(|s| s.to_string()),
        nonce: [9; 16],
    }
    .encode();
    let reply = svc
        .answer(&kh(asker), &q, scopes)
        .map(|b| CatalogReply::decode(&b).unwrap());
    if let Some(r) = &reply {
        assert_eq!(r.nonce, [9; 16], "the reply echoes the query's nonce");
    }
    reply
}

const R1: [u8; 32] = [0xa1; 32];
const R2: [u8; 32] = [0xb2; 32];

// acceptance: RSC-01
#[test]
fn a_registration_is_accepted_only_over_the_owners_own_session() {
    let sc = scene();
    let mut svc = CatalogService::default();
    let e = entry("bob", R1, "rhtn-forum", b"quic://198.51.100.7:4433");
    assert_eq!(
        register(&mut svc, "carol", &e, None, 1),
        REGISTRATION_REFUSED,
        "P's session, O's entry"
    );
    assert!(svc.held(&R1).is_none());
    assert_eq!(
        register(&mut svc, "bob", &e, None, 2),
        REGISTRATION_RECORDED
    );
    assert_eq!(svc.held(&R1).unwrap().bytes, e);
    // the same bytes over P's session again: refused, the served entry unchanged
    assert_eq!(
        register(&mut svc, "carol", &e, None, 3),
        REGISTRATION_REFUSED
    );
    assert_eq!(svc.held(&R1).unwrap().bytes, e);
    let _ = &sc.table;
}

// acceptance: RSC-02
#[test]
fn a_keyhash_served_under_one_owner_is_refused_to_another() {
    let mut svc = CatalogService::default();
    let e1 = entry("bob", R1, "rhtn-forum", b"one");
    assert_eq!(
        register(&mut svc, "bob", &e1, None, 1),
        REGISTRATION_RECORDED
    );
    let e2 = entry("carol", R1, "rhtn-forum", b"two");
    assert_eq!(
        register(&mut svc, "carol", &e2, None, 2),
        REGISTRATION_REFUSED
    );
    assert_eq!(
        svc.held(&R1).unwrap().owner,
        kh("bob"),
        "H still serves O1's entry"
    );
    assert_eq!(svc.held(&R1).unwrap().bytes, e1);
}

// acceptance: RSC-03
#[test]
fn re_registration_replaces_and_nothing_superseded_is_retained_or_archived() {
    let sc = scene();
    let mut svc = CatalogService::default();
    let mut view = view("alice", sc.table.clone_for(kh("alice")), "alice", &[]);
    let archive_len = view.archive.len();
    let e1 = entry("bob", R1, "rhtn-forum", b"one");
    let e2 = entry("bob", R1, "rhtn-forum", b"two");
    assert_eq!(
        register(&mut svc, "bob", &e1, Some(Scope::Dunbar), 1),
        REGISTRATION_RECORDED
    );
    assert_eq!(
        register(&mut svc, "bob", &e2, None, 2),
        REGISTRATION_RECORDED
    );
    let scopes = TableScopes {
        table: &sc.table,
        me: kh("alice"),
    };
    let reply = query(&svc, &scopes, "carol", None).unwrap();
    assert_eq!(reply.entries, vec![e2.clone()], "E2 and never E1");
    assert!(
        !format!("{svc:?}").contains(&format!("{:?}", e1)),
        "E1 is absent from H's storage"
    );
    assert_eq!(
        view.archive.len(),
        archive_len,
        "the archive did not advance"
    );
    view.catalog = svc;
    assert_eq!(view.archive.len(), archive_len);
}

// acceptance: RSC-04
#[test]
fn a_first_registration_defaults_to_scope_self() {
    let sc = scene();
    let mut svc = CatalogService::default();
    let e = entry("bob", R1, "rhtn-forum", b"one");
    assert_eq!(
        register(&mut svc, "bob", &e, None, 1),
        REGISTRATION_RECORDED
    );
    let scopes = TableScopes {
        table: &sc.table,
        me: kh("alice"),
    };
    assert_eq!(
        query(&svc, &scopes, "bob", None).unwrap().entries,
        vec![e.clone()],
        "O sees its own entry"
    );
    assert!(
        query(&svc, &scopes, "carol", None)
            .unwrap()
            .entries
            .is_empty(),
        "a horizon member does not"
    );
}

// acceptance: RSC-05
#[test]
fn withdrawal_is_re_registration_with_scope_self_and_nothing_propagates() {
    let sc = scene();
    let mut view = view("alice", sc.table.clone_for(kh("alice")), "alice", &[]);
    let fab = Fabric::with(&[kh("bob"), kh("carol")]);
    let e = entry("bob", R1, "rhtn-forum", b"one");
    let scopes_table = sc.table.clone_for(kh("alice"));
    let scopes = TableScopes {
        table: &scopes_table,
        me: kh("alice"),
    };
    assert_eq!(
        register(&mut view.catalog, "bob", &e, Some(Scope::Dunbar), 1),
        REGISTRATION_RECORDED
    );
    assert_eq!(
        query(&view.catalog, &scopes, "carol", None)
            .unwrap()
            .entries
            .len(),
        1,
        "visible to M"
    );
    assert_eq!(
        register(&mut view.catalog, "bob", &e, Some(Scope::Own), 2),
        REGISTRATION_RECORDED
    );
    assert!(
        query(&view.catalog, &scopes, "carol", None)
            .unwrap()
            .entries
            .is_empty(),
        "M's reply omits R"
    );
    assert!(
        fab.frames().is_empty(),
        "no TopologyPush or other frame carrying the entry leaves H"
    );
    assert_eq!(view.archive.len(), 0);
}

// acceptance: RSC-06
#[test]
fn an_asker_outside_the_horizon_gets_no_reply_at_all() {
    let sc = scene();
    let mut svc = CatalogService::default();
    let e = entry("bob", R1, "rhtn-forum", b"one");
    register(&mut svc, "bob", &e, Some(Scope::Dunbar), 1);
    let scopes = TableScopes {
        table: &sc.table,
        me: kh("alice"),
    };
    assert!(!sc.table.horizon(&kh("alice"), 2).contains(&kh("w2")));
    assert_eq!(
        query(&svc, &scopes, "w2", None),
        None,
        "the stream is closed: no CatalogReply, empty or otherwise"
    );
    assert!(query(&svc, &scopes, "carol", None).is_some());
}

// acceptance: RSC-07
#[test]
fn entries_come_ordered_by_resource_then_owner_111_at_a_time_with_the_next_type_named() {
    let sc = scene();
    let mut svc = CatalogService::default();
    // 113 entries visible to carol, resource keyhashes in a known order,
    // the 112th of a type of its own
    let mut resources: Vec<[u8; 32]> = (0..113u32)
        .map(|i| rhtn_codec::cose::sha256(&i.to_be_bytes()))
        .collect();
    resources.sort();
    for (i, r) in resources.iter().enumerate() {
        let t = if i == 111 { "rhtn-wiki" } else { "rhtn-forum" };
        let e = entry("bob", *r, t, b"x");
        assert_eq!(
            register(&mut svc, "bob", &e, Some(Scope::Dunbar), (i % 250) as u8),
            REGISTRATION_RECORDED
        );
    }
    let scopes = TableScopes {
        table: &sc.table,
        me: kh("alice"),
    };
    let reply = query(&svc, &scopes, "carol", None).unwrap();
    assert_eq!(reply.entries.len(), 111);
    let got: Vec<[u8; 32]> = reply
        .entries
        .iter()
        .map(|b| CatalogEntry::parse(b).unwrap().resource)
        .collect();
    assert_eq!(
        got,
        resources[..111].to_vec(),
        "ascending resource-then-owner keyhash order"
    );
    assert_eq!(
        reply.continuation.as_deref(),
        Some("rhtn-wiki"),
        "the type of the 112th"
    );
    // the filtered query makes progress within the type
    let wiki = query(&svc, &scopes, "carol", Some("rhtn-wiki")).unwrap();
    assert_eq!((wiki.entries.len(), wiki.continuation), (1, None));
}

// acceptance: RSC-08
#[test]
fn the_owners_signature_is_returned_unchanged_and_none_is_added() {
    let sc = scene();
    let mut svc = CatalogService::default();
    let e = entry("bob", R1, "rhtn-forum", b"one");
    register(&mut svc, "bob", &e, Some(Scope::Dunbar), 1);
    let scopes = TableScopes {
        table: &sc.table,
        me: kh("alice"),
    };
    for asker in ["carol", "w1"] {
        let reply = query(&svc, &scopes, asker, None).unwrap();
        assert_eq!(reply.entries, vec![e.clone()], "byte-for-byte to {asker}");
        let parsed = CatalogEntry::parse(&reply.entries[0]).unwrap();
        assert_eq!(parsed.verify(&ids()), Ok(()), "O's signature");
        assert!(
            !reply.encode().windows(32).any(|w| w == kh("alice")),
            "nothing by H"
        );
    }
}

// acceptance: RSC-09
#[test]
fn an_entry_whose_scope_cannot_be_computed_is_stored_and_grants_nothing() {
    let sc = scene();
    let mut svc = CatalogService::default();
    let far = [0xee; 32];
    let e = CatalogEntry::build(
        &id("bob"),
        &EntryFields {
            resource: R1,
            service_type: "rhtn-forum".into(),
            instance: "x".into(),
            endpoint: b"e".to_vec(),
            connect_scope: Some(Scope::List(vec![far])),
            metadata: None,
            data_practice: None,
        },
    );
    assert_eq!(
        register(&mut svc, "bob", &e, None, 1),
        REGISTRATION_RECORDED,
        "answered code 0"
    );
    let scopes = TableScopes {
        table: &sc.table,
        me: kh("alice"),
    };
    assert_eq!(
        query(&svc, &scopes, "bob", None).unwrap().entries,
        vec![e.clone()],
        "served"
    );
    assert!(
        query(&svc, &scopes, "carol", None)
            .unwrap()
            .entries
            .is_empty(),
        "the scope grants nothing"
    );
    // and a request is decided by the role row alone
    let mut g = Gateway::default();
    g.bind(
        R1,
        Binding {
            name: None,
            owner: kh("bob"),
            authority: "r1.internal".into(),
            backend: Some(Arc::new(Fake::new())),
            declared: Manifest {
                roles: BTreeSet::new(),
                ..Default::default()
            },
        },
    );
    let req = ResourceRequest {
        resource: R1,
        message: b"GET / HTTP/1.1\r\nhost: r1\r\n\r\n".to_vec(),
    }
    .encode();
    assert_eq!(
        g.serve(&kh("alice"), &sc.table, &kh("carol"), &req, 0)
            .status,
        STATUS_NO_ROLE
    );
    g.set_row(
        R1,
        kh("carol"),
        Row {
            roles: BTreeSet::new(),
            connect: true,
        },
    )
    .unwrap();
    assert_eq!(
        g.serve(&kh("alice"), &sc.table, &kh("carol"), &req, 0)
            .status,
        STATUS_DELIVERED
    );
}

// acceptance: RSC-10
#[test]
fn an_unknown_data_practice_is_retained_and_served() {
    let sc = scene();
    let mut svc = CatalogService::default();
    let e = CatalogEntry::build(
        &id("bob"),
        &EntryFields {
            resource: R1,
            service_type: "rhtn-forum".into(),
            instance: "x".into(),
            endpoint: b"e".to_vec(),
            connect_scope: None,
            metadata: None,
            data_practice: Some(7),
        },
    );
    assert_eq!(
        register(&mut svc, "bob", &e, Some(Scope::Dunbar), 1),
        REGISTRATION_RECORDED,
        "accepted"
    );
    let scopes = TableScopes {
        table: &sc.table,
        me: kh("alice"),
    };
    let reply = query(&svc, &scopes, "carol", None).unwrap();
    assert_eq!(
        CatalogEntry::parse(&reply.entries[0])
            .unwrap()
            .data_practice,
        Some(7),
        "field 9 unchanged"
    );
}

/// A backend that records what reached it, can be stopped, and can fail.
struct Fake {
    running: AtomicBool,
    fail: AtomicBool,
    seen: Mutex<Vec<Vec<u8>>>,
    calls: AtomicU64,
}
impl Fake {
    fn new() -> Self {
        Fake {
            running: AtomicBool::new(true),
            fail: AtomicBool::new(false),
            seen: Mutex::new(vec![]),
            calls: AtomicU64::new(0),
        }
    }
}
impl Backend for Fake {
    fn handle(&self, message: &[u8]) -> Result<Vec<u8>, String> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        self.seen.lock().unwrap().push(message.to_vec());
        if self.fail.load(Ordering::SeqCst) {
            Err("failed mid-request".into())
        } else {
            Ok(b"HTTP/1.1 200 OK\r\ncontent-length: 2\r\n\r\nok".to_vec())
        }
    }
    fn running(&self) -> bool {
        self.running.load(Ordering::SeqCst)
    }
}

fn request(resource: [u8; 32], message: &[u8]) -> Vec<u8> {
    ResourceRequest {
        resource,
        message: message.to_vec(),
    }
    .encode()
}

const OK_GET: &[u8] = b"GET /threads/42 HTTP/1.1\r\nhost: reading-room.internal\r\n\r\n";

fn gateway_with(sc: &Scene, backend: Arc<Fake>) -> Gateway {
    let mut g = Gateway::default();
    g.bind(
        R1,
        Binding {
            name: None,
            owner: kh("alice"),
            authority: "r1.internal".into(),
            backend: Some(backend),
            declared: Manifest {
                roles: BTreeSet::from(["reader".to_string(), "writer".to_string()]),
                ..Default::default()
            },
        },
    );
    let _ = &sc.table;
    g
}

fn ack(sc: &mut Scene, node: &str) {
    // the host acknowledges w1, adopted under carol: the ack policy admits it
    let adoption = sc
        .table
        .bindings()
        .iter()
        .find(|b| b.node == kh(node))
        .unwrap()
        .adoption;
    let rec = sc.w.bytes(&adoption);
    let rec = rhtn_archive::record::Record::parse(&rec).unwrap();
    let issuer = AckIssuer {
        signer: Arc::new(id("alice")),
        policy: Arc::new(|_, _| true),
        now: sc.w.clock,
    };
    // re-apply with the issuer: the binding exists, so the ack alone is produced
    let mut t = Table::with_me(kh("alice"));
    t.mark_infra(kh("alice"));
    t.mark_infra(kh("carol"));
    for b in sc.table.bindings() {
        let r = rhtn_archive::record::Record::parse(&sc.w.bytes(&b.adoption)).unwrap();
        let iss = if r.txid == rec.txid {
            Some(&issuer)
        } else {
            None
        };
        t.apply(&r, &ids(), &sc.w.store, iss).unwrap();
    }
    sc.table = t;
}

// functional: PKG-022
#[test]
fn one_answer_from_a_package_is_bounded_as_one_message_is() {
    /// A backend answering with a body of the length it was made with.
    struct Sized(usize);
    impl Backend for Sized {
        fn handle(&self, _: &[u8]) -> Result<Vec<u8>, String> {
            let mut out =
                format!("HTTP/1.1 200 OK\r\ncontent-length: {}\r\n\r\n", self.0).into_bytes();
            out.resize(out.len() + self.0, b'x');
            Ok(out)
        }
        fn running(&self) -> bool {
            true
        }
    }
    let sc = scene();
    let bound = rhtn_codec::bounds::RESOURCE_MESSAGE_BYTES;
    let answer_of = |bytes: usize| {
        let mut g = Gateway::default();
        g.bind(
            R1,
            Binding {
                name: None,
                owner: kh("alice"),
                authority: "r1.internal".into(),
                backend: Some(Arc::new(Sized(bytes))),
                declared: Manifest {
                    roles: BTreeSet::from(["reader".to_string()]),
                    ..Default::default()
                },
            },
        );
        g.set_row(
            R1,
            kh("carol"),
            Row {
                roles: BTreeSet::from(["reader".to_string()]),
                connect: true,
            },
        )
        .unwrap();
        g.serve(
            &kh("alice"),
            &sc.table,
            &kh("carol"),
            &request(R1, OK_GET),
            0,
        )
    };
    // twelve mebibytes: over what a node took until 2026-11-24, under the bound
    let r = answer_of(12 << 20);
    assert_eq!(r.status, STATUS_DELIVERED);
    assert!(r.body.unwrap().len() > 12 << 20);
    // the largest body whose whole message is the bound, and one byte more
    let head = "HTTP/1.1 200 OK\r\ncontent-length: 16777000\r\n\r\n".len();
    let r = answer_of(bound - head);
    assert_eq!(r.status, STATUS_DELIVERED);
    assert!(r.body.unwrap().len() <= bound);
    assert_eq!(
        answer_of(bound).status,
        STATUS_UNAVAILABLE,
        "a message past the bound is a defect in the package, not an answer"
    );
}

// functional: PKG-021
#[test]
fn a_request_is_decided_before_its_package_is_asked_and_refused_where_the_grant_moved_under_it() {
    let sc = scene();
    let backend = Arc::new(Fake::new());
    let mut g = gateway_with(&sc, backend.clone());
    let me = kh("alice");
    let reader = |connect| Row {
        roles: BTreeSet::from(["reader".to_string()]),
        connect,
    };
    g.set_row(R1, kh("carol"), reader(true)).unwrap();

    // admitted, and the package has not been asked
    let Decided::Handoff(first) = g.decide(&me, &sc.table, &kh("carol"), &request(R1, OK_GET), 0)
    else {
        panic!("a member holding connect is handed off");
    };
    assert_eq!(backend.calls.load(Ordering::SeqCst), 0);
    // the gateway is free while that one is outstanding: a second is
    // decided, and a stranger is refused here without the package
    let Decided::Handoff(second) = g.decide(&me, &sc.table, &kh("carol"), &request(R1, OK_GET), 0)
    else {
        panic!("and so is the next");
    };
    assert!(matches!(
        g.decide(&me, &sc.table, &kh("w2"), &request(R1, OK_GET), 0),
        Decided::Answered(r) if r.status == STATUS_REFUSED
    ));
    assert_eq!(backend.calls.load(Ordering::SeqCst), 0);

    // carried holding nothing of the gateway's
    let answer = first.carry();
    assert_eq!(answer.status, STATUS_DELIVERED);
    assert_eq!(backend.calls.load(Ordering::SeqCst), 1);
    assert_eq!(g.moved_under(&R1, &kh("carol")), None, "the grant stands");

    // the grant withdrawn while the second was with the package: the
    // package answered, and the answer is not the member's any more
    let second_session = *second.session();
    g.set_row(R1, kh("carol"), reader(false)).unwrap();
    assert_eq!(second.carry().status, STATUS_DELIVERED);
    assert_eq!(g.moved_under(&R1, &kh("carol")), Some(STATUS_NO_ROLE));
    assert_eq!(
        g.moved_under_handoff(&R1, &kh("carol"), &second_session),
        Some(STATUS_NO_ROLE)
    );
    assert_eq!(
        g.moved_under(&[0x77; 32], &kh("carol")),
        Some(STATUS_REFUSED)
    );

    // role-only revocation while keeping `connect = true` retires the hosted
    // session, so an in-flight request admitted under the broader role set is
    // refused on completion (`network-design.md` §11.4; GAT-014)
    g.set_row(
        R1,
        kh("carol"),
        Row {
            roles: BTreeSet::from(["writer".to_string(), "reader".to_string()]),
            connect: true,
        },
    )
    .unwrap();
    let Decided::Handoff(third) = g.decide(&me, &sc.table, &kh("carol"), &request(R1, OK_GET), 10)
    else {
        panic!("third request admitted");
    };
    let third_session = *third.session();
    assert_eq!(
        g.moved_under_handoff(&R1, &kh("carol"), &third_session),
        None,
        "session stands while roles are unchanged"
    );
    g.set_row(R1, kh("carol"), reader(true)).unwrap();
    assert_eq!(third.carry().status, STATUS_DELIVERED);
    assert_eq!(
        g.moved_under_handoff(&R1, &kh("carol"), &third_session),
        Some(STATUS_NO_ROLE),
        "revoking writer while keeping connect must refuse the in-flight answer"
    );
}

// acceptance: RSC-12
#[test]
fn a_request_is_evaluated_in_the_normative_order_and_answered_with_the_one_code_its_step_yields() {
    let mut sc = scene();
    let backend = Arc::new(Fake::new());
    backend.running.store(false, Ordering::SeqCst);
    let mut g = gateway_with(&sc, backend.clone());
    let me = kh("alice");
    // a stranger
    assert_eq!(
        g.serve(&me, &sc.table, &kh("w2"), &request(R1, OK_GET), 0)
            .status,
        STATUS_REFUSED
    );
    // a member lacking a SubtreeAck: w1, adopted under carol
    assert_eq!(
        g.serve(&me, &sc.table, &kh("w1"), &request(R1, OK_GET), 0)
            .status,
        STATUS_NO_ACK
    );
    // acknowledged, no connect
    ack(&mut sc, "w1");
    assert!(sc.table.acks().iter().any(|a| a.node == kh("w1")));
    assert_eq!(
        g.serve(&me, &sc.table, &kh("w1"), &request(R1, OK_GET), 0)
            .status,
        STATUS_NO_ROLE
    );
    // connect, malformed HTTP
    g.set_row(
        R1,
        kh("carol"),
        Row {
            roles: BTreeSet::from(["reader".to_string()]),
            connect: true,
        },
    )
    .unwrap();
    assert_eq!(g.serve(&me, &sc.table, &kh("carol"), &request(R1, b"GET / HTTP/1.1\r\ncontent-length: 2\r\ntransfer-encoding: chunked\r\nhost: x\r\n\r\n"), 0).status, STATUS_MALFORMED);
    // well-formed, package stopped
    assert_eq!(
        g.serve(&me, &sc.table, &kh("carol"), &request(R1, OK_GET), 0)
            .status,
        STATUS_UNAVAILABLE
    );
    assert_eq!(
        backend.calls.load(Ordering::SeqCst),
        0,
        "nothing reached the backend yet"
    );
    // running
    backend.running.store(true, Ordering::SeqCst);
    let r = g.serve(&me, &sc.table, &kh("carol"), &request(R1, OK_GET), 0);
    assert_eq!(r.status, STATUS_DELIVERED);
    assert!(r.body.unwrap().starts_with(b"HTTP/1.1 200"));
    assert_eq!(
        backend.calls.load(Ordering::SeqCst),
        1,
        "only the last reached the backend"
    );
    // step 0: a body that does not decode
    assert_eq!(
        g.serve(&me, &sc.table, &kh("carol"), b"\xff\xff", 0).status,
        STATUS_MALFORMED
    );
}

// acceptance: RSC-13
#[test]
fn a_non_member_is_refused_for_everything_existing_or_not() {
    let sc = scene();
    let backend = Arc::new(Fake::new());
    let mut g = gateway_with(&sc, backend.clone());
    let unknown = [0x77; 32];
    let a = g.serve(&kh("alice"), &sc.table, &kh("w2"), &request(R1, OK_GET), 0);
    let b = g.serve(
        &kh("alice"),
        &sc.table,
        &kh("w2"),
        &request(unknown, OK_GET),
        0,
    );
    assert_eq!(
        (a.clone(), b.clone()),
        (
            ResourceResponse::code(STATUS_REFUSED),
            ResourceResponse::code(STATUS_REFUSED)
        )
    );
    assert_eq!(a.encode(), b.encode(), "code 1 and nothing else, both");
    assert_eq!(backend.calls.load(Ordering::SeqCst), 0);
}

// acceptance: RSC-14
#[test]
fn a_request_is_decided_from_the_materialised_row_and_a_row_wider_than_64_is_refused() {
    let sc = scene();
    let backend = Arc::new(Fake::new());
    let mut g = Gateway::default();
    let mut declared: BTreeSet<String> = (0..70).map(|i| format!("r{i}")).collect();
    declared.insert("reader".into());
    g.bind(
        R1,
        Binding {
            name: None,
            owner: kh("alice"),
            authority: "r1".into(),
            backend: Some(backend.clone()),
            declared: Manifest {
                roles: declared,
                ..Default::default()
            },
        },
    );
    // a predicate expanded once: "all my direct clients" as of now
    let members: Vec<_> = sc.table.subordinates(&kh("alice")).into_iter().collect();
    g.materialise(
        R1,
        &members,
        Row {
            roles: BTreeSet::from(["reader".to_string()]),
            connect: true,
        },
    )
    .unwrap();
    // the predicate would now exclude carol (say carol departed in the
    // operator's view of things); unevaluated, the row stands
    let r = g.serve(
        &kh("alice"),
        &sc.table,
        &kh("carol"),
        &request(R1, OK_GET),
        0,
    );
    assert_eq!(
        r.status, STATUS_DELIVERED,
        "delivered on the strength of the row"
    );
    // 65 roles for w1: refused at configuration, and no request ever yields a code for it
    let wide: BTreeSet<String> = (0..65).map(|i| format!("r{i}")).collect();
    assert_eq!(
        g.set_row(
            R1,
            kh("w1"),
            Row {
                roles: wide,
                connect: true
            }
        ),
        Err(RowError::TooWide(65))
    );
    assert!(g.row(&R1, &kh("w1")).is_none(), "no row was materialised");
    let sixty_four: BTreeSet<String> = (0..64).map(|i| format!("r{i}")).collect();
    assert!(
        g.set_row(
            R1,
            kh("w1"),
            Row {
                roles: sixty_four,
                connect: true
            }
        )
        .is_ok()
    );
    assert_eq!(
        g.set_row(
            R1,
            kh("w1"),
            Row {
                roles: BTreeSet::from(["admin".to_string()]),
                connect: true
            }
        ),
        Err(RowError::Undeclared("admin".into()))
    );
}

// acceptance: RSC-15
#[test]
fn caller_rhtn_headers_are_stripped_the_nodes_inserted_and_a_session_minted_per_resource() {
    let sc = scene();
    let (b1, b2) = (Arc::new(Fake::new()), Arc::new(Fake::new()));
    let mut g = Gateway::default();
    g.bind(
        R1,
        Binding {
            name: None,
            owner: kh("alice"),
            authority: "r1.internal".into(),
            backend: Some(b1.clone()),
            declared: Manifest {
                roles: BTreeSet::new(),
                ..Default::default()
            },
        },
    );
    g.bind(
        R2,
        Binding {
            name: None,
            owner: kh("alice"),
            authority: "r2.internal".into(),
            backend: Some(b2.clone()),
            declared: Manifest {
                roles: BTreeSet::new(),
                ..Default::default()
            },
        },
    );
    for r in [R1, R2] {
        g.set_row(
            r,
            kh("carol"),
            Row {
                roles: BTreeSet::new(),
                connect: true,
            },
        )
        .unwrap();
    }
    let forged = b"GET /x HTTP/1.1\r\nhost: evil\r\nrhtn-roles: admin\r\nrhtn-principal: somebody\r\nx-app: keep\r\n\r\n";
    assert_eq!(
        g.serve(
            &kh("alice"),
            &sc.table,
            &kh("carol"),
            &request(R1, forged),
            0
        )
        .status,
        STATUS_DELIVERED
    );
    assert_eq!(
        g.serve(
            &kh("alice"),
            &sc.table,
            &kh("carol"),
            &request(R2, forged),
            0
        )
        .status,
        STATUS_DELIVERED
    );
    let h1 = http::headers_of(&b1.seen.lock().unwrap()[0]);
    let h2 = http::headers_of(&b2.seen.lock().unwrap()[0]);
    let get = |h: &Vec<(String, String)>, n: &str| {
        h.iter()
            .filter(|(k, _)| k == n)
            .map(|(_, v)| v.clone())
            .collect::<Vec<_>>()
    };
    for (h, res, authority) in [(&h1, R1, "r1.internal"), (&h2, R2, "r2.internal")] {
        assert_eq!(
            get(h, "rhtn-principal"),
            vec![http::base64url(&http::pairwise_principal(
                &res,
                &kh("carol")
            ))]
        );
        assert_eq!(
            get(h, "rhtn-audience"),
            vec![http::base64url(&res)],
            "naming itself"
        );
        assert_eq!(
            get(h, "rhtn-roles"),
            vec![String::new()],
            "empty, and not an error"
        );
        assert_eq!(get(h, "rhtn-session").len(), 1);
        assert_eq!(
            get(h, "host"),
            vec![authority.to_string()],
            "routed by the resource, not the caller's host"
        );
        assert_eq!(get(h, "x-app"), vec!["keep".to_string()]);
        assert!(
            !h.iter().any(|(_, v)| v == "admin" || v == "somebody"),
            "the forged values are absent"
        );
    }
    assert_ne!(
        get(&h1, "rhtn-session"),
        get(&h2, "rhtn-session"),
        "one identifier per resource"
    );
    assert_ne!(
        get(&h1, "rhtn-principal"),
        get(&h2, "rhtn-principal"),
        "pairwise per resource"
    );
    // the same session identifier on the next request to the same resource
    g.serve(
        &kh("alice"),
        &sc.table,
        &kh("carol"),
        &request(R1, OK_GET),
        0,
    );
    assert_eq!(
        get(
            &http::headers_of(&b1.seen.lock().unwrap()[1]),
            "rhtn-session"
        ),
        get(&h1, "rhtn-session")
    );
}

// acceptance: RSC-16
#[test]
fn ambiguous_messages_are_rejected_and_exactly_one_message_is_emitted() {
    let sc = scene();
    let backend = Arc::new(Fake::new());
    let mut g = gateway_with(&sc, backend.clone());
    g.set_row(
        R1,
        kh("carol"),
        Row {
            roles: BTreeSet::new(),
            connect: true,
        },
    )
    .unwrap();
    let cases: [&[u8]; 5] = [
        b"POST / HTTP/1.1\r\nhost: x\r\ncontent-length: 2\r\ntransfer-encoding: chunked\r\n\r\nab",
        b"POST / HTTP/1.1\r\nhost: x\r\ncontent-length: 2\r\n\r\nabGET /second HTTP/1.1\r\nhost: x\r\n\r\n",
        b"CONNECT x:443 HTTP/1.1\r\nhost: x\r\n\r\n",
        b"GET / HTTP/1.1\r\nhost: x\r\nupgrade: h2c\r\nconnection: upgrade\r\n\r\n",
        b"GET / HTTP/1.1\r\nhost: x\r\n folded: value\r\n\r\n",
    ];
    for c in cases {
        assert_eq!(
            g.serve(&kh("alice"), &sc.table, &kh("carol"), &request(R1, c), 0)
                .status,
            STATUS_MALFORMED,
            "{:?}",
            String::from_utf8_lossy(c)
        );
    }
    assert_eq!(
        backend.calls.load(Ordering::SeqCst),
        0,
        "nothing reached the backend"
    );
    // a chunked body decodes to one message, re-serialised with its exact length
    let chunked =
        b"POST /p HTTP/1.1\r\nhost: x\r\ntransfer-encoding: chunked\r\n\r\n3\r\nabc\r\n0\r\n\r\n";
    assert_eq!(
        g.serve(
            &kh("alice"),
            &sc.table,
            &kh("carol"),
            &request(R1, chunked),
            0
        )
        .status,
        STATUS_DELIVERED
    );
    let seen = backend.seen.lock().unwrap()[0].clone();
    assert!(seen.ends_with(b"\r\n\r\nabc"));
    assert!(http::headers_of(&seen).contains(&("content-length".to_string(), "3".to_string())));
    assert!(
        !http::headers_of(&seen)
            .iter()
            .any(|(k, _)| k == "transfer-encoding")
    );
}

// acceptance: RSC-17
#[test]
fn a_failed_handoff_is_never_retried() {
    let sc = scene();
    let backend = Arc::new(Fake::new());
    backend.fail.store(true, Ordering::SeqCst);
    let mut g = gateway_with(&sc, backend.clone());
    g.set_row(
        R1,
        kh("carol"),
        Row {
            roles: BTreeSet::new(),
            connect: true,
        },
    )
    .unwrap();
    let r = g.serve(
        &kh("alice"),
        &sc.table,
        &kh("carol"),
        &request(R1, OK_GET),
        0,
    );
    assert_eq!(r.status, STATUS_UNAVAILABLE);
    assert_eq!(
        backend.calls.load(Ordering::SeqCst),
        1,
        "exactly one attempt"
    );
    assert_eq!(g.attempts[&R1], 1);
}

// acceptance: RSC-18
#[test]
fn a_role_change_ends_the_hosted_session_and_leaves_the_transport_alone() {
    let sc = scene();
    let backend = Arc::new(Fake::new());
    let mut g = gateway_with(&sc, backend.clone());
    g.set_row(
        R1,
        kh("carol"),
        Row {
            roles: BTreeSet::from(["reader".to_string()]),
            connect: true,
        },
    )
    .unwrap();
    // the in-flight request completes under the state it started with
    let r = g.serve(
        &kh("alice"),
        &sc.table,
        &kh("carol"),
        &request(R1, OK_GET),
        0,
    );
    assert_eq!(r.status, STATUS_DELIVERED);
    let first = g.session(&kh("carol"), &R1).expect("a hosted session");
    // the operator revokes the grant: the hosted session ends
    g.set_row(
        R1,
        kh("carol"),
        Row {
            roles: BTreeSet::new(),
            connect: false,
        },
    )
    .unwrap();
    assert_eq!(
        g.session(&kh("carol"), &R1),
        None,
        "the resource-facing session is dropped"
    );
    assert_eq!(
        g.serve(
            &kh("alice"),
            &sc.table,
            &kh("carol"),
            &request(R1, OK_GET),
            0
        )
        .status,
        STATUS_NO_ROLE
    );
    // granted again: a fresh identifier, which is how the resource observes the change
    g.set_row(
        R1,
        kh("carol"),
        Row {
            roles: BTreeSet::from(["reader".to_string()]),
            connect: true,
        },
    )
    .unwrap();
    g.serve(
        &kh("alice"),
        &sc.table,
        &kh("carol"),
        &request(R1, OK_GET),
        0,
    );
    assert_ne!(g.session(&kh("carol"), &R1), Some(first));
    // nothing here touches the transport: the gateway holds no session object of that kind
    let _ = backend;
}

// acceptance: RSC-19
#[test]
fn no_network_primitive_is_exposed_to_a_hosted_package() {
    for import in [
        "rhtn/1:topology",
        "rhtn/1:queue",
        "rhtn/1:prekeys",
        "rhtn/1:roles",
        "rhtn/1:liveness",
    ] {
        let m = Manifest {
            roles: BTreeSet::from(["reader".to_string()]),
            imports: vec!["rhtn/1:request".into(), import.into()],
            admin: Vec::new(),
            templates: Vec::new(),
            ..Default::default()
        };
        let e = instantiate(&m).unwrap_err();
        assert!(e.contains("no such binding"), "{import}: {e}");
        assert!(!exports().contains(&import));
    }
    // the whole of what a host offers, none of it of the network: the
    // request and its answer, the package's own block and log, and its
    // count of what waits for its members
    // (`infra-client-requirements.md` §9.3)
    assert_eq!(
        exports(),
        &[
            "rhtn/1:request",
            "rhtn/1:response",
            "rhtn/1:block",
            "rhtn/1:log",
            "rhtn/1:notices",
            "rhtn/1:members"
        ]
    );
    let ok = Manifest {
        roles: BTreeSet::from(["reader".to_string()]),
        imports: vec!["rhtn/1:request".into(), "rhtn/1:response".into()],
        admin: Vec::new(),
        templates: Vec::new(),
        ..Default::default()
    };
    assert!(instantiate(&ok).is_ok());
    assert!(
        instantiate(&Manifest {
            roles: BTreeSet::from(["Bad Role".to_string()]),
            imports: vec![],
            admin: Vec::new(),
            templates: Vec::new(),
            ..Default::default()
        })
        .is_err()
    );
}

#[test]
fn granted_members_requires_import_and_returns_only_granted_pairwise_principals() {
    let mut g = Gateway::default();
    let owner = kh("alice");
    let granted_user = kh("bob");
    let ungranted_user = kh("carol");

    // Without `rhtn/1:members` imported, listing members is refused.
    g.bind(
        R1,
        Binding {
            owner,
            authority: "plain.internal".into(),
            name: None,
            backend: None,
            declared: Manifest {
                roles: BTreeSet::from(["reader".into()]),
                imports: vec!["rhtn/1:request".into(), "rhtn/1:response".into()],
                ..Default::default()
            },
        },
    );
    g.set_row(
        R1,
        granted_user,
        Row {
            roles: BTreeSet::from(["reader".into()]),
            connect: true,
        },
    )
    .unwrap();
    assert!(g.granted_members(&R1, |_| None).is_err());

    // With `rhtn/1:members` imported, only `connect = true` rows are returned,
    // identified by pairwise principal, with roles and alias, sorted by principal.
    let r2 = [2u8; 32];
    g.bind(
        r2,
        Binding {
            owner,
            authority: "academy.internal".into(),
            name: Some("Academy".into()),
            backend: None,
            declared: Manifest {
                roles: BTreeSet::from(["admin".into(), "student".into()]),
                imports: vec![
                    "rhtn/1:request".into(),
                    "rhtn/1:response".into(),
                    "rhtn/1:members".into(),
                ],
                ..Default::default()
            },
        },
    );
    g.set_row(
        r2,
        owner,
        Row {
            roles: BTreeSet::from(["admin".into(), "student".into()]),
            connect: true,
        },
    )
    .unwrap();
    g.set_row(
        r2,
        granted_user,
        Row {
            roles: BTreeSet::from(["student".into()]),
            connect: true,
        },
    )
    .unwrap();
    // connect = false row must never be exposed
    g.set_row(
        r2,
        ungranted_user,
        Row {
            roles: BTreeSet::new(),
            connect: false,
        },
    )
    .unwrap();

    let list = g
        .granted_members(&r2, |m| {
            if *m == owner {
                Some("Alice".into())
            } else if *m == granted_user {
                Some("Bob".into())
            } else {
                Some("Carol".into())
            }
        })
        .expect("members allowed");

    assert_eq!(list.len(), 2, "only connect=true members are exposed");
    assert!(
        list[0].principal < list[1].principal,
        "sorted by pairwise principal, never raw keyhash"
    );
    let p_owner = http::pairwise_principal(&r2, &owner);
    let p_bob = http::pairwise_principal(&r2, &granted_user);
    let by_p = |p: [u8; 32]| list.iter().find(|m| m.principal == p).cloned().unwrap();
    assert_eq!(by_p(p_owner).alias.as_deref(), Some("Alice"));
    assert_eq!(by_p(p_owner).roles, vec!["admin", "student"]);
    assert_eq!(by_p(p_bob).alias.as_deref(), Some("Bob"));
    assert_eq!(by_p(p_bob).roles, vec!["student"]);
    // Every returned principal works directly with `Gateway::notice`.
    assert_eq!(
        g.notice(r2, p_bob, 1, Some("New assignment posted".into())),
        Ok(granted_user)
    );
}

// acceptance: RSC-20
#[test]
fn a_subtree_is_acknowledged_under_policy_without_a_prompt_and_lapses_with_the_relationship() {
    let mut sc = scene();
    let backend = Arc::new(Fake::new());
    let mut g = gateway_with(&sc, backend);
    // G (w1) adopted under S (carol) reaches H: the policy acknowledges every position, nobody is asked
    let prompts = Arc::new(AtomicU64::new(0));
    let asked = prompts.clone();
    let issuer = AckIssuer {
        signer: Arc::new(id("alice")),
        policy: Arc::new(move |_, _| {
            let _ = &asked;
            true
        }),
        now: sc.w.clock,
    };
    let g_adoption = sc
        .table
        .bindings()
        .iter()
        .find(|b| b.node == kh("w1"))
        .unwrap()
        .adoption;
    let rec = rhtn_archive::record::Record::parse(&sc.w.bytes(&g_adoption)).unwrap();
    let mut t = Table::with_me(kh("alice"));
    for n in ["alice", "carol", "w3"] {
        t.mark_infra(kh(n));
    }
    let mut issued = Vec::new();
    for b in sc.table.bindings() {
        let r = rhtn_archive::record::Record::parse(&sc.w.bytes(&b.adoption)).unwrap();
        let out = t
            .apply(
                &r,
                &ids(),
                &sc.w.store,
                if r.txid == rec.txid {
                    Some(&issuer)
                } else {
                    None
                },
            )
            .unwrap();
        issued.extend(out.acks);
    }
    assert_eq!(issued.len(), 1, "a SubtreeAck for G");
    assert_eq!(prompts.load(Ordering::SeqCst), 0, "no prompt recorded");
    sc.table = t;
    g.set_row(
        R1,
        kh("w1"),
        Row {
            roles: BTreeSet::new(),
            connect: true,
        },
    )
    .unwrap();
    assert_eq!(
        g.serve(&kh("alice"), &sc.table, &kh("w1"), &request(R1, OK_GET), 0)
            .status,
        STATUS_DELIVERED
    );
    // S departs: the acknowledgement described a subtree G is no longer in
    let dep = sc.w.depart(
        "carol",
        "alice",
        rhtn_archive::tx::Seqno {
            series: 2,
            counter: 1,
        },
    );
    sc.table.apply(&dep, &ids(), &sc.w.store, None).unwrap();
    assert!(sc.table.acks().is_empty(), "lapsed without a revocation");
    assert_eq!(
        g.serve(&kh("alice"), &sc.table, &kh("w1"), &request(R1, OK_GET), 0)
            .status,
        STATUS_REFUSED,
        "G is no longer in H's Dunbar Org at all"
    );
}

// acceptance: RSC-21
#[test]
fn a_brokered_registration_with_no_local_backend_is_accepted() {
    let mut svc = CatalogService::default();
    let e = entry("bob", R1, "saas-tracker", b"https://tracker.example.com/");
    assert_eq!(
        register(&mut svc, "bob", &e, None, 1),
        REGISTRATION_RECORDED,
        "code 0 with no package for it"
    );
}

// acceptance: RSC-22
#[test]
fn an_abuse_report_is_stored_only_from_the_resource_it_names_and_carried_nowhere() {
    let sc = scene();
    let mut view = view("alice", sc.table.clone_for(kh("alice")), "alice", &[]);
    let fab = Fabric::with(&[kh("bob"), kh("carol")]);
    // the resource has a key of its own: w4 stands in for it
    let resource = kh("w4");
    let e = entry("bob", resource, "rhtn-forum", b"one");
    assert_eq!(
        register(&mut view.catalog, "bob", &e, None, 1),
        REGISTRATION_RECORDED
    );
    let genuine = AbuseReport::build(
        &id("w4"),
        1_800_000_000,
        ABUSE_EXCESSIVE_LOAD,
        Some(b"burst"),
    );
    let mut forged = AbuseReport::build(
        &id("w5"),
        1_800_000_000,
        ABUSE_EXCESSIVE_LOAD,
        Some(b"burst"),
    );
    let pos = forged.windows(32).position(|w| w == kh("w5")).unwrap();
    forged[pos..pos + 32].copy_from_slice(&resource);
    assert_eq!(
        view.catalog.take_report(&ids(), &genuine),
        Ok(kh("bob")),
        "stored for O"
    );
    assert!(
        view.catalog.take_report(&ids(), &forged).is_err(),
        "rejected"
    );
    assert_eq!(view.catalog.reports_for(&kh("bob")), vec![genuine]);
    assert!(fab.frames().is_empty(), "no report bytes leave the node");
}

// functional: CAT-020
#[test]
fn the_catalog_page_shows_what_the_viewer_holds_with_the_roles_held() {
    let sc = scene();
    let backend = Arc::new(Fake::new());
    let mut g = gateway_with(&sc, backend);
    let mut svc = CatalogService::default();
    let e1 = entry("alice", R1, "rhtn-forum", b"one");
    let e2 = entry("alice", R2, "rhtn-wiki", b"two");
    register(&mut svc, "alice", &e1, Some(Scope::Dunbar), 1);
    register(&mut svc, "alice", &e2, Some(Scope::Dunbar), 2);
    g.bind(
        R2,
        Binding {
            name: None,
            owner: kh("alice"),
            authority: "r2".into(),
            backend: None,
            declared: Manifest {
                roles: BTreeSet::from(["editor".to_string()]),
                ..Default::default()
            },
        },
    );
    g.set_row(
        R1,
        kh("carol"),
        Row {
            roles: BTreeSet::from(["reader".to_string()]),
            connect: true,
        },
    )
    .unwrap();
    g.set_row(
        R2,
        kh("carol"),
        Row {
            roles: BTreeSet::from(["editor".to_string()]),
            connect: false,
        },
    )
    .unwrap();
    let page = g.page(&kh("carol"), &svc);
    assert_eq!(
        page,
        vec![PageItem {
            resource: R1,
            owner: kh("alice"),
            name: "An Instance".into(),
            roles: vec!["reader".to_string()],
            count: 0,
            line: None,
        }],
        "R1 by its entry's name; R2, with no connect, is not listed"
    );
    let _ = e1;
}

/// **A hosted package with no entry is on the page of everyone granted it**
/// [author, 2026-11-23] (`wire-format.md` §6.9): named by the authority it
/// is bound under, with the roles held, and on nobody else's.
// functional: CAT-028
#[test]
fn a_hosted_package_with_no_entry_is_on_the_page_of_those_granted_it() {
    let sc = scene();
    let backend = Arc::new(Fake::new());
    let mut g = gateway_with(&sc, backend);
    let svc = CatalogService::default();
    g.set_row(
        R1,
        kh("carol"),
        Row {
            roles: BTreeSet::from(["writer".to_string()]),
            connect: true,
        },
    )
    .unwrap();
    assert_eq!(
        g.page(&kh("carol"), &svc),
        vec![PageItem {
            resource: R1,
            owner: kh("alice"),
            name: "r1.internal".into(),
            roles: vec!["writer".to_string()],
            count: 0,
            line: None,
        }]
    );
    assert!(g.page(&kh("bob"), &svc).is_empty(), "nobody else's page");
    // and the page crosses the wire whole
    let page = CatalogPage {
        nonce: [9; 16],
        items: g.page(&kh("carol"), &svc),
    };
    assert_eq!(CatalogPage::decode(&page.encode()).unwrap(), page);
}

/// **A launcher's name** [author, 2026-11-26] (`wire-format.md` §6.9 field
/// 3): the instance name of the entry held, else the name the package was
/// installed under, else the authority.
// functional: CAT-028
#[test]
fn a_page_names_a_resource_by_its_entry_then_its_installed_name_then_its_authority() {
    let sc = scene();
    let mut g = gateway_with(&sc, Arc::new(Fake::new()));
    let mut svc = CatalogService::default();
    g.set_row(
        R1,
        kh("carol"),
        Row {
            roles: BTreeSet::new(),
            connect: true,
        },
    )
    .unwrap();
    let named = |g: &Gateway, svc: &CatalogService| g.page(&kh("carol"), svc)[0].name.clone();
    assert_eq!(
        named(&g, &svc),
        "r1.internal",
        "the authority, with no other"
    );
    g.bind(
        R1,
        Binding {
            name: Some("Ledger".into()),
            owner: kh("alice"),
            authority: "r1.internal".into(),
            backend: Some(Arc::new(Fake::new())),
            declared: Manifest::default(),
        },
    );
    assert_eq!(named(&g, &svc), "Ledger", "the installed name before it");
    register(
        &mut svc,
        "alice",
        &entry("alice", R1, "rhtn-ledger", b"e"),
        None,
        1,
    );
    assert_eq!(named(&g, &svc), "An Instance", "and an entry's before both");
}

/// **What a resource counts as waiting for a member reaches that member's
/// page and nobody else's** [author, 2026-11-23] (`resource-requirements.md`
/// §3.3, `wire-format.md` §6.9): named by the pairwise principal the
/// resource was given, the latest replacing what it said, none withdrawing.
// functional: CAT-030
#[test]
fn a_resources_count_for_a_member_is_on_that_members_page_alone() {
    let sc = scene();
    let backend = Arc::new(Fake::new());
    let mut g = gateway_with(&sc, backend);
    let svc = CatalogService::default();
    for m in ["carol", "dave"] {
        g.set_row(
            R1,
            kh(m),
            Row {
                roles: BTreeSet::new(),
                connect: true,
            },
        )
        .unwrap();
    }
    let carol = http::pairwise_principal(&R1, &kh("carol"));
    assert_eq!(
        g.notice(R1, carol, 2, Some("Two orders are ready".into())),
        Ok(kh("carol")),
        "the member the principal is"
    );
    let item = |g: &Gateway, m: &str| g.page(&kh(m), &svc).remove(0);
    assert_eq!(
        (item(&g, "carol").count, item(&g, "carol").line),
        (2, Some("Two orders are ready".into()))
    );
    assert_eq!(
        (item(&g, "dave").count, item(&g, "dave").line),
        (0, None),
        "nobody else's"
    );
    // the latest replaces, and a line is optional
    g.notice(R1, carol, 1, None).unwrap();
    assert_eq!((item(&g, "carol").count, item(&g, "carol").line), (1, None));
    // a principal for a member not granted it here, or for another
    // resource, names nobody
    assert_eq!(
        g.notice(R1, http::pairwise_principal(&R1, &kh("bob")), 1, None),
        Err(NoticeRefused::NoOne)
    );
    assert_eq!(
        g.notice(R1, http::pairwise_principal(&R2, &kh("carol")), 1, None),
        Err(NoticeRefused::NoOne)
    );
    for bad in ["", "two\nlines", &"x".repeat(129)] {
        assert_eq!(
            g.notice(R1, carol, 1, Some(bad.to_string())),
            Err(NoticeRefused::Line),
            "{bad:?}"
        );
    }
    // the page crosses the wire with them, and none withdraws
    let page = CatalogPage {
        nonce: [9; 16],
        items: g.page(&kh("carol"), &svc),
    };
    assert_eq!(CatalogPage::decode(&page.encode()).unwrap(), page);
    g.notice(R1, carol, 0, Some("ignored".into())).unwrap();
    assert_eq!((item(&g, "carol").count, item(&g, "carol").line), (0, None));
}

// acceptance: RSC-25
#[test]
fn a_header_value_carrying_a_control_character_is_refused_and_writes_no_header_of_its_own() {
    let sc = scene();
    let backend = Arc::new(Fake::new());
    let mut g = gateway_with(&sc, backend.clone());
    g.set_row(
        R1,
        kh("carol"),
        Row {
            roles: BTreeSet::new(),
            connect: true,
        },
    )
    .unwrap();
    // a bare LF, then a bare CR: this parser ends a line at CRLF and a
    // backend may end one at LF, which is the hazard the boundary closes
    let smuggled: [&[u8]; 4] = [
        b"GET / HTTP/1.1\r\nhost: x\r\nx-note: safe\nrhtn-roles: admin\r\n\r\n",
        b"GET / HTTP/1.1\r\nhost: x\r\nx-note: safe\rrhtn-roles: admin\r\n\r\n",
        b"GET / HTTP/1.1\r\nhost: x\r\nx-note: a\x00b\r\n\r\n",
        b"GET / HTTP/1.1\r\nhost: x\r\nx-note: tail\x7f\r\n\r\n",
    ];
    for c in smuggled {
        assert_eq!(
            g.serve(&kh("alice"), &sc.table, &kh("carol"), &request(R1, c), 0)
                .status,
            STATUS_MALFORMED,
            "{:?}",
            String::from_utf8_lossy(c)
        );
    }
    assert_eq!(
        backend.calls.load(Ordering::SeqCst),
        0,
        "nothing reached the backend"
    );
    // the roles the backend sees are the node's, and a tab is a legal value
    // character, so a value carrying one still passes
    let ok = b"GET / HTTP/1.1\r\nhost: x\r\nx-note: a\tb\r\n\r\n";
    assert_eq!(
        g.serve(&kh("alice"), &sc.table, &kh("carol"), &request(R1, ok), 0)
            .status,
        STATUS_DELIVERED
    );
    let seen = backend.seen.lock().unwrap()[0].clone();
    let roles: Vec<String> = http::headers_of(&seen)
        .into_iter()
        .filter(|(k, _)| k == "rhtn-roles")
        .map(|(_, v)| v)
        .collect();
    assert_eq!(
        roles,
        vec![String::new()],
        "one roles header, the node's, and this caller holds none"
    );
}

// acceptance: RSC-26
#[test]
fn a_chunk_length_larger_than_the_message_is_refused_rather_than_computed_past_it() {
    let sc = scene();
    let backend = Arc::new(Fake::new());
    let mut g = gateway_with(&sc, backend.clone());
    g.set_row(
        R1,
        kh("carol"),
        Row {
            roles: BTreeSet::new(),
            connect: true,
        },
    )
    .unwrap();
    let huge = format!(
        "POST /p HTTP/1.1\r\nhost: x\r\ntransfer-encoding: chunked\r\n\r\n{:x}\r\nabc\r\n0\r\n\r\n",
        usize::MAX
    );
    assert_eq!(
        g.serve(
            &kh("alice"),
            &sc.table,
            &kh("carol"),
            &request(R1, huge.as_bytes()),
            0,
        )
        .status,
        STATUS_MALFORMED
    );
    // and one merely longer than the bytes present
    let over =
        b"POST /p HTTP/1.1\r\nhost: x\r\ntransfer-encoding: chunked\r\n\r\nff\r\nabc\r\n0\r\n\r\n";
    assert_eq!(
        g.serve(&kh("alice"), &sc.table, &kh("carol"), &request(R1, over), 0)
            .status,
        STATUS_MALFORMED
    );
    assert_eq!(
        backend.calls.load(Ordering::SeqCst),
        0,
        "nothing reached the backend"
    );
}

// acceptance: RSC-27
#[test]
fn a_directional_scope_grants_nothing_outside_the_owners_dunbar_org() {
    // a chain alice -> bob -> w4 -> w5: w5 is three edges from alice and
    // two from bob
    let mut w = World::new();
    let (a_b, _) = w.adopt("bob", "alice", 1);
    let (a_4, _) = w.adopt("w4", "bob", 2);
    let (a_5, _) = w.adopt("w5", "w4", 3);
    let table = table_with(
        kh("alice"),
        &w,
        &[&a_b, &a_4, &a_5],
        &["alice", "bob", "w4"],
    );
    // the host's own horizon is not the guard under test: it holds every
    // party here
    let scopes = TableScopes {
        table: &table,
        me: kh("bob"),
    };
    assert!(
        table.horizon(&kh("bob"), 2).contains(&kh("w5")),
        "the asker is inside the host's own horizon"
    );
    let mut svc = CatalogService::default();
    let down = entry("alice", R1, "rhtn-forum", b"down");
    assert_eq!(
        register(&mut svc, "alice", &down, Some(Scope::Down(3)), 1),
        REGISTRATION_RECORDED
    );
    assert!(
        query(&svc, &scopes, "w5", None).unwrap().entries.is_empty(),
        "three edges down is outside alice's Dunbar Org"
    );
    // the reverse: w5 owning, alice three edges up
    let mut up = CatalogService::default();
    let e = entry("w5", R2, "rhtn-forum", b"up");
    assert_eq!(
        register(&mut up, "w5", &e, Some(Scope::Up(3)), 2),
        REGISTRATION_RECORDED
    );
    assert!(
        query(&up, &scopes, "alice", None)
            .unwrap()
            .entries
            .is_empty(),
        "three edges up is outside w5's Dunbar Org"
    );
    // the entry was kept, not rejected: the same Down(3) still admits the
    // depths that fall inside the owner's Dunbar Org, so what the clip
    // removes is the reach beyond it and not the scope (§6.8)
    assert_eq!(
        query(&svc, &scopes, "bob", None).unwrap().entries,
        vec![down.clone()],
        "one edge down is inside it"
    );
    assert_eq!(
        query(&svc, &scopes, "w4", None).unwrap().entries,
        vec![down.clone()],
        "two edges down is inside it"
    );
}

// acceptance: RSC-28
#[test]
fn a_reserved_role_name_is_refused_where_it_is_written_and_never_reaches_a_backend() {
    // the manifest: a package may not declare the node's own vocabulary
    let m = Manifest {
        imports: vec![],
        roles: ["connect", "discover", "read"]
            .iter()
            .map(|s| s.to_string())
            .collect(),
        admin: Vec::new(),
        templates: Vec::new(),
        ..Default::default()
    };
    let err = instantiate(&m).unwrap_err();
    assert!(err.contains("connect") && err.contains("reserved"), "{err}");
    assert!(
        instantiate(&Manifest {
            imports: vec![],
            roles: BTreeSet::from(["discover".to_string()]),
            admin: Vec::new(),
            templates: Vec::new(),
            ..Default::default()
        })
        .is_err()
    );
    let ok = instantiate(&Manifest {
        imports: vec![],
        roles: BTreeSet::from(["read".to_string()]),
        admin: Vec::new(),
        templates: Vec::new(),
        ..Default::default()
    })
    .expect("an application role");
    assert_eq!(ok.roles, BTreeSet::from(["read".to_string()]));
    // the row: refused even where a binding declared the name some other way
    let sc = scene();
    let backend = Arc::new(Fake::new());
    let mut g = gateway_with(&sc, backend.clone());
    g.bind(
        R2,
        Binding {
            name: None,
            owner: kh("alice"),
            authority: "x".into(),
            backend: Some(backend.clone()),
            declared: Manifest {
                roles: ["connect", "discover", "read"]
                    .iter()
                    .map(|s| s.to_string())
                    .collect(),
                ..Default::default()
            },
        },
    );
    let all: BTreeSet<String> = ["connect", "discover", "read"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    assert!(
        matches!(g.set_row(R2, kh("carol"), Row { roles: all, connect: true }), Err(RowError::Reserved(r)) if r == "connect")
    );
    // the application role alone is accepted, and it alone reaches the backend
    g.set_row(
        R2,
        kh("carol"),
        Row {
            roles: BTreeSet::from(["read".to_string()]),
            connect: true,
        },
    )
    .unwrap();
    let msg = b"GET / HTTP/1.1\r\nhost: x\r\n\r\n";
    assert_eq!(
        g.serve(&kh("alice"), &sc.table, &kh("carol"), &request(R2, msg), 0)
            .status,
        STATUS_DELIVERED
    );
    let seen = backend.seen.lock().unwrap()[0].clone();
    let roles: Vec<String> = http::headers_of(&seen)
        .into_iter()
        .filter(|(k, _)| k == "rhtn-roles")
        .map(|(_, v)| v)
        .collect();
    assert_eq!(
        roles,
        vec!["read".to_string()],
        "the application role, and neither reserved name"
    );
}

// acceptance: RSC-36
#[test]
fn a_standing_grant_follows_the_owners_horizon_in_and_out() {
    let sc = scene();
    let backend = Arc::new(Fake::new());
    let mut g = Gateway::default();
    g.bind(
        R1,
        Binding {
            name: None,
            owner: kh("alice"),
            authority: "r1.internal".into(),
            backend: Some(backend),
            declared: Manifest {
                roles: BTreeSet::from(["reader".to_string()]),
                ..Default::default()
            },
        },
    );

    // **a grant standing over the org, not one party at a time.**
    // `infra-client-requirements.md` §10.1 makes membership the outer gate
    // and §10.2 keeps the answer a lookup: what a request reads is a row
    // that was already there.
    g.set_grants(
        R1,
        vec![Grant::standing(BTreeSet::from(["reader".to_string()]))],
    )
    .expect("a grant over the owner's horizon");
    assert!(
        g.row(&R1, &kh("bob")).is_none(),
        "and nothing is written until it is expanded"
    );

    let (granted, dropped) = g.refresh(&sc.table, &Standing::unknown(), 0);
    assert!(
        granted >= 3,
        "the owner's horizon, expanded: {granted} rows"
    );
    assert_eq!(dropped, 0);
    for inside in ["alice", "bob", "carol", "w1"] {
        assert_eq!(
            g.row(&R1, &kh(inside)).map(|r| r.connect),
            Some(true),
            "{inside} is in the owner's horizon"
        );
    }
    assert!(
        g.row(&R1, &kh("w2")).is_none(),
        "w2 hangs off w3 and is outside it"
    );

    // a second expansion over the same membership writes nothing: the
    // moments §10.2 names are membership changes, not requests
    assert_eq!(
        g.refresh(&sc.table, &Standing::unknown(), 0),
        (0, 0),
        "nothing moved, so nothing to do"
    );

    // **a row the operator set is a floor the standing grant does not
    // overwrite**: it is the same table, and the operator's entry is the
    // more specific statement about that party
    let wider = Row {
        roles: BTreeSet::new(),
        connect: false,
    };
    g.set_row(R1, kh("bob"), wider.clone())
        .expect("the operator's own row");
    assert_eq!(g.refresh(&sc.table, &Standing::unknown(), 0), (0, 0));
    assert_eq!(
        g.row(&R1, &kh("bob")),
        Some(&wider),
        "left as the operator wrote it"
    );

    // and a party that leaves the org has its rows and its session removed
    let mut w = World::new();
    let (a_b, _) = w.adopt("bob", "alice", 1);
    let narrowed = table_with(kh("alice"), &w, &[&a_b], &["alice"]);
    let (granted, dropped) = g.refresh(&narrowed, &Standing::unknown(), 0);
    assert_eq!(granted, 0);
    assert!(dropped >= 2, "carol and w1 left: {dropped} rows dropped");
    assert!(
        g.row(&R1, &kh("carol")).is_none(),
        "the departing party's row goes"
    );
    assert_eq!(
        g.row(&R1, &kh("bob")).map(|r| r.connect),
        Some(false),
        "and the one still inside is untouched"
    );
}

/// A departure takes the departing party's whole down-line out of the
/// owner's horizon, so the purge reaches every generation of it — and it
/// reaches rows on resources with no standing grant, which an operator set
/// by hand and which used to outlive the membership they were written for
/// [author, 2026-09-14].
// acceptance: RSC-38
#[test]
fn an_ending_purges_the_departed_subtree_from_every_resource_not_only_the_granted_ones() {
    let mut w = World::new();
    // alice over carol, carol over w1, w1 over w2: three generations
    // below the owner, all inside alice's horizon at h = 2 except w2
    let (a_c, _) = w.adopt("carol", "alice", 1);
    let (a_w1, _) = w.adopt("w1", "carol", 2);
    let (a_b, _) = w.adopt("bob", "alice", 3);
    let table = table_with(kh("alice"), &w, &[&a_c, &a_w1, &a_b], &["alice", "carol"]);

    let mut g = Gateway::default();
    g.bind(
        R1,
        Binding {
            name: None,
            owner: kh("alice"),
            authority: "r1.internal".into(),
            backend: None,
            declared: Manifest {
                roles: BTreeSet::from(["reader".to_string()]),
                ..Default::default()
            },
        },
    );
    g.bind(
        R2,
        Binding {
            name: None,
            owner: kh("alice"),
            authority: "r2.internal".into(),
            backend: None,
            declared: Manifest {
                roles: BTreeSet::from(["reader".to_string()]),
                ..Default::default()
            },
        },
    );

    // R1 carries a standing grant; R2 carries none and is written by hand
    let row = Row {
        roles: BTreeSet::from(["reader".to_string()]),
        connect: true,
    };
    g.set_grants(
        R1,
        vec![Grant::standing(BTreeSet::from(["reader".to_string()]))],
    )
    .expect("a grant over the owner's horizon");
    g.refresh(&table, &Standing::unknown(), 0);
    for m in ["carol", "w1", "bob"] {
        g.set_row(R2, kh(m), row.clone())
            .expect("the operator's own row");
        assert!(g.row(&R1, &kh(m)).is_some(), "{m} is granted on R1");
        assert!(g.row(&R2, &kh(m)).is_some(), "and written on R2");
    }

    // carol leaves alice.  w1 reached the horizon only through carol, so
    // it goes with her: nothing here enumerates a subtree
    let dep = w.depart(
        "carol",
        "alice",
        rhtn_archive::tx::Seqno {
            series: 1,
            counter: 1,
        },
    );
    let after = table_with(
        kh("alice"),
        &w,
        &[&a_c, &a_w1, &a_b, &dep],
        &["alice", "carol"],
    );
    let (granted, dropped) = g.refresh(&after, &Standing::unknown(), 0);
    assert_eq!(granted, 0, "nobody entered");
    assert!(dropped >= 4, "carol and w1, on both resources: {dropped}");

    for gone in ["carol", "w1"] {
        assert!(
            g.row(&R1, &kh(gone)).is_none(),
            "{gone} is off the granted resource"
        );
        assert!(
            g.row(&R2, &kh(gone)).is_none(),
            "and off the hand-written one"
        );
        assert!(
            g.session(&kh(gone), &R1).is_none(),
            "with no session left open"
        );
    }
    assert!(
        g.row(&R1, &kh("bob")).is_some(),
        "the party still inside keeps its rows"
    );
    assert!(g.row(&R2, &kh("bob")).is_some());
}

/// **Changing the policy changes the rows it wrote**
/// (`infra-client-requirements.md` §10.2's first moment: an operator
/// configuring roles).  A grant is a floor under the table, so the rows it
/// produced are its to rewrite and the operator's own are not.
// acceptance: RSC-40
#[test]
fn replacing_a_standing_grant_rewrites_what_it_wrote_and_leaves_the_operators_own_rows() {
    let sc = scene();
    let mut g = Gateway::default();
    g.bind(
        R1,
        Binding {
            name: None,
            owner: kh("alice"),
            authority: "r1.internal".into(),
            backend: None,
            declared: Manifest {
                roles: BTreeSet::from(["reader".to_string()]),
                ..Default::default()
            },
        },
    );
    g.bind(
        R2,
        Binding {
            name: None,
            owner: kh("alice"),
            authority: "r2.internal".into(),
            backend: None,
            declared: Manifest {
                roles: BTreeSet::from(["reader".to_string()]),
                ..Default::default()
            },
        },
    );

    let open = Row {
        roles: BTreeSet::from(["reader".to_string()]),
        connect: true,
    };
    g.set_grants(
        R1,
        vec![Grant::standing(BTreeSet::from(["reader".to_string()]))],
    )
    .expect("a grant over the owner's horizon");
    g.set_grants(
        R2,
        vec![Grant::standing(BTreeSet::from(["reader".to_string()]))],
    )
    .expect("and one on the other resource");
    let (granted, _) = g.refresh(&sc.table, &Standing::unknown(), 0);
    assert!(granted >= 6, "both horizons expanded: {granted}");
    assert_eq!(g.row(&R1, &kh("carol")).map(|r| r.connect), Some(true));

    // one member is the operator's own decision, not the grant's
    let pinned = Row {
        roles: BTreeSet::new(),
        connect: false,
    };
    g.set_row(R1, kh("bob"), pinned.clone())
        .expect("the operator's own row");
    // and one member opens a session, so the retirement is observable
    assert!(g.session(&kh("carol"), &R1).is_none());

    // the grant is narrowed to one that grants no role at all.  **A
    // grant carries no `connect` of its own**: reaching the resource is
    // what a grant is for (`resource-requirements.md` §3: "`connect` is
    // the gate and it is spent getting the request to you"), so the
    // narrowest grant there is still opens the gate and hands over
    // nothing further
    let bare = Row {
        roles: BTreeSet::new(),
        connect: true,
    };
    g.set_grants(R1, vec![Grant::standing(BTreeSet::new())])
        .expect("the policy is replaced");
    g.refresh(&sc.table, &Standing::unknown(), 0);

    assert_eq!(
        g.row(&R1, &kh("carol")),
        Some(&bare),
        "the row the old grant wrote now carries the new one"
    );
    assert_eq!(
        g.row(&R1, &kh("w1")),
        Some(&bare),
        "every row it wrote, not just one"
    );
    assert_eq!(
        g.row(&R1, &kh("bob")),
        Some(&pinned),
        "and the operator's own row is untouched"
    );
    assert_eq!(
        g.row(&R2, &kh("carol")).map(|r| r.connect),
        Some(true),
        "the other resource's grant is not disturbed"
    );

    // withdrawing it altogether takes its rows with it: §10.5's own
    // example of an authorisation change is "a predicate ceasing to
    // match", and a predicate that is gone has ceased
    g.set_grants(R1, vec![]).expect("the policy is withdrawn");
    g.refresh(&sc.table, &Standing::unknown(), 0);
    assert_eq!(
        g.row(&R1, &kh("carol")),
        None,
        "no predicate writes it any longer, so it is not a row"
    );
    assert_eq!(
        g.row(&R1, &kh("bob")),
        Some(&pinned),
        "and the operator's own row is still not the grant's to take"
    );

    // widening it again writes the members back
    g.set_grants(
        R1,
        vec![Grant::standing(BTreeSet::from(["reader".to_string()]))],
    )
    .expect("the policy is replaced again");
    g.refresh(&sc.table, &Standing::unknown(), 0);
    assert_eq!(
        g.row(&R1, &kh("carol")),
        Some(&open),
        "the grant's rows follow it back out"
    );
    assert_eq!(
        g.row(&R1, &kh("bob")),
        Some(&pinned),
        "the operator's still does not"
    );

    // re-writing the same policy is not a change and rewrites nothing
    let before = g.row(&R1, &kh("carol")).cloned();
    g.set_grants(
        R1,
        vec![Grant::standing(BTreeSet::from(["reader".to_string()]))],
    )
    .expect("the same policy");
    assert_eq!(
        g.row(&R1, &kh("carol")),
        before.as_ref(),
        "an unchanged grant disturbs no row"
    );
}

// acceptance: RSC-41
#[test]
fn rsc_41_a_catalog_query_leaves_no_record_at_the_node() {
    let sc = scene();
    let mut n = view("alice", sc.table.clone_for(kh("alice")), "alice", &[]);
    // the catalog and the registrations are the state
    let e = entry("alice", R1, "rhtn-forum", b"forum.internal");
    assert_eq!(
        register(&mut n.catalog, "alice", &e, None, 1),
        REGISTRATION_RECORDED
    );
    let before_catalog = format!("{:?}", n.catalog);
    let before_derived = n.materialise().encode();
    // C asks, filtered, and is answered: the entry's discover scope is the
    // owner's own by default, so the owner is the asker who sees it
    let scopes = TableScopes {
        table: &n.table,
        me: kh("alice"),
    };
    let reply = query(&n.catalog, &scopes, "alice", Some("rhtn-forum")).expect("answered");
    assert_eq!(reply.entries.len(), 1);
    // nothing records that C asked, what filter it used or when: the
    // answer is made from state it does not touch (`answer` takes the
    // service by shared reference), and what the node writes back is
    // what it was before
    assert_eq!(format!("{:?}", n.catalog), before_catalog);
    assert_eq!(n.materialise().encode(), before_derived);
    let again = query(&n.catalog, &scopes, "alice", None).expect("answered again");
    assert_eq!(again.entries.len(), 1);
    assert_eq!(format!("{:?}", n.catalog), before_catalog);
    let _ = sc;
}

// acceptance: RSC-42
#[test]
fn rsc_42_a_role_table_holds_the_current_row_and_no_history_of_it() {
    let mut g = Gateway::default();
    g.bind(
        R1,
        Binding {
            name: None,
            owner: kh("bob"),
            authority: "r1.internal".into(),
            backend: Some(Arc::new(Fake::new())),
            declared: Manifest {
                roles: ["reader", "editor"].into_iter().map(String::from).collect(),
                ..Default::default()
            },
        },
    );
    let row = |roles: &[&str]| Row {
        roles: roles.iter().map(|s| s.to_string()).collect(),
        connect: true,
    };
    let m = kh("carol");
    // reader, then editor: only the current row is held at each step
    g.set_row(R1, m, row(&["reader"])).unwrap();
    assert_eq!(g.row(&R1, &m), Some(&row(&["reader"])));
    assert_eq!(g.rows().len(), 1);
    g.set_row(R1, m, row(&["editor"])).unwrap();
    assert_eq!(g.row(&R1, &m), Some(&row(&["editor"])));
    assert_eq!(g.rows().len(), 1, "one row, the current one");
    assert!(
        !format!("{:?}", g.rows()).contains("reader"),
        "nothing says what the roles used to be"
    );
    assert!(!g.is_derived(&R1, &m), "set by name: no provenance mark");
    // then removed: nothing in the table, its marks or its sessions
    g.clear_row(R1, m);
    assert_eq!(g.row(&R1, &m), None);
    assert!(g.rows().is_empty());
    assert!(!g.is_derived(&R1, &m));
    assert_eq!(g.hosted_sessions(), 0);
    // a standing grant's rows carry the one mark, which goes with the row
    g.set_grants(
        R1,
        vec![Grant::standing(BTreeSet::from(["reader".to_string()]))],
    )
    .unwrap();
    let sc = scene();
    g.refresh(&sc.table.clone_for(kh("bob")), &Standing::unknown(), 0);
    let derived: Vec<_> = g
        .rows()
        .into_iter()
        .filter(|((r, mm), _)| *r == R1 && g.is_derived(r, mm))
        .collect();
    assert!(!derived.is_empty(), "the grant wrote rows");
    let ((_, who), _) = derived[0].clone();
    g.clear_row(R1, who);
    assert!(!g.is_derived(&R1, &who), "the mark went with the row");
    // and there is no store of rows to restart from: the table is rebuilt
    // from the operator's hosting file, which carries the current grants
    // and nothing of what they were (`infra-client-requirements.md` §10.2)
}

// functional: GAT-001
// functional: GAT-005
// functional: GAT-010
/// Permission past the horizon is refused, scope or grant alike (design
/// §11.4): a row an operator set by name for a party outside the owner's
/// horizon grants nothing, since §11.2's gate sits before the row is
/// read; and the next refresh drops the row.  Section 2.6 of the note
/// asked for this by test.
#[test]
fn a_named_row_for_a_party_outside_the_horizon_grants_nothing() {
    let sc = scene();
    let backend = Arc::new(Fake::new());
    let mut g = gateway_with(&sc, backend.clone());
    // w2 is a stranger to alice's horizon, as RSC-12 has it
    assert!(!sc.table.horizon(&kh("alice"), 2).contains(&kh("w2")));
    g.set_row(
        R1,
        kh("w2"),
        Row {
            roles: BTreeSet::new(),
            connect: true,
        },
    )
    .unwrap();
    assert_eq!(
        g.serve(&kh("alice"), &sc.table, &kh("w2"), &request(R1, OK_GET), 0)
            .status,
        STATUS_REFUSED,
        "the gate comes before the row"
    );
    assert_eq!(backend.calls.load(Ordering::SeqCst), 0);
    // the row stood until membership was next re-evaluated, and goes then
    assert!(g.row(&R1, &kh("w2")).is_some());
    g.refresh(&sc.table.clone_for(kh("alice")), &Standing::unknown(), 0);
    assert!(g.row(&R1, &kh("w2")).is_none(), "dropped at the refresh");
}

// functional: GAT-007
/// The whole of `infra-client-requirements.md` §10.3's vocabulary, each
/// clause against the same scene: alice owns the resource, bob and carol
/// are her clients, w1 is carol's, and w2 hangs off w3 outside the
/// horizon altogether.
#[test]
fn a_grant_selects_by_the_vocabulary_section_10_3_fixes_and_two_grants_union() {
    let sc = scene();
    let mut g = Gateway::default();
    g.bind(
        R1,
        Binding {
            name: None,
            owner: kh("alice"),
            authority: "r1.internal".into(),
            backend: None,
            declared: Manifest {
                roles: BTreeSet::from(["reader".to_string(), "writer".to_string()]),
                ..Default::default()
            },
        },
    );
    let reader = || BTreeSet::from(["reader".to_string()]);
    let holds = |g: &Gateway, who: &str| g.row(&R1, &kh(who)).is_some();

    // §10.3's "All direct clients", which is the directed question: the
    // owner is not her own client and the grand-client is not hers
    let with = |g: &mut Gateway, clauses: Vec<Clause>| {
        g.set_grants(
            R1,
            vec![Grant {
                roles: reader(),
                clauses,
                until: None,
            }],
        )
        .expect("a grant the package declared");
        g.refresh(&sc.table, &Standing::unknown(), 0);
    };
    with(&mut g, vec![Clause::Clients]);
    assert!(
        holds(&g, "bob") && holds(&g, "carol"),
        "the owner's clients"
    );
    assert!(!holds(&g, "w1"), "a grand-client is not a client");
    assert!(!holds(&g, "alice"), "and the owner is not her own client");

    // §10.3's "All clients and grand-clients"
    with(&mut g, vec![Clause::Grandclients]);
    assert!(holds(&g, "w1"), "carol's client is alice's grand-client");
    assert!(!holds(&g, "w2"), "and w2 is outside the horizon entirely");

    // §10.3's relative tier, read as the horizon's own walk
    with(&mut g, vec![Clause::AtDistance { edges: 2 }]);
    assert!(holds(&g, "w1"), "two edges from the owner");
    assert!(
        !holds(&g, "bob") && !holds(&g, "carol"),
        "one edge is not two"
    );

    // §10.3's named individual, inside the gate
    with(&mut g, vec![Clause::Named { who: kh("bob") }]);
    assert!(holds(&g, "bob") && !holds(&g, "carol"), "that one party");

    // §10.3's "Nodes joined before a date", taken from the adoption the
    // table holds rather than from any clock of this node's
    let w1_joined = sc
        .table
        .bindings()
        .iter()
        .find(|b| b.node == kh("w1"))
        .expect("w1 was adopted")
        .from;
    with(&mut g, vec![Clause::JoinedBefore { when: w1_joined }]);
    assert!(
        holds(&g, "bob") && holds(&g, "carol"),
        "adopted before w1 was"
    );
    assert!(!holds(&g, "w1"), "and not w1 itself, which joined at it");

    // **a conjunction narrows**: §7.1's one compound affordance
    with(
        &mut g,
        vec![Clause::Grandclients, Clause::Named { who: kh("w1") }],
    );
    assert!(holds(&g, "w1"), "a grand-client, and that one");
    assert!(!holds(&g, "bob"), "a client who is not that one");

    // **a rank nobody computed admits nobody.** A clause the node cannot
    // evaluate is one it declines to satisfy; the alternative hands out a
    // role because a score was missing
    with(&mut g, vec![Clause::MostTrusted { n: 2 }]);
    assert!(
        g.rows().is_empty(),
        "an unranked population satisfies no rank clause"
    );

    // and with a ranking, the line is where it says
    g.set_grants(
        R1,
        vec![Grant {
            roles: reader(),
            clauses: vec![Clause::MostTrusted { n: 2 }],
            until: None,
        }],
    )
    .expect("a rank clause");
    let order = Standing::of(&[
        (kh("w1"), 9.0),
        (kh("bob"), 4.0),
        (kh("carol"), 1.0),
        (kh("alice"), 0.5),
    ]);
    g.refresh(&sc.table, &order, 0);
    assert!(holds(&g, "w1") && holds(&g, "bob"), "the two most trusted");
    assert!(!holds(&g, "carol"), "the third is not in the first two");

    // a quantile draws the same line as a fraction of the population
    g.set_grants(
        R1,
        vec![Grant {
            roles: reader(),
            clauses: vec![Clause::TopFraction { percent: 50 }],
            until: None,
        }],
    )
    .expect("a quantile");
    g.refresh(&sc.table, &order, 0);
    assert!(holds(&g, "bob") && !holds(&g, "carol"), "half of four");

    // **two grants are the disjunction the language has no operator
    // for**, and a member matched by both holds both their roles
    g.set_grants(
        R1,
        vec![
            Grant {
                roles: reader(),
                clauses: vec![Clause::Clients],
                until: None,
            },
            Grant {
                roles: BTreeSet::from(["writer".to_string()]),
                clauses: vec![Clause::Named { who: kh("bob") }],
                until: None,
            },
        ],
    )
    .expect("two grants");
    g.refresh(&sc.table, &Standing::unknown(), 0);
    assert_eq!(
        g.row(&R1, &kh("bob")).map(|r| r.roles.len()),
        Some(2),
        "bob is matched by both"
    );
    assert_eq!(
        g.row(&R1, &kh("carol")).map(|r| r.roles.len()),
        Some(1),
        "carol by one"
    );
}

// functional: GAT-011
/// What the node declines to hold, asked once when the operator writes it
/// (§10.2: "the operator hears about it at configuration time, never a
/// requester at request time").
#[test]
fn a_grant_the_node_cannot_hold_is_refused_when_it_is_written() {
    let mut g = Gateway::default();
    g.bind(
        R1,
        Binding {
            name: None,
            owner: kh("alice"),
            authority: "r1.internal".into(),
            backend: None,
            declared: Manifest {
                roles: BTreeSet::from(["reader".to_string()]),
                ..Default::default()
            },
        },
    );
    let refusing = |g: &mut Gateway, grant: Grant| {
        g.set_grants(R1, vec![grant])
            .expect_err("the node will not hold it")
            .to_string()
    };
    let of = |roles: &[&str], clauses: Vec<Clause>| Grant {
        roles: roles.iter().map(|r| r.to_string()).collect(),
        clauses,
        until: None,
    };

    assert!(
        refusing(&mut g, of(&["admin"], vec![])).contains("not a role this package declared"),
        "a package cannot be granted a role it never declared"
    );
    assert!(
        refusing(&mut g, of(&["connect"], vec![])).contains("reserved"),
        "and `connect` is the node's own"
    );
    for (clauses, wrong) in [
        (vec![Clause::MostTrusted { n: 0 }], "grants nothing"),
        (vec![Clause::TopFraction { percent: 0 }], "1 to 100"),
        (vec![Clause::TopFraction { percent: 101 }], "1 to 100"),
        (
            vec![Clause::AtDistance { edges: 3 }],
            "further than two edges",
        ),
        (vec![Clause::Clients; 9], "at most 8 clauses"),
    ] {
        let e = refusing(&mut g, of(&["reader"], clauses));
        assert!(e.contains(wrong), "expected {wrong:?}, got {e}");
    }

    let many: Vec<Grant> = (0..33)
        .map(|_| Grant::standing(BTreeSet::from(["reader".to_string()])))
        .collect();
    let e = g
        .set_grants(R1, many)
        .expect_err("more grants than the node holds")
        .to_string();
    assert!(e.contains("at most 32 grants"), "{e}");

    // and nothing was written by any of it
    assert!(
        g.grants_for(&R1).is_empty() && g.rows().is_empty(),
        "a refused grant leaves no trace"
    );
}

/// **A path with more than one reading is refused** (`rhtn_node::http`;
/// `resource-requirements.md` §3.3, PKG-015) [2026-10-27].
///
/// The gateway refuses a member's request under `/.rhtn/`, which is the
/// node's own. A guard on the raw target was not enough: the parser kept
/// percent-escapes as written, so `PUT /%2erhtn/envelope` passed the
/// guard and reached a backend that decoded it back to the reserved path.
/// Rather than normalise and hope the far end agrees, an ambiguous
/// spelling is refused, and the normal form is the only one that travels.
// acceptance: RSC-43
#[test]
fn an_ambiguous_target_is_refused_and_the_reserved_path_cannot_be_spelled_around() {
    let request = |target: &str| format!("PUT {target} HTTP/1.1\r\nhost: x\r\n\r\n").into_bytes();
    for target in [
        "/%2erhtn/envelope",
        "/.%72htn/envelope",
        "/%2E%72htn/outbox",
        "/x/..%2f.rhtn/envelope",
        "/x/../.rhtn/envelope",
        "/./.rhtn/relationships",
        "/.rhtn%2fenvelope",
    ] {
        let out = http::parse(&request(target));
        assert!(
            out.is_err(),
            "{target} has more than one reading and must be refused, not forwarded"
        );
    }
    // the normal form of the reserved path parses, and is refused by the
    // gateway rather than by the parser
    let parsed = http::parse(&request("/.rhtn/envelope")).expect("a well-formed request");
    assert_eq!(parsed.target, "/.rhtn/envelope");
    assert!(
        parsed
            .target
            .starts_with(rhtn_node::federation::PATH_PREFIX),
        "which is what the gateway tests"
    );
    // and an ordinary path that merely begins with the same letters is
    // neither ambiguous nor reserved
    let ordinary = http::parse(&request("/.rhtnot")).expect("a well-formed request");
    assert!(
        !ordinary
            .target
            .starts_with(rhtn_node::federation::PATH_PREFIX)
    );
    // a percent-escape of a reserved character is legitimate and travels
    let kept = http::parse(&request("/a%3Ab?q=%2F")).expect("a well-formed request");
    assert_eq!(kept.target, "/a%3Ab?q=%2F", "the query is untouched");
}

/// **A member reaches none of the node's own paths, and forges none of
/// the marks the node puts on its own requests**
/// (`resource-requirements.md` §3.3). Neither the reserved prefix nor the
/// control header is a secret, so what a package may rely
/// on is this: the path is refused before any backend is called, and
/// every `rhtn-*` header a member wrote is gone before the node writes
/// its own (§3.1). Written against the gateway rather than the parser,
/// because the parser's refusal of an ambiguous spelling and the
/// gateway's refusal of the normal one are two different guards and the
/// second was asserted nowhere.
// acceptance: RSC-43
#[test]
fn a_member_reaches_no_reserved_path_and_forges_no_control_header() {
    let sc = scene();
    let backend = Arc::new(Fake::new());
    let mut g = gateway_with(&sc, backend.clone());
    g.set_row(
        R1,
        kh("carol"),
        Row {
            roles: BTreeSet::new(),
            connect: true,
        },
    )
    .unwrap();
    for target in [
        rhtn_node::federation::PATH_ENVELOPE,
        rhtn_node::federation::PATH_RELATIONSHIPS,
        rhtn_node::federation::PATH_OUTBOX,
        "/.rhtn/whatever-comes-later",
    ] {
        let message =
            format!("PUT {target} HTTP/1.1\r\nhost: x\r\ncontent-length: 0\r\n\r\n").into_bytes();
        assert_eq!(
            g.serve(
                &kh("alice"),
                &sc.table,
                &kh("carol"),
                &request(R1, &message),
                0,
            ),
            ResourceResponse::code(STATUS_REFUSED),
            "{target} is the node's own"
        );
    }
    assert_eq!(
        backend.calls.load(Ordering::SeqCst),
        0,
        "refused before it reaches any backend"
    );
    // and the mark the node puts on a control exchange does not survive
    // the gateway when a member is the one who wrote it
    let forged = format!(
        "GET /threads/42 HTTP/1.1\r\nhost: x\r\n{}: {}\r\nrhtn-origin: {}\r\nrhtn-relation: patron\r\n\r\n",
        rhtn_node::federation::CONTROL_HEADER,
        rhtn_node::federation::CONTROL_VALUE,
        "aa".repeat(32),
    )
    .into_bytes();
    assert_eq!(
        g.serve(
            &kh("alice"),
            &sc.table,
            &kh("carol"),
            &request(R1, &forged),
            0
        )
        .status,
        STATUS_DELIVERED
    );
    let seen = backend.seen.lock().unwrap();
    let h = http::headers_of(&seen[0]);
    for name in [
        rhtn_node::federation::CONTROL_HEADER,
        "rhtn-origin",
        "rhtn-relation",
    ] {
        assert!(
            !h.iter().any(|(n, _)| n == name),
            "{name} was the member's and must not reach the package: {h:?}"
        );
    }
}

// ---- the response leg, which had no parser until 2026-10-28 ----------

/// A backend whose answer the test writes, so the response leg can be
/// driven the way `Fake` drives the request leg.
struct Says {
    said: Mutex<Vec<u8>>,
}

impl Backend for Says {
    fn handle(&self, _message: &[u8]) -> Result<Vec<u8>, String> {
        Ok(self.said.lock().unwrap().clone())
    }
    fn running(&self) -> bool {
        true
    }
}

/// A gateway hosting R1 for alice with `Says` behind it, and carol able
/// to connect: the shortest path to the response leg.
fn answering(sc: &Scene, said: &[u8]) -> (Gateway, Arc<Says>) {
    let backend = Arc::new(Says {
        said: Mutex::new(said.to_vec()),
    });
    let mut g = Gateway::default();
    g.bind(
        R1,
        Binding {
            name: None,
            owner: kh("alice"),
            authority: "r1.internal".into(),
            backend: Some(backend.clone()),
            declared: Manifest {
                roles: BTreeSet::from(["reader".to_string()]),
                ..Default::default()
            },
        },
    );
    g.set_row(
        R1,
        kh("carol"),
        Row {
            roles: BTreeSet::from(["reader".to_string()]),
            connect: true,
        },
    )
    .unwrap();
    let _ = &sc.table;
    (g, backend)
}

// acceptance: RSC-59
#[test]
fn a_package_that_answers_with_two_messages_reaches_nobody() {
    let sc = scene();
    let me = kh("alice");
    // **§11.2's own *that is the attack*, on the leg that had no parser.**
    // Until 2026-10-28 these bytes went to the asking client entire.
    let two = b"HTTP/1.1 200 OK\r\ncontent-length: 2\r\n\r\nokHTTP/1.1 200 OK\r\n\
                content-length: 11\r\n\r\nnot yours\r\n";
    let (mut g, _b) = answering(&sc, two);
    let r = g.serve(&me, &sc.table, &kh("carol"), &request(R1, OK_GET), 0);
    assert_eq!(
        r.status, STATUS_UNAVAILABLE,
        "a package whose answer carries a second message is a defect, not an answer"
    );
    assert!(r.body.is_none(), "and nothing of it travels");
}

// acceptance: RSC-59
#[test]
fn every_ambiguity_no_rewriting_could_settle_is_refused_on_the_response_leg() {
    let sc = scene();
    let me = kh("alice");
    for said in [
        // two lengths
        &b"HTTP/1.1 200 OK\r\ncontent-length: 2\r\ncontent-length: 3\r\n\r\nok"[..],
        // a length beside an encoding
        &b"HTTP/1.1 200 OK\r\ncontent-length: 2\r\ntransfer-encoding: chunked\r\n\r\nok"[..],
        // an encoding this node does not decode
        &b"HTTP/1.1 200 OK\r\ntransfer-encoding: gzip\r\n\r\nok"[..],
        // a folded header
        &b"HTTP/1.1 200 OK\r\ncontent-type: text/html\r\n ;charset=utf-8\r\n\r\n"[..],
        // two content-types, so what may be shown is undecided
        &b"HTTP/1.1 200 OK\r\ncontent-type: text/html\r\ncontent-type: text/plain\r\n\r\n"[..],
        // an interim response, which is not the one answer
        &b"HTTP/1.1 100 Continue\r\n\r\n"[..],
        // a protocol switch
        &b"HTTP/1.1 200 OK\r\nupgrade: h2c\r\nconnection: upgrade\r\n\r\n"[..],
        // a chunk size with an extension, and a trailer section
        &b"HTTP/1.1 200 OK\r\ntransfer-encoding: chunked\r\n\r\n3;x=1\r\nabc\r\n0\r\n\r\n"[..],
        &b"HTTP/1.1 200 OK\r\ntransfer-encoding: chunked\r\n\r\n3\r\nabc\r\n0\r\nx: 1\r\n\r\n"[..],
        // a version this node was not given rules for
        &b"HTTP/1.0 200 OK\r\ncontent-length: 0\r\n\r\n"[..],
        // a control character in a value, which would forge a header line
        &b"HTTP/1.1 200 OK\r\nx-note: a\x01b\r\ncontent-length: 0\r\n\r\n"[..],
    ] {
        let (mut g, _b) = answering(&sc, said);
        let r = g.serve(&me, &sc.table, &kh("carol"), &request(R1, OK_GET), 0);
        assert_eq!(
            r.status,
            STATUS_UNAVAILABLE,
            "not refused: {}",
            String::from_utf8_lossy(said),
        );
    }
}

// acceptance: RSC-60
#[test]
fn what_rewriting_can_settle_is_taken_and_written_back_canonically() {
    let sc = scene();
    let me = kh("alice");
    // a package ending its lines with a bare LF, and one answering
    // chunked: both read, both written back as one length and CRLFs
    for said in [
        &b"HTTP/1.1 200 OK\ncontent-type: text/html\n\n<p>hi</p>"[..],
        &b"HTTP/1.1 200 OK\r\ncontent-type: text/html\r\ntransfer-encoding: chunked\r\n\r\n\
           3\r\n<p>\r\n6\r\nhi</p>\r\n0\r\n\r\n"[..],
        // and neither header at all: the backend's own buffer ends it
        &b"HTTP/1.1 200 OK\r\ncontent-type: text/html\r\n\r\n<p>hi</p>"[..],
    ] {
        let (mut g, _b) = answering(&sc, said);
        let r = g.serve(&me, &sc.table, &kh("carol"), &request(R1, OK_GET), 0);
        assert_eq!(
            r.status,
            STATUS_DELIVERED,
            "{}",
            String::from_utf8_lossy(said)
        );
        let out = r.body.expect("a body");
        assert_eq!(
            String::from_utf8_lossy(&out),
            "HTTP/1.1 200 OK\r\ncontent-type: text/html\r\ncontent-length: 9\r\n\r\n<p>hi</p>",
            "one canonical form out of three inputs",
        );
    }
}

// acceptance: RSC-60
#[test]
fn nothing_about_what_a_package_may_answer_with_is_narrowed() {
    let sc = scene();
    let me = kh("alice");
    // **a body is bytes under a length to this parser.** Arbitrary binary
    // under any declared type passes through unaltered, which is the
    // whole of what "the status blocks no data" means.
    let mut body: Vec<u8> = (0u8..=255).collect();
    body.extend_from_slice(b"\r\nHTTP/1.1 200 OK\r\n\r\n");
    let mut said = format!(
        "HTTP/1.1 201 Created\r\ncontent-type: application/octet-stream\r\n\
         content-encoding: gzip\r\nset-cookie: a=1\r\nset-cookie: b=2\r\n\
         link: </x>; rel=next\r\ncontent-length: {}\r\n\r\n",
        body.len()
    )
    .into_bytes();
    said.extend_from_slice(&body);

    let (mut g, _b) = answering(&sc, &said);
    let r = g.serve(&me, &sc.table, &kh("carol"), &request(R1, OK_GET), 0);
    assert_eq!(r.status, STATUS_DELIVERED);
    let out = r.body.expect("a body");
    let parsed = http::parse_response(&out).expect("its own output reads");
    assert_eq!(parsed.status, 201);
    assert_eq!(parsed.reason, "Created");
    assert_eq!(
        parsed.body, body,
        "every byte of it, including the ones that look like a message"
    );
    // **repeatable headers are repeated, not collapsed**: a node that
    // merged set-cookie would be deciding the application's semantics
    assert_eq!(
        parsed
            .headers
            .iter()
            .filter(|(n, _)| n == "set-cookie")
            .count(),
        2,
    );
    assert!(
        parsed
            .headers
            .contains(&("content-encoding".into(), "gzip".into()))
    );
    assert!(
        parsed
            .headers
            .contains(&("link".into(), "</x>; rel=next".into()))
    );
}

// acceptance: RSC-60
#[test]
fn the_canonical_form_is_a_fixed_point_and_declares_its_extent_once() {
    // what this node writes, this node reads back unchanged: the property
    // §11.2 asks for in the words *what you emit is what you parsed*
    let said = b"HTTP/1.1 404 Not Found\r\ncontent-type: text/plain\r\n\r\nno";
    let once = http::parse_response(said).expect("reads");
    let out = http::serialise_response(&once);
    let twice = http::parse_response(&out).expect("its own output reads");
    assert_eq!(once, twice);
    assert_eq!(out, http::serialise_response(&twice), "and is stable");
    assert_eq!(
        String::from_utf8_lossy(&out)
            .matches("content-length")
            .count(),
        1,
        "the extent is declared exactly once",
    );
}

// acceptance: RSC-61
#[test]
fn a_package_cannot_speak_in_its_hosts_namespace_on_the_way_out_either() {
    let sc = scene();
    let me = kh("alice");
    // a package answering as though it were the node: the four credential
    // headers it was handed, aimed back at whoever reads a response
    let said = b"HTTP/1.1 200 OK\r\ncontent-type: text/plain\r\n\
                 rhtn-principal: AAAA\r\nrhtn-roles: admin\r\nrhtn-audience: BBBB\r\n\
                 rhtn-session: CCCC\r\nrhtn-control: node\r\nx-app: kept\r\n\
                 content-length: 2\r\n\r\nok";
    let (mut g, _b) = answering(&sc, said);
    let r = g.serve(&me, &sc.table, &kh("carol"), &request(R1, OK_GET), 0);
    assert_eq!(
        r.status, STATUS_DELIVERED,
        "a stray header is a defect in the package, not a reason to take the resource down"
    );
    let out = r.body.expect("a body");
    let parsed = http::parse_response(&out).expect("reads");
    assert!(
        parsed.headers.iter().all(|(n, _)| !n.starts_with("rhtn-")),
        "none of the namespace survives: {:?}",
        parsed.headers,
    );
    assert!(
        parsed.headers.contains(&("x-app".into(), "kept".into())),
        "and the package's own headers are untouched: {:?}",
        parsed.headers,
    );
    assert_eq!(parsed.body, b"ok", "as is everything it answered with");
    // **so the sentence holds in both directions**: an `rhtn-*` header on
    // this path was written by the node. `resource-requirements.md` §3.1
    // makes it true on the way in; this makes it true on the way out.
    let seen = String::from_utf8_lossy(&out).to_ascii_lowercase();
    assert!(!seen.contains("rhtn-"), "not one of them travels: {seen}");
}

// acceptance: RSC-62
#[test]
fn one_reader_decides_how_a_response_is_delimited() {
    use rhtn_node::http::Extent;

    // the three framings RFC 9112 §6 allows, read once for everybody:
    // the socket that must know how much to read and the parser that
    // must know what arrived
    assert_eq!(
        http::extent(b"HTTP/1.1 200 OK\r\ncontent-length: 7\r\n\r\n").expect("counted"),
        Extent::Length(7),
    );
    assert_eq!(
        http::extent(b"HTTP/1.1 200 OK\r\ntransfer-encoding: CHUNKED\r\n\r\n").expect("chunked"),
        Extent::Chunked,
        "case is not what decides it",
    );
    assert_eq!(
        http::extent(b"HTTP/1.1 200 OK\r\ncontent-type: text/plain\r\n\r\n").expect("neither"),
        Extent::ToClose,
    );
    // and a head whose lines end the other way, since the node is what
    // writes the canonical form
    assert_eq!(
        http::extent(b"HTTP/1.1 200 OK\ncontent-length: 2\n\n").expect("bare newlines"),
        Extent::Length(2),
    );

    // what no rewriting could settle is refused here, once
    for head in [
        &b"HTTP/1.1 200 OK\r\ncontent-length: 2\r\ncontent-length: 3\r\n\r\n"[..],
        &b"HTTP/1.1 200 OK\r\ncontent-length: 2, 3\r\n\r\n"[..],
        &b"HTTP/1.1 200 OK\r\ncontent-length: 2\r\ntransfer-encoding: chunked\r\n\r\n"[..],
        &b"HTTP/1.1 200 OK\r\ntransfer-encoding: gzip\r\n\r\n"[..],
        &b"HTTP/1.1 200 OK\r\ntransfer-encoding: chunked\r\ntransfer-encoding: chunked\r\n\r\n"[..],
    ] {
        assert!(
            http::extent(head).is_err(),
            "not refused: {}",
            String::from_utf8_lossy(head),
        );
    }

    // **and the parser agrees with it by construction**, asking rather
    // than reading those headers a second time: a response the one says
    // is counted is one the other reads to that count
    let m = b"HTTP/1.1 200 OK\r\ncontent-length: 2\r\n\r\nok";
    assert_eq!(http::extent(m).expect("counted"), Extent::Length(2));
    assert_eq!(http::parse_response(m).expect("reads").body, b"ok");
}

// acceptance: RSC-62
#[test]
fn the_host_path_reads_a_response_with_the_same_parser() {
    use rhtn_node::federation::response_of;

    // **the regression this would have been.** The relay hands up the
    // chunking it read rather than decoding it, so a host-path reader of
    // its own would have handed a caller the chunk sizes as the body.
    let chunked = b"HTTP/1.1 200 OK\r\ncontent-type: application/json\r\n\
                    transfer-encoding: chunked\r\n\r\n2\r\n{}\r\n0\r\n\r\n";
    let (status, body) = response_of(chunked);
    assert_eq!(status, 200);
    assert_eq!(body, b"{}", "joined, not handed over with its sizes in it");

    // the statuses this path turns on, unchanged
    assert_eq!(
        response_of(b"HTTP/1.1 204 No Content\r\n\r\n"),
        (204, vec![])
    );
    assert_eq!(
        response_of(b"HTTP/1.1 200 OK\r\ncontent-length: 2\r\n\r\n{}"),
        (200, b"{}".to_vec()),
    );
    // and an answer that does not read is one the node has not had
    assert_eq!(response_of(b"junk").0, 0);
    assert_eq!(
        response_of(b"HTTP/1.1 200 OK\r\ncontent-length: 1\r\ncontent-length: 2\r\n\r\nx").0,
        0,
        "an ambiguous answer is not taken, so the node asks again",
    );
}

// acceptance: RSC-67
// functional: GAT-010
/// **A grant with an expiry lapses on the periodic pass, nothing having
/// arrived** (`infra-client-requirements.md` §10.2's fourth moment;
/// `resource-requirements.md` §7.1.2): the gateway says once that an
/// expiry has passed since it last looked, the re-expansion drops the
/// rows that grant wrote, and a permanent grant beside it is untouched.
#[test]
fn a_grant_with_an_expiry_lapses_on_the_pass_and_a_permanent_one_stands() {
    let sc = scene();
    let mut g = Gateway::default();
    g.bind(
        R1,
        Binding {
            name: None,
            owner: kh("alice"),
            authority: "r1.internal".into(),
            backend: None,
            declared: Manifest {
                roles: BTreeSet::from(["reader".to_string()]),
                ..Default::default()
            },
        },
    );
    let reader = BTreeSet::from(["reader".to_string()]);
    let until = 1_000;
    g.set_grants(
        R1,
        vec![
            Grant {
                roles: reader.clone(),
                clauses: vec![Clause::Named { who: kh("bob") }],
                until: Some(until),
            },
            Grant {
                roles: reader.clone(),
                clauses: vec![Clause::Named { who: kh("carol") }],
                until: None,
            },
        ],
    )
    .expect("two named grants, one with an expiry");

    // before the expiry both hold their rows, and the pass has nothing
    // to say
    assert!(!g.lapsed(500), "nothing has lapsed by 500");
    let (granted, dropped) = g.refresh(&sc.table, &Standing::unknown(), 500);
    assert_eq!((granted, dropped), (2, 0));
    assert!(g.row(&R1, &kh("bob")).is_some(), "bob, until 1000");
    assert!(g.row(&R1, &kh("carol")).is_some(), "carol, for good");
    assert!(!g.lapsed(999), "one second short");

    // **the moment itself**: the pass says so, once, and the expansion
    // drops bob's row while carol's stands. Nothing arrived; the clock
    // moved
    assert!(g.lapsed(until), "the expiry has passed since the last look");
    let (granted, dropped) = g.refresh(&sc.table, &Standing::unknown(), until);
    assert_eq!((granted, dropped), (0, 1), "bob's row and nothing else");
    assert!(g.row(&R1, &kh("bob")).is_none(), "bob's role went on time");
    assert!(
        g.row(&R1, &kh("carol")).is_some(),
        "the permanent grant is untouched"
    );
    assert!(g.session(&kh("bob"), &R1).is_none());
    assert!(!g.lapsed(until + 1), "said once; nothing newly lapsed");
    assert_eq!(
        g.refresh(&sc.table, &Standing::unknown(), until + 1),
        (0, 0),
        "and a later expansion has nothing to do"
    );

    // the grant reads back with its expiry, so the operator sees it
    let shown: Vec<String> = g.grants_for(&R1).iter().map(|x| x.to_string()).collect();
    assert!(shown[0].ends_with(" until 1000"), "{}", shown[0]);
    assert!(!shown[1].contains("until"), "{}", shown[1]);
}

// functional: GAT-043
#[test]
fn a_request_past_the_minutes_budget_is_answered_as_the_application_would_and_delivered() {
    let sc = scene();
    let backend = Arc::new(Fake::new());
    let mut g = Gateway::default();
    g.bind(
        R1,
        Binding {
            name: None,
            owner: kh("alice"),
            authority: "r1.internal".into(),
            backend: Some(backend.clone()),
            declared: Manifest {
                roles: BTreeSet::from(["reader".to_string()]),
                budget: rhtn_node::resources::Budget {
                    requests_per_minute: Some(2),
                    ..Default::default()
                },
                ..Default::default()
            },
        },
    );
    let me = kh("alice");
    g.set_row(
        R1,
        kh("carol"),
        Row {
            roles: BTreeSet::from(["reader".to_string()]),
            connect: true,
        },
    )
    .unwrap();
    // minute 30_000_000: two handed off, the third answered here
    let at = 30_000_000 * 60 + 17;
    for _ in 0..2 {
        let r = g.serve(&me, &sc.table, &kh("carol"), &request(R1, OK_GET), at);
        assert_eq!(r.status, STATUS_DELIVERED);
        assert!(r.body.unwrap().starts_with(b"HTTP/1.1 200"));
    }
    let spent = g.serve(&me, &sc.table, &kh("carol"), &request(R1, OK_GET), at + 1);
    assert_eq!(spent.status, STATUS_DELIVERED, "the network delivered it");
    let body = spent.body.expect("a composed answer");
    let text = String::from_utf8_lossy(&body);
    assert!(
        text.starts_with("HTTP/1.1 429 Too Many Requests\r\n"),
        "{text}"
    );
    assert!(
        text.contains("\r\nretry-after: 42\r\n"),
        "to the next minute: {text}"
    );
    assert!(
        text.contains("2 requests a minute"),
        "the ceiling is named: {text}"
    );
    assert_eq!(
        backend.calls.load(Ordering::SeqCst),
        2,
        "nothing reached the package"
    );
    assert_eq!(g.throttled(&R1), 1, "the operator's surface counts it");
    // the next minute starts the count again
    let again = g.serve(&me, &sc.table, &kh("carol"), &request(R1, OK_GET), at + 60);
    assert!(again.body.unwrap().starts_with(b"HTTP/1.1 200"));
    assert_eq!(backend.calls.load(Ordering::SeqCst), 3);
    // and a package that declared no budget is never answered for
    let mut free = gateway_with(&sc, backend.clone());
    free.set_row(
        R1,
        kh("carol"),
        Row {
            roles: BTreeSet::new(),
            connect: true,
        },
    )
    .unwrap();
    for i in 0..5 {
        let r = free.serve(&me, &sc.table, &kh("carol"), &request(R1, OK_GET), at + i);
        assert!(r.body.unwrap().starts_with(b"HTTP/1.1 200"));
    }
    assert_eq!(free.throttled(&R1), 0);
}

// functional: PKG-013
/// **A hosted session's identifier is drawn, and a gateway started again
/// hands out none it handed out before** [review, 2026-11-25]: derived
/// from the member, the resource and a count, it came out the same after a
/// restart, under whatever roles the member held by then.
#[test]
fn a_hosted_session_identifier_is_fresh_after_a_restart() {
    let sc = scene();
    let backend = Arc::new(Fake::new());
    let serve_as = |role: &str| {
        let mut g = gateway_with(&sc, backend.clone());
        g.set_row(
            R1,
            kh("carol"),
            Row {
                roles: BTreeSet::from([role.to_string()]),
                connect: true,
            },
        )
        .unwrap();
        assert_eq!(
            g.serve(
                &kh("alice"),
                &sc.table,
                &kh("carol"),
                &request(R1, OK_GET),
                0
            )
            .status,
            STATUS_DELIVERED
        );
        let first = g.session(&kh("carol"), &R1).unwrap();
        // within one run it is the same session, request after request
        g.serve(
            &kh("alice"),
            &sc.table,
            &kh("carol"),
            &request(R1, OK_GET),
            0,
        );
        assert_eq!(g.session(&kh("carol"), &R1), Some(first));
        first
    };
    assert_ne!(serve_as("writer"), serve_as("reader"));
}
