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
/// without meeting or scanning a card [author, 2026-11-30]. A mismatched
/// encryption key or one placed on `KIND_SUBNET` is refused.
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
    );
    let parsed = Profile::parse(&own).expect("profile with field 8 parses");
    assert_eq!(parsed.encryption_key.as_deref(), Some(carol_ek.as_slice()));
    assert_eq!(publish(&mut n, "carol", own, 11), SUBMISSION_ACCEPTED);

    // Reply round-trips field 8 intact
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
    );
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

    // build_with_encryption_key omits field 8 on KIND_SUBNET
    let subnet_prof = Profile::build_with_encryption_key(
        &carol,
        &SUBNET,
        KIND_SUBNET,
        "Malkovich Reach",
        None,
        1_800_000_003,
        Some(&carol_ek),
    );
    let sp = Profile::parse(&subnet_prof).expect("subnet profile omits field 8");
    assert!(sp.encryption_key.is_none());
}
