//! The sealed capture store: a capture opens under its key and under no
//! other, and anything short of an authenticated, whole capture is a
//! decryption failure, never a likeness and never evidence.

mod common;

use rhtn_client::keys::capture_key;
use rhtn_client::store::{
    Capture, ClientStore, Frame, NONCE_LEN, OpenFailure, SLOT_VERSION, SealParams, open, seal,
    slot_label,
};

fn capture(p: &SealParams) -> Capture {
    Capture {
        modality: 0,
        template_version: 1,
        template: vec![7u8; p.template_len],
        frames: vec![
            Frame {
                at_ms: 1000,
                bytes: b"frame one".to_vec(),
            },
            Frame {
                at_ms: 6000,
                bytes: b"frame two, longer".to_vec(),
            },
            Frame {
                at_ms: 12_000,
                bytes: vec![],
            },
        ],
    }
}

// acceptance: CER-64
#[test]
fn a_capture_opens_under_its_key_alone() {
    let p = SealParams::default();
    let c = capture(&p);
    let key = [1u8; 32];
    let sealed = seal(&p, &key, [3; 32], [4; 32], [5; 32], &c);
    assert_eq!(open(&p, &key, &sealed), Ok(c.clone()));
    assert_eq!(
        open(&p, &[9u8; 32], &sealed),
        Err(OpenFailure::Unauthenticated),
        "another key"
    );
    // **one slot per piece** (design §7.5.2.6): the template, then one per
    // frame, each framed as a version byte, its 24-byte nonce and its
    // ciphertext, and no nonce repeated
    assert_eq!(sealed.slots.len(), 1 + c.frames.len());
    assert!(sealed.slots.iter().all(|s| s[0] == SLOT_VERSION));
    let nonces: std::collections::BTreeSet<&[u8]> =
        sealed.slots.iter().map(|s| &s[1..1 + NONCE_LEN]).collect();
    assert_eq!(nonces.len(), sealed.slots.len(), "a nonce per sealing");
    // no frame in the clear anywhere in it
    assert!(
        !sealed
            .slots
            .iter()
            .any(|s| s.windows(9).any(|w| w == b"frame one"))
    );
}

/// **The three ways a sealed slot refuses** (functional row CAP-015).
// acceptance: CER-65
#[test]
fn a_slot_from_elsewhere_and_a_slot_out_of_place_both_refuse() {
    let p = SealParams::default();
    let c = capture(&p);
    let key = [1u8; 32];
    let sealed = seal(&p, &key, [3; 32], [4; 32], [5; 32], &c);

    // 1. a slot sealed under another ceremony's pre-commitment: the
    //    pre-commitment is the associated data, so it does not open here
    let elsewhere = seal(&p, &key, [3; 32], [4; 32], [6; 32], &c);
    let mut lifted = sealed.clone();
    lifted.slots[1] = elsewhere.slots[1].clone();
    assert_eq!(
        open(&p, &key, &lifted),
        Err(OpenFailure::Unauthenticated),
        "a slot from another ceremony"
    );
    let mut relabelled = sealed.clone();
    relabelled.ceremony_id = [6; 32];
    assert_eq!(
        open(&p, &key, &relabelled),
        Err(OpenFailure::Unauthenticated),
        "the ceremony is the associated data"
    );

    // 2. the template's slot presented as an image's: the label is the
    //    position's, so neither opens where the other sat
    let mut swapped = sealed.clone();
    swapped.slots.swap(0, 1);
    assert_eq!(
        open(&p, &key, &swapped),
        Err(OpenFailure::Unauthenticated),
        "a template slot read as an image slot"
    );
    assert_ne!(slot_label(0), slot_label(1));

    // 3. truncated or tampered: a decryption failure and never a likeness
    let mut short = sealed.clone();
    let n = short.slots[1].len();
    short.slots[1].truncate(n - 1);
    assert_eq!(open(&p, &key, &short), Err(OpenFailure::Unauthenticated));
    short.slots[1].truncate(8);
    assert_eq!(open(&p, &key, &short), Err(OpenFailure::Truncated));
    let mut flipped = sealed.clone();
    flipped.slots[2][1 + NONCE_LEN] ^= 1;
    assert_eq!(open(&p, &key, &flipped), Err(OpenFailure::Unauthenticated));
    let mut unknown = sealed.clone();
    unknown.slots[0][0] = SLOT_VERSION + 1;
    assert_eq!(open(&p, &key, &unknown), Err(OpenFailure::Framing));
    // a template of the wrong length for its version is framing, not a
    // short template (design §7.5.2.7)
    let wider = SealParams { template_len: 64 };
    assert_eq!(open(&wider, &key, &sealed), Err(OpenFailure::Framing));
}

/// **Subject and holder are bound by the key, not by the associated data**
/// (design §7.5.2.6): editing the holder in one's own store changes
/// nothing, and a key derived for another holder opens nothing.  CER-04
/// claims the derivation itself; this is the consequence in the store.
#[test]
fn the_holder_is_bound_by_the_key_it_was_handed() {
    let p = SealParams::default();
    let c = capture(&p);
    let (subject, bob, carol, cid) = ([3u8; 32], [4u8; 32], [7u8; 32], [5u8; 32]);
    let root = [1u8; 32];
    let for_bob = capture_key(&root, &subject, &bob, &cid);
    let for_carol = capture_key(&root, &subject, &carol, &cid);
    assert_ne!(*for_bob, *for_carol);
    let sealed = seal(&p, &for_bob, subject, bob, cid, &c);
    assert_eq!(open(&p, &for_bob, &sealed), Ok(c.clone()));
    assert_eq!(
        open(&p, &for_carol, &sealed),
        Err(OpenFailure::Unauthenticated),
        "the key released to one holder opens nobody else's copy"
    );
    // the holder field is the store's own label and outside the seal
    let mut reholder = sealed.clone();
    reholder.holder = carol;
    assert_eq!(
        open(&p, &for_bob, &reholder),
        Ok(c),
        "a holder editing its own label still reads its own capture"
    );
}

// functional: CAP-006
#[test]
fn the_store_shows_what_it_holds_and_discards_beside_a_record() {
    let p = SealParams::default();
    let c = capture(&p);
    let key = [1u8; 32];
    let sealed = seal(&p, &key, [3; 32], [4; 32], [5; 32], &c);
    let mut st = ClientStore::default();
    st.sealed.insert([2; 32], sealed);
    st.records.insert([8; 32], b"record bytes".to_vec());
    st.late
        .entry([8; 32])
        .or_default()
        .push(b"late response".to_vec());
    assert!(!st.holds_bytes(b"frame one"), "no plaintext frame at rest");
    assert!(!st.holds_bytes(&key), "no key at rest");
    assert!(st.holds_bytes(b"late response"));
    st.discard_record(&[8; 32]);
    assert!(!st.holds_bytes(b"late response"), "gone with the record");
    assert!(st.records.is_empty());
}

/// **Operator instances and member invitations live in `ClientStore`,
/// round-trip through both CBOR and directory storage, and forget
/// atomically** [bench, 2026-11-30]: deleting a destroyed droplet clears
/// its row, its SSH host key, pending enrolment token, upkeep timestamp,
/// member invitation pointers to that host, and the client's serving-node
/// agreement to that host — leaving unrelated instances and invitations
/// untouched.
#[test]
fn operator_instances_and_invitations_round_trip_and_forget_atomically() {
    use common::harness::device;
    use common::{id, kh};
    use rhtn_client::ceremony::Client;
    use rhtn_model::OperatorInstance;
    use std::cell::Cell;
    use std::rc::Rc;

    let alice_kh = kh("alice");
    let bob = kh("bob");
    let carol = kh("carol");
    let subnet_a = "a".repeat(64);
    let subnet_b = "b".repeat(64);

    let inst_a = OperatorInstance {
        at: "142.93.196.236:7449".into(),
        subnet: Some(subnet_a.clone()),
        label: "Malkovich Reach".into(),
        provider: "digitalocean".into(),
        remote_id: "624800001".into(),
        runner: 3,
        unassigned: false,
        endpoint: "142.93.196.236:7431".into(),
        asn: Some(14061),
        zone: "nyc1".into(),
        host_key: Some("ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIoldkey".into()),
        token: Some("enrol-token-a".into()),
        visited_ms: 1_800_000_000_000,
    };
    let inst_b = OperatorInstance {
        at: "67.205.185.130:7449".into(),
        subnet: Some(subnet_b.clone()),
        label: "Second Reach".into(),
        provider: "hetzner".into(),
        remote_id: "99".into(),
        runner: 2,
        unassigned: true,
        endpoint: "67.205.185.130:7431".into(),
        asn: Some(24940),
        zone: "nbg1".into(),
        host_key: Some("ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIotherkey".into()),
        token: None,
        visited_ms: 1_800_000_100_000,
    };

    // 1. CBOR encode/decode and directory save/load round-trip all 13 fields + invited
    let mut st = ClientStore::default();
    st.operator_instances
        .insert(inst_a.at.clone(), inst_a.clone());
    st.operator_instances
        .insert(inst_b.at.clone(), inst_b.clone());
    st.invited.insert(bob, "142.93.196.236:7431".into());
    st.invited.insert(carol, "67.205.185.130:7431".into());

    let encoded = st.encode();
    let decoded = ClientStore::decode(&encoded).expect("v16 ClientStore decodes");
    assert_eq!(decoded.operator_instances, st.operator_instances);
    assert_eq!(decoded.invited, st.invited);

    let dir = std::env::temp_dir().join(format!("rhtn-client-store-op-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    st.save(&dir).expect("save");
    let loaded = ClientStore::load(&dir).expect("load");
    assert_eq!(loaded.operator_instances, st.operator_instances);
    assert_eq!(loaded.invited, st.invited);
    let _ = std::fs::remove_dir_all(&dir);

    // 2. Client::forget_operator_instance clears the instance, matching
    //    invitations, and serving-node agreement on that host atomically
    let (dev, _handles) = device(Rc::new(Cell::new(1_800_000_000_000)), 1, 0);
    let mut client = Client::new(id("alice"), vec![], Default::default(), dev);
    client.remember_operator_instance(inst_a.clone());
    client.remember_operator_instance(inst_b.clone());
    client.remember_invited(bob, "142.93.196.236:7431".into());
    client.remember_invited(carol, "67.205.185.130:7431".into());
    client.agree_to(alice_kh, vec!["142.93.196.236:7431".into()]);

    assert_eq!(
        client.operator_host_key("142.93.196.236:7449"),
        inst_a.host_key.as_deref()
    );
    assert_eq!(
        client.operator_host_key("142.93.196.236"),
        inst_a.host_key.as_deref(),
        "host-matched lookup finds the key whether or not a port is supplied"
    );

    // forgetting inst_a withdraws agreement (same host, different port :7449 vs :7431)
    assert!(
        client.forget_operator_instance("142.93.196.236:7449"),
        "agreement pointing at the forgotten host is withdrawn"
    );
    assert_eq!(client.operator_host_key("142.93.196.236:7449"), None);
    assert_eq!(client.operator_token("142.93.196.236:7449"), None);
    assert_eq!(client.operator_visited("142.93.196.236:7449"), 0);
    assert_eq!(
        client.invited_to(&bob),
        None,
        "invitation to destroyed host cleared"
    );
    assert!(
        client.agreed().is_empty(),
        "serving-node agreement to destroyed host withdrawn"
    );

    // inst_b and carol's invitation remain intact
    assert_eq!(client.operator_instances(), vec![inst_b.clone()]);
    assert_eq!(client.invited_to(&carol), Some("67.205.185.130:7431"));

    // forgetting inst_b when no agreement points to it returns false
    assert!(!client.forget_operator_instance("67.205.185.130:7449"));
    assert!(client.operator_instances().is_empty());
    assert_eq!(client.invited_to(&carol), None);
}
