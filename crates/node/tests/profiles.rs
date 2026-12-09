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

/// `Profile` kind 2 (`KIND_ENCRYPTION_KEY`) carries the subject's signed
/// `EncryptionKey` (§7.11, §2.5) separately from the public display profile
/// (`KIND_OWN`, kind 0) so contacts outside two hops can still fetch names and
/// avatars while the encryption key stays gated to the 2-hop trust horizon.
/// Field 8 is refused on `KIND_OWN` and `KIND_SUBNET`, and a mismatched
/// encryption key is refused on `KIND_ENCRYPTION_KEY`.
#[test]
fn own_profile_carries_verified_encryption_key_and_refuses_mismatch_or_subnet_kind() {
    use rhtn_archive::profile::KIND_ENCRYPTION_KEY;

    let mut n = view("bob", Table::with_me(kh("bob")), "alice", &[]);
    let carol = id("carol");
    let carol_ek = rhtn_crypto::encryption_key::own(&carol);
    let ek_obj = Profile::build_encryption_key(&carol, &SUBNET, 1_800_000_001, &carol_ek);
    let parsed = Profile::parse(&ek_obj).expect("kind 2 encryption-key object parses");
    assert_eq!(parsed.kind, KIND_ENCRYPTION_KEY);
    assert!(parsed.alias.is_empty());
    assert!(parsed.image.is_none());
    assert_eq!(parsed.encryption_key.as_deref(), Some(carol_ek.as_slice()));
    assert_eq!(publish(&mut n, "carol", ek_obj, 11), SUBMISSION_ACCEPTED);

    // Reply round-trips field 8 intact via raw store
    let req = ProfileRequest {
        subject: kh("carol"),
        subnet: SUBNET,
        kind: KIND_ENCRYPTION_KEY,
        nonce: [12; 16],
    }
    .encode();
    let reply = ProfileReply::decode(&n.profiles.answer(&req).expect("reply")).unwrap();
    let fetched = Profile::parse(reply.profile.as_deref().expect("object held")).unwrap();
    assert_eq!(
        fetched.encryption_key.as_deref(),
        Some(carol_ek.as_slice()),
        "ProfileReply preserves field 8 EncryptionKey on KIND_ENCRYPTION_KEY"
    );

    // An EncryptionKey belonging to another identity (alice) inside carol's
    // kind-2 object fails schema validation (field 8 subject != field 1 subject).
    let alice_ek = rhtn_crypto::encryption_key::own(&id("alice"));
    let bad = Profile::build_encryption_key(&carol, &SUBNET, 1_800_000_002, &alice_ek);
    assert!(
        Profile::parse(&bad).is_err(),
        "schema rejects an encryption-key object whose EncryptionKey names another identity"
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

    // build_with_encryption_key refuses field 8 on BOTH KIND_OWN and KIND_SUBNET.
    assert!(
        Profile::build_with_encryption_key(
            &carol,
            &SUBNET,
            KIND_OWN,
            "Carol",
            None,
            1_800_000_003,
            Some(&carol_ek),
        )
        .is_err(),
        "KIND_OWN display profile must refuse an encryption key"
    );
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

/// `NodeView::answer_profile` serves public display profiles (`KIND_OWN`) to
/// anyone — including 3-hop parties and unconnected contacts — while gating
/// `KIND_ENCRYPTION_KEY` (kind 2, field 8 `EncryptionKey`) strictly to the
/// subject or requesters within 2 hops of the subject.
// functional: PAY-027
#[test]
fn field_8_profile_is_served_only_to_horizon_members_and_subject() {
    use rhtn_archive::profile::KIND_ENCRYPTION_KEY;

    let mut w = World::new();
    let (adopt_bob, _p1) = w.adopt("bob", "alice", 1);
    let (adopt_carol, _p2) = w.adopt("carol", "bob", 1);
    let (adopt_c1, _p3) = w.adopt("c1", "carol", 1);
    let t = table_with(kh("alice"), &w, &[&adopt_bob, &adopt_carol, &adopt_c1], &[]);
    let mut n = view("alice", t, "alice", &[]);

    let carol = id("carol");
    let carol_ek = rhtn_crypto::encryption_key::own(&carol);
    let own = Profile::build(&carol, &SUBNET, KIND_OWN, "Carol", None, 1_800_000_010);
    let ek_obj = Profile::build_encryption_key(&carol, &SUBNET, 1_800_000_010, &carol_ek);
    assert_eq!(
        publish(&mut n, "carol", own.clone(), 20),
        SUBMISSION_ACCEPTED
    );
    assert_eq!(
        publish(&mut n, "carol", ek_obj.clone(), 21),
        SUBMISSION_ACCEPTED
    );

    let req_own = ProfileRequest {
        subject: kh("carol"),
        subnet: SUBNET,
        kind: KIND_OWN,
        nonce: [21; 16],
    }
    .encode();
    let req_ek = ProfileRequest {
        subject: kh("carol"),
        subnet: SUBNET,
        kind: KIND_ENCRYPTION_KEY,
        nonce: [22; 16],
    }
    .encode();

    // Public display profile (KIND_OWN) is served to everyone, including
    // unconnected contact w1 (`light-client-requirements.md` §4.3).
    for who in ["carol", "alice", "c1", "w1"] {
        let r = ProfileReply::decode(&n.answer_profile(&kh(who), &req_own).unwrap()).unwrap();
        assert_eq!(
            r.profile.as_deref(),
            Some(own.as_slice()),
            "{who} must receive public KIND_OWN alias/avatar"
        );
    }

    // Subject itself, grandpatron (distance 2), and subordinate (distance 1)
    // receive KIND_ENCRYPTION_KEY.
    for who in ["carol", "alice", "c1"] {
        let r = ProfileReply::decode(&n.answer_profile(&kh(who), &req_ek).unwrap()).unwrap();
        assert_eq!(
            r.profile.as_deref(),
            Some(ek_obj.as_slice()),
            "{who} within 2 hops must receive KIND_ENCRYPTION_KEY"
        );
    }

    // w1 (unconnected stranger) is refused KIND_ENCRYPTION_KEY with FAIL_UNKNOWN.
    let stranger_reply =
        ProfileReply::decode(&n.answer_profile(&kh("w1"), &req_ek).unwrap()).unwrap();
    assert_eq!(
        (stranger_reply.profile, stranger_reply.code),
        (None, Some(FAIL_UNKNOWN)),
        "stranger must not receive KIND_ENCRYPTION_KEY"
    );

    // A 3-hop party (alice -> bob -> carol -> c1: distance 3) CAN fetch c1's
    // public alias (KIND_OWN) and CANNOT fetch c1's KIND_ENCRYPTION_KEY.
    let c1 = id("c1");
    let c1_ek = rhtn_crypto::encryption_key::own(&c1);
    let c1_own = Profile::build(&c1, &SUBNET, KIND_OWN, "C1", None, 1_800_000_011);
    let c1_ek_obj = Profile::build_encryption_key(&c1, &SUBNET, 1_800_000_011, &c1_ek);
    assert_eq!(
        publish(&mut n, "c1", c1_own.clone(), 23),
        SUBMISSION_ACCEPTED
    );
    assert_eq!(publish(&mut n, "c1", c1_ek_obj, 24), SUBMISSION_ACCEPTED);

    let ask_c1_own = ProfileRequest {
        subject: kh("c1"),
        subnet: SUBNET,
        kind: KIND_OWN,
        nonce: [25; 16],
    }
    .encode();
    let three_hop_own =
        ProfileReply::decode(&n.answer_profile(&kh("alice"), &ask_c1_own).unwrap()).unwrap();
    assert_eq!(
        three_hop_own.profile.as_deref(),
        Some(c1_own.as_slice()),
        "a 3-hop contact still receives public KIND_OWN alias/avatar"
    );

    let ask_c1_ek = ProfileRequest {
        subject: kh("c1"),
        subnet: SUBNET,
        kind: KIND_ENCRYPTION_KEY,
        nonce: [26; 16],
    }
    .encode();
    let three_hop_ek =
        ProfileReply::decode(&n.answer_profile(&kh("alice"), &ask_c1_ek).unwrap()).unwrap();
    assert_eq!(
        (three_hop_ek.profile, three_hop_ek.code),
        (None, Some(FAIL_UNKNOWN)),
        "a 3-hop party is outside the subject's horizon and must not receive KIND_ENCRYPTION_KEY"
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

#[test]
fn cache_own_profile_validates_kind_subject_signature_and_freshness() {
    use rhtn_archive::profile::KIND_SUBNET;
    use rhtn_node::profiles::ProfileStore;

    let mut store = ProfileStore::default();
    let known = ids();
    let carol = id("carol");
    let bob = id("bob");

    let carol_own = Profile::build(&carol, &SUBNET, KIND_OWN, "Carol", None, 1_800_000_010);
    let bob_own = Profile::build(&bob, &SUBNET, KIND_OWN, "Bob", None, 1_800_000_010);
    let carol_subnet = Profile::build(&carol, &SUBNET, KIND_SUBNET, "Sub", None, 1_800_000_010);
    let carol_ek = Profile::build_encryption_key(
        &carol,
        &SUBNET,
        1_800_000_010,
        &rhtn_crypto::encryption_key::own(&carol),
    );

    // Wrong subject is rejected.
    assert!(
        store
            .cache_own_profile(&known, &kh("carol"), &bob_own)
            .is_err()
    );
    // Non-KIND_OWN kinds are rejected.
    assert!(
        store
            .cache_own_profile(&known, &kh("carol"), &carol_subnet)
            .is_err()
    );
    assert!(
        store
            .cache_own_profile(&known, &kh("carol"), &carol_ek)
            .is_err()
    );
    // Tampered signature is rejected.
    let mut bad = carol_own.clone();
    let last = bad.len() - 1;
    bad[last] ^= 0xff;
    assert!(store.cache_own_profile(&known, &kh("carol"), &bad).is_err());

    // Valid KIND_OWN for expected subject is stored.
    store
        .cache_own_profile(&known, &kh("carol"), &carol_own)
        .expect("valid KIND_OWN cached");
    assert_eq!(
        store.alias_for(&kh("carol"), Some(&SUBNET)).as_deref(),
        Some("Carol")
    );

    // Same or older timestamp is refused.
    assert!(
        store
            .cache_own_profile(&known, &kh("carol"), &carol_own)
            .is_err()
    );

    // Strictly newer timestamp replaces the cached alias.
    let newer = Profile::build(&carol, &SUBNET, KIND_OWN, "Carol New", None, 1_800_000_020);
    store
        .cache_own_profile(&known, &kh("carol"), &newer)
        .expect("newer KIND_OWN replaces older");
    assert_eq!(
        store.alias_for(&kh("carol"), Some(&SUBNET)).as_deref(),
        Some("Carol New")
    );
}

#[tokio::test]
async fn populate_member_profiles_fetches_missing_and_updated_aliases_over_quic() {
    use rhtn_node::resolution::{AnchorTable, Ingestion, NetworkPoint};
    use rhtn_node::resources::{Binding, Manifest, Row};
    use rhtn_node::runtime::LiveNode;
    use rhtn_transport::session::NodeConfig;
    use rhtn_transport::tls::Pins;
    use std::sync::Arc;

    let mut w = World::new();
    let (adopt_bob, _p1) = w.adopt("bob", "alice", 1);
    let (adopt_carol, _p2) = w.adopt("carol", "bob", 1);
    let subnet = adopt_carol
        .locator()
        .and_then(|l| l.subnet)
        .unwrap_or(adopt_bob.txid);

    let pins = Pins::new();
    for ident in ids() {
        pins.pin_identity(&ident);
    }

    // Node A (`bob`): serves `carol` and holds `carol`'s signed KIND_OWN profile.
    let carol = id("carol");
    let carol_own = Profile::build(&carol, &subnet, KIND_OWN, "Carol", None, 1_800_000_010);
    let t_bob = table_with(kh("bob"), &w, &[&adopt_bob, &adopt_carol], &[]);
    let mut v_bob = view("bob", t_bob, "alice", &[0]);
    v_bob
        .profiles
        .publish(&ids(), &carol_own)
        .expect("carol published KIND_OWN to bob");
    let cfg_bob = NodeConfig::defaults(Arc::new(id("bob")), pins.clone(), 30);
    let node_bob = LiveNode::start(
        cfg_bob,
        v_bob,
        ids(),
        AnchorTable::new(0, Ingestion::UnverifiedGossip),
    );

    // Node B (`alice`): hosts a resource importing `rhtn/1:members`, grants
    // `connect` to `carol`, knows `alice -> bob -> carol` and `bob`'s endpoint
    // record, but starts with NO profile cached for `carol`.
    let t_alice = table_with(kh("alice"), &w, &[&adopt_bob, &adopt_carol], &[]);
    let mut v_alice = view("alice", t_alice, "alice", &[]);
    v_alice
        .store
        .keep_own(adopt_bob.txid, adopt_bob.bytes.clone());
    struct All;
    impl rhtn_node::store::Horizon for All {
        fn within(&self, _: &rhtn_archive::Keyhash, _: usize) -> bool {
            true
        }
    }
    v_alice.store.accept(
        rhtn_node::store::KIND_TRANSACTION,
        &adopt_carol.bytes,
        &kh("bob"),
        &ids(),
        &All,
    );
    v_alice
        .store
        .keep_in_force(&kh("carol"), &kh("bob"), &[adopt_carol.txid]);

    // Publish bob's real loopback endpoint record into alice's store.
    let bob_ep = {
        let mut tmp = view(
            "bob",
            table_with(kh("bob"), &w, &[&adopt_bob], &[]),
            "alice",
            &[0],
        );
        let pt = NetworkPoint::from_socket(node_bob.addr).expect("loopback point");
        tmp.publish_own_endpoints(&kh("alice"), &[pt])
            .expect("bob endpoint record")
    };
    v_alice.store.accept(
        rhtn_node::store::KIND_ENDPOINT_RECORD,
        &bob_ep,
        &kh("bob"),
        &ids(),
        &All,
    );
    v_alice.table.mark_infra(kh("bob"));

    // Bind a `rhtn/1:members` resource on alice and grant `carol` connect.
    let resource = [0x55u8; 32];
    v_alice.resources.bind(
        resource,
        Binding {
            owner: kh("alice"),
            authority: "commons.internal".into(),
            name: Some("Commons".into()),
            backend: None,
            declared: Manifest {
                roles: std::collections::BTreeSet::from(["member".into()]),
                imports: vec!["rhtn/1:members".into()],
                ..Default::default()
            },
        },
    );
    v_alice
        .resources
        .set_row(
            resource,
            kh("carol"),
            Row {
                connect: true,
                roles: std::collections::BTreeSet::from(["member".into()]),
            },
        )
        .expect("grant carol");

    let cfg_alice = NodeConfig::defaults(Arc::new(id("alice")), pins, 30);
    let node_alice = LiveNode::start(
        cfg_alice,
        v_alice,
        ids(),
        AnchorTable::new(0, Ingestion::UnverifiedGossip),
    );

    // Before sync: `granted_members` has `carol` with no alias.
    {
        let v = node_alice.view.lock().unwrap();
        let pref = v.primary_subnet();
        assert_eq!(pref, Some(subnet));
        let members = v
            .resources
            .granted_members(&resource, |m| v.profiles.alias_for(m, pref.as_ref()))
            .unwrap();
        assert_eq!(members.len(), 1);
        assert_eq!(members[0].alias, None);
    }

    // Missing-only pass fetches `carol`'s KIND_OWN profile from `bob` over QUIC.
    let fetched = node_alice.populate_member_profiles(true).await;
    assert_eq!(fetched, 1, "must fetch carol's missing KIND_OWN profile");
    {
        let v = node_alice.view.lock().unwrap();
        let pref = v.primary_subnet();
        let members = v
            .resources
            .granted_members(&resource, |m| v.profiles.alias_for(m, pref.as_ref()))
            .unwrap();
        assert_eq!(members[0].alias.as_deref(), Some("Carol"));
    }

    // Second missing-only pass skips already-held aliases.
    assert_eq!(node_alice.populate_member_profiles(true).await, 0);

    // Carol updates her alias on her serving node (`bob`).
    let carol_updated = Profile::build(
        &carol,
        &subnet,
        KIND_OWN,
        "Carol Updated",
        None,
        1_800_000_050,
    );
    node_bob
        .view
        .lock()
        .unwrap()
        .profiles
        .publish(&ids(), &carol_updated)
        .expect("updated KIND_OWN published to bob");

    // Full refresh pass (`only_missing = false`) fetches the newer alias.
    let refreshed = node_alice.populate_member_profiles(false).await;
    assert_eq!(
        refreshed, 1,
        "refresh pass must pull updated KIND_OWN alias"
    );
    {
        let v = node_alice.view.lock().unwrap();
        let pref = v.primary_subnet();
        let members = v
            .resources
            .granted_members(&resource, |m| v.profiles.alias_for(m, pref.as_ref()))
            .unwrap();
        assert_eq!(members[0].alias.as_deref(), Some("Carol Updated"));
    }
}
