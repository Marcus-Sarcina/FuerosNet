//! The profiles a node holds and serves (`wire-format.md` §7.11;
//! `infra-client-requirements.md` §6.2): taken only from the subject
//! named, replaced only by a later one, served to anyone, and kept across
//! a restart.

mod common;

use common::*;
use rhtn_archive::profile::*;
use rhtn_archive::submission::{
    ProfilePublication, SUBMISSION_ACCEPTED, SUBMISSION_REFUSED, SubmissionReply,
};
use rhtn_archive::topology::Table;

const SUBNET: [u8; 32] = [0xdb; 32];

fn publish(n: &mut rhtn_node::view::NodeView, peer: &str, profile: Vec<u8>, nonce: u8) -> u64 {
    let body = ProfilePublication {
        profile,
        nonce: [nonce; 16],
    }
    .encode();
    let reply = rhtn_node::submissions::profile(n, &ids(), &kh(peer), &body).expect("a reply");
    let r = SubmissionReply::decode(&reply).unwrap();
    assert_eq!(r.nonce, [nonce; 16], "the nonce is echoed");
    r.code
}

// acceptance: SES-32
#[test]
fn a_profile_is_taken_from_its_subject_alone_and_replaced_only_by_a_later_one() {
    let mut n = view("bob", Table::with_me(kh("bob")), "alice", &[]);
    let carols =
        |alias: &str, at: u64| Profile::build(&id("carol"), &SUBNET, KIND_OWN, alias, None, at);
    // carol's own is taken
    assert_eq!(
        publish(&mut n, "carol", carols("Carol", 10), 1),
        SUBMISSION_ACCEPTED
    );
    assert!(n.profiles.get(&kh("carol"), &SUBNET, KIND_OWN).is_some());
    // one naming another party is refused, however well signed
    let alices = Profile::build(&id("alice"), &SUBNET, KIND_OWN, "Alice", None, 10);
    assert_eq!(publish(&mut n, "carol", alices, 2), SUBMISSION_REFUSED);
    assert!(n.profiles.get(&kh("alice"), &SUBNET, KIND_OWN).is_none());
    // an earlier one does not replace what is held, nor an equal one
    assert_eq!(
        publish(&mut n, "carol", carols("Earlier", 9), 3),
        SUBMISSION_REFUSED
    );
    assert_eq!(
        publish(&mut n, "carol", carols("Same", 10), 4),
        SUBMISSION_REFUSED
    );
    assert_eq!(
        Profile::parse(n.profiles.get(&kh("carol"), &SUBNET, KIND_OWN).unwrap())
            .unwrap()
            .alias,
        "Carol"
    );
    // a later one does
    assert_eq!(
        publish(&mut n, "carol", carols("Caroline", 11), 5),
        SUBMISSION_ACCEPTED
    );
    assert_eq!(
        Profile::parse(n.profiles.get(&kh("carol"), &SUBNET, KIND_OWN).unwrap())
            .unwrap()
            .alias,
        "Caroline"
    );
    // the subnet's profile is taken from whoever signed it: that the
    // signer is the root is a convention the node does not check
    let league = Profile::build(
        &id("carol"),
        &SUBNET,
        KIND_SUBNET,
        "Bowling League",
        None,
        1,
    );
    assert_eq!(publish(&mut n, "carol", league, 6), SUBMISSION_ACCEPTED);
    assert_eq!(n.profiles.len(), 2, "one per (subject, subnet, kind)");
}

// acceptance: SES-33
#[test]
fn the_latest_profile_is_served_to_anyone_and_nothing_is_said_of_what_is_not_held() {
    let mut n = view("bob", Table::with_me(kh("bob")), "alice", &[]);
    let p = Profile::build(
        &id("carol"),
        &SUBNET,
        KIND_OWN,
        "Carol",
        Some((IMAGE_PNG, b"img")),
        5,
    );
    assert_eq!(publish(&mut n, "carol", p.clone(), 1), SUBMISSION_ACCEPTED);
    let ask = |subject: &str, kind: u64| {
        ProfileRequest {
            subject: kh(subject),
            subnet: SUBNET,
            kind,
            nonce: [3; 16],
        }
        .encode()
    };
    let r = ProfileReply::decode(&n.profiles.answer(&ask("carol", KIND_OWN)).unwrap()).unwrap();
    assert_eq!(r.nonce, [3; 16]);
    assert_eq!(
        r.profile.as_deref(),
        Some(p.as_slice()),
        "the profile, byte for byte"
    );
    let r = ProfileReply::decode(&n.profiles.answer(&ask("carol", KIND_SUBNET)).unwrap()).unwrap();
    assert_eq!((r.profile, r.code), (None, Some(FAIL_UNKNOWN)));
    let r = ProfileReply::decode(&n.profiles.answer(&ask("w1", KIND_OWN)).unwrap()).unwrap();
    assert_eq!((r.profile, r.code), (None, Some(FAIL_UNKNOWN)));
    assert!(
        n.profiles.answer(b"\x00").is_none(),
        "not a request: no reply"
    );
}

// acceptance: SES-32
#[test]
fn profiles_are_kept_where_the_store_is_and_come_back_after_a_restart() {
    let dir = std::env::temp_dir().join(format!("rhtn-profiles-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut s = rhtn_node::profiles::ProfileStore::at(&dir).unwrap();
    let p = Profile::build(&id("carol"), &SUBNET, KIND_OWN, "Carol", None, 5);
    s.publish(&ids(), &p).expect("taken");
    let again = rhtn_node::profiles::ProfileStore::at(&dir).unwrap();
    assert_eq!(again.get(&kh("carol"), &SUBNET, KIND_OWN), Some(&p));
    // and a later one written through replaces the file
    let later = Profile::build(&id("carol"), &SUBNET, KIND_OWN, "Caroline", None, 6);
    s.publish(&ids(), &later).expect("taken");
    let third = rhtn_node::profiles::ProfileStore::at(&dir).unwrap();
    assert_eq!(third.get(&kh("carol"), &SUBNET, KIND_OWN), Some(&later));
    assert_eq!(third.len(), 1);
    let _ = std::fs::remove_dir_all(&dir);
}

// acceptance: SUB-13
#[test]
fn sub_13_a_node_holds_the_current_profile_and_no_history_of_its_publications() {
    let dir = std::env::temp_dir().join(format!("rhtn-profiles-history-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut n = view("bob", Table::with_me(kh("bob")), "alice", &[]);
    n.profiles = rhtn_node::profiles::ProfileStore::at(&dir).unwrap();
    let hex = |b: &[u8]| b.iter().map(|x| format!("{x:02x}")).collect::<String>();
    let subject_dir = dir.join("profiles").join(hex(&kh("carol")));
    let inspect = |s: &rhtn_node::profiles::ProfileStore, current: &[u8], note: &str| {
        assert_eq!(
            s.get(&kh("carol"), &SUBNET, KIND_OWN).map(Vec::as_slice),
            Some(current),
            "{note}: the current profile"
        );
        assert_eq!(s.len(), 1, "{note}: no prior profile");
        // on disk: one file, named by subnet and kind and never by time
        // or count, holding the profile's bytes and nothing more
        let files = files_under(&dir);
        assert_eq!(
            files,
            vec![subject_dir.join(format!("{}-{KIND_OWN}", hex(&SUBNET)))],
            "{note}: one file and nothing else"
        );
        assert_eq!(
            std::fs::read(&files[0]).unwrap(),
            current,
            "{note}: the profile alone"
        );
    };
    let first = Profile::build(
        &id("carol"),
        &SUBNET,
        KIND_OWN,
        "Carol",
        None,
        1_800_000_000,
    );
    assert_eq!(
        publish(&mut n, "carol", first.clone(), 1),
        SUBMISSION_ACCEPTED
    );
    inspect(&n.profiles, &first, "after the first");
    let later = Profile::build(
        &id("carol"),
        &SUBNET,
        KIND_OWN,
        "Caroline",
        None,
        1_800_003_600,
    );
    assert_eq!(
        publish(&mut n, "carol", later.clone(), 2),
        SUBMISSION_ACCEPTED
    );
    inspect(&n.profiles, &later, "after the later one");
    // after a save and a restart, the same and nothing more
    n.profiles.save(&dir).unwrap();
    let again = rhtn_node::profiles::ProfileStore::at(&dir).unwrap();
    inspect(&again, &later, "after a restart");
    let _ = std::fs::remove_dir_all(&dir);
}

/// `Profile` field 8 carries the subject's signed `EncryptionKey` (§7.11,
/// §2.5) on `KIND_OWN` profiles so horizon members can seal direct messages
/// without meeting or scanning a card. A mismatched encryption key or one
/// placed on `KIND_SUBNET` is refused, and `NodeView::answer_profile` serves
/// a field-8 profile only to the subject or requesters within 2 hops of the
/// subject.
#[test]
fn own_profile_carries_verified_encryption_key_and_refuses_mismatch_or_subnet_kind() {
    let mut n = view("bob", Table::with_me(kh("bob")), "alice", &[]);
    let carol = id("carol");
    let carol_ek = rhtn_crypto::encryption_key::own(&carol);
    let own = Profile::build_with_encryption_key(
        &carol,
        &SUBNET,
        KIND_OWN,
        "Carol",
        None,
        1_800_000_001,
        Some(&carol_ek),
    )
    .expect("KIND_OWN accepts encryption key");
    let parsed = Profile::parse(&own).expect("profile with field 8 parses");
    assert_eq!(parsed.encryption_key.as_deref(), Some(carol_ek.as_slice()));
    assert_eq!(publish(&mut n, "carol", own, 11), SUBMISSION_ACCEPTED);

    // Reply round-trips field 8 intact via raw store
    let req = ProfileRequest {
        subject: kh("carol"),
        subnet: SUBNET,
        kind: KIND_OWN,
        nonce: [12; 16],
    }
    .encode();
    let reply = ProfileReply::decode(&n.profiles.answer(&req).expect("reply")).unwrap();
    let fetched = Profile::parse(reply.profile.as_deref().expect("profile held")).unwrap();
    assert_eq!(
        fetched.encryption_key.as_deref(),
        Some(carol_ek.as_slice()),
        "ProfileReply preserves field 8 EncryptionKey"
    );

    // An EncryptionKey belonging to another identity (alice) inside carol's
    // profile fails schema validation (field 8 subject != field 1 subject).
    let alice_ek = rhtn_crypto::encryption_key::own(&id("alice"));
    let bad = Profile::build_with_encryption_key(
        &carol,
        &SUBNET,
        KIND_OWN,
        "Carol",
        None,
        1_800_000_002,
        Some(&alice_ek),
    )
    .expect("builder encodes mismatched key for schema refusal test");
    assert!(
        Profile::parse(&bad).is_err(),
        "schema rejects a profile whose EncryptionKey names another identity"
    );
    assert!(
        rhtn_node::submissions::profile(
            &mut n,
            &ids(),
            &kh("carol"),
            &ProfilePublication {
                profile: bad,
                nonce: [13; 16],
            }
            .encode(),
        )
        .is_none(),
        "ProfilePublication containing a mismatched EncryptionKey fails wire decode"
    );

    // build_with_encryption_key refuses field 8 on KIND_SUBNET instead of
    // silently dropping it.
    assert!(
        Profile::build_with_encryption_key(
            &carol,
            &SUBNET,
            KIND_SUBNET,
            "Malkovich Reach",
            None,
            1_800_000_003,
            Some(&carol_ek),
        )
        .is_err(),
        "KIND_SUBNET must refuse an encryption key"
    );
    let subnet_prof = Profile::build_with_encryption_key(
        &carol,
        &SUBNET,
        KIND_SUBNET,
        "Malkovich Reach",
        None,
        1_800_000_003,
        None,
    )
    .expect("KIND_SUBNET without encryption key succeeds");
    let sp = Profile::parse(&subnet_prof).expect("subnet profile parses");
    assert!(sp.encryption_key.is_none());
}

/// `NodeView::answer_profile` gates `KIND_OWN` profiles carrying field 8
/// (`EncryptionKey`) to the subject or requesters within 2 hops of the subject
/// so strangers cannot harvest encryption keys for cold calls without a card.
// functional: PAY-027
#[test]
fn field_8_profile_is_served_only_to_horizon_members_and_subject() {
    let mut w = World::new();
    let (adopt_bob, _p1) = w.adopt("bob", "alice", 1);
    let (adopt_carol, _p2) = w.adopt("carol", "bob", 1);
    let (adopt_c1, _p3) = w.adopt("c1", "carol", 1);
    let t = table_with(kh("alice"), &w, &[&adopt_bob, &adopt_carol, &adopt_c1], &[]);
    let mut n = view("alice", t, "alice", &[]);

    let carol = id("carol");
    let carol_ek = rhtn_crypto::encryption_key::own(&carol);
    let own = Profile::build_with_encryption_key(
        &carol,
        &SUBNET,
        KIND_OWN,
        "Carol",
        None,
        1_800_000_010,
        Some(&carol_ek),
    )
    .unwrap();
    assert_eq!(
        publish(&mut n, "carol", own.clone(), 20),
        SUBMISSION_ACCEPTED
    );

    let req = ProfileRequest {
        subject: kh("carol"),
        subnet: SUBNET,
        kind: KIND_OWN,
        nonce: [21; 16],
    }
    .encode();

    // Subject itself receives the profile.
    let self_reply = ProfileReply::decode(&n.answer_profile(&kh("carol"), &req).unwrap()).unwrap();
    assert_eq!(self_reply.profile.as_deref(), Some(own.as_slice()));

    // Alice (grandpatron, distance 2) receives the profile.
    let gp_reply = ProfileReply::decode(&n.answer_profile(&kh("alice"), &req).unwrap()).unwrap();
    assert_eq!(gp_reply.profile.as_deref(), Some(own.as_slice()));

    // c1 (subordinate, distance 1) receives the profile.
    let sub_reply = ProfileReply::decode(&n.answer_profile(&kh("c1"), &req).unwrap()).unwrap();
    assert_eq!(sub_reply.profile.as_deref(), Some(own.as_slice()));

    // w1 (unconnected stranger) is refused with FAIL_UNKNOWN.
    let stranger_reply = ProfileReply::decode(&n.answer_profile(&kh("w1"), &req).unwrap()).unwrap();
    assert_eq!(
        (stranger_reply.profile, stranger_reply.code),
        (None, Some(FAIL_UNKNOWN)),
        "stranger must not receive a field-8 profile"
    );

    // A 3-hop party (alice -> bob -> carol -> c1 -> w2? Test alice asking for c1: distance 3!)
    let c1 = id("c1");
    let c1_ek = rhtn_crypto::encryption_key::own(&c1);
    let c1_own = Profile::build_with_encryption_key(
        &c1,
        &SUBNET,
        KIND_OWN,
        "C1",
        None,
        1_800_000_011,
        Some(&c1_ek),
    )
    .unwrap();
    assert_eq!(publish(&mut n, "c1", c1_own, 22), SUBMISSION_ACCEPTED);
    let ask_c1 = ProfileRequest {
        subject: kh("c1"),
        subnet: SUBNET,
        kind: KIND_OWN,
        nonce: [23; 16],
    }
    .encode();
    let three_hop =
        ProfileReply::decode(&n.answer_profile(&kh("alice"), &ask_c1).unwrap()).unwrap();
    assert_eq!(
        (three_hop.profile, three_hop.code),
        (None, Some(FAIL_UNKNOWN)),
        "a 3-hop party is outside the subject's horizon and must not receive a field-8 profile"
    );
}

/// `NodeView::client_replay_frames(&peer)` replays only records within `peer`'s
/// 2-hop trust horizon (ordered parent-before-child) and excludes records from
/// 3+ hops away or unrelated parties.
// functional: TOP-050
#[test]
fn client_replay_frames_are_filtered_to_each_peers_two_hop_horizon() {
    use rhtn_archive::record::Record;
    use rhtn_archive::topology::decode_push;

    let mut w = World::new();
    let (adopt_bob, _p1) = w.adopt("bob", "alice", 1);
    let (adopt_carol, _p2) = w.adopt("carol", "bob", 1);
    let (adopt_c1, _p3) = w.adopt("c1", "carol", 1);
    let t = table_with(kh("alice"), &w, &[&adopt_bob, &adopt_carol, &adopt_c1], &[]);
    let mut n = view("alice", t, "alice", &[]);

    struct All;
    impl rhtn_node::store::Horizon for All {
        fn within(&self, _: &rhtn_archive::Keyhash, _: usize) -> bool {
            true
        }
    }

    n.store.keep_own(adopt_bob.txid, adopt_bob.bytes.clone());
    n.store.accept(
        rhtn_node::store::KIND_TRANSACTION,
        &adopt_carol.bytes,
        &kh("bob"),
        &ids(),
        &All,
    );
    n.store
        .keep_in_force(&kh("carol"), &kh("bob"), &[adopt_carol.txid]);
    n.store.accept(
        rhtn_node::store::KIND_TRANSACTION,
        &adopt_c1.bytes,
        &kh("carol"),
        &ids(),
        &All,
    );
    n.store
        .keep_in_force(&kh("c1"), &kh("carol"), &[adopt_c1.txid]);

    let replayed_txids = |peer: &str| -> Vec<[u8; 32]> {
        n.client_replay_frames(&kh(peer))
            .into_iter()
            .filter_map(|frame| decode_push(&frame).ok())
            .filter_map(|(_, payload)| Record::parse(&payload).ok().map(|r| r.txid))
            .collect()
    };

    // Alice's 2-hop horizon is {alice, bob, carol}: gets bob & carol (bob before carol), NOT c1 (3 hops).
    let alice_seen = replayed_txids("alice");
    assert!(
        alice_seen.contains(&adopt_bob.txid),
        "alice sees bob (1 hop)"
    );
    assert!(
        alice_seen.contains(&adopt_carol.txid),
        "alice sees carol (2 hops)"
    );
    assert!(
        !alice_seen.contains(&adopt_c1.txid),
        "alice must not receive c1 (3 hops away)"
    );
    let bob_pos = alice_seen
        .iter()
        .position(|t| *t == adopt_bob.txid)
        .unwrap();
    let carol_pos = alice_seen
        .iter()
        .position(|t| *t == adopt_carol.txid)
        .unwrap();
    assert!(
        bob_pos < carol_pos,
        "parent adoption precedes child adoption"
    );

    // c1's 2-hop horizon is {c1, carol, bob}: gets carol and c1, NOT alice->bob (alice is 3 hops).
    let c1_seen = replayed_txids("c1");
    assert!(c1_seen.contains(&adopt_carol.txid), "c1 sees bob->carol");
    assert!(c1_seen.contains(&adopt_c1.txid), "c1 sees carol->c1");
    assert!(
        !c1_seen.contains(&adopt_bob.txid),
        "c1 must not receive alice->bob (alice is 3 hops from c1)"
    );

    // Unrelated stranger w1 receives no adoption records at all.
    assert!(
        replayed_txids("w1").is_empty(),
        "stranger receives no topology records"
    );
}

#[test]
fn attached_operator_session_receives_live_topology_push_from_subordinate() {
    use rhtn_node::Adjacency;
    use std::cell::RefCell;

    struct FakeAdj {
        peers: Vec<rhtn_archive::Keyhash>,
        sent: RefCell<Vec<(rhtn_archive::Keyhash, u64)>>,
    }
    impl Adjacency for FakeAdj {
        fn peers(&self) -> Vec<rhtn_archive::Keyhash> {
            self.peers.clone()
        }
        fn send(&self, peer: &rhtn_archive::Keyhash, frame_type: u64, _body: &[u8]) {
            self.sent.borrow_mut().push((*peer, frame_type));
        }
        fn request(&self, _: &rhtn_archive::Keyhash, _: u64, _: &[u8]) -> bool {
            false
        }
    }

    let mut w = World::new();
    let (adopt_bob, _p1) = w.adopt("bob", "alice", 1);
    let t = table_with(kh("alice"), &w, &[&adopt_bob], &[]);
    let mut n = view("alice", t, "alice", &[]);

    let adj = FakeAdj {
        peers: vec![kh("alice"), kh("bob")],
        sent: RefCell::new(Vec::new()),
    };

    // When alice's own operator client is NOT attached, `adjacent` excludes `me`.
    assert!(
        !n.adjacent(&adj, Some(&kh("bob"))).contains(&kh("alice")),
        "unattached operator identity must not be forwarded to"
    );

    // Once alice's phone attaches to her own delegated node, pushes from bob
    // MUST forward live to alice, while pushes from alice do not echo back.
    n.attached.insert(kh("alice"));
    assert!(
        n.adjacent(&adj, Some(&kh("bob"))).contains(&kh("alice")),
        "attached operator client must receive live pushes from subordinates"
    );
    assert!(
        !n.adjacent(&adj, Some(&kh("alice"))).contains(&kh("alice")),
        "pushes from the operator client itself must not echo back"
    );
}
