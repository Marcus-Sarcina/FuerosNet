//! Backup: envelope encryption over what a device loss takes away
//! (design §13.7.1), and what a restore refuses.

mod common;

use common::*;
use rhtn_archive::tx::{TYPE_PRESENCE, Witness};
use rhtn_client::backup::{self, Contents, Failure, Wrap};
use rhtn_client::record::*;
use rhtn_client::store::{Capture, ClientStore, Frame, OwnCapture, SealParams, seal};

/// The identity root a backup is keyed under (design §13.7.1 as restated
/// 2026-10-24): the one thing the blob must not contain.
fn root(name: &str) -> [u8; 32] {
    *id(name).identity_root()
}

fn full_set() -> DisclosureSet {
    let values = [
        capture_value(0, 4, 0, 2),
        empty_location_value(),
        integrity_value(false, 0),
        retention_value(2),
        integrity_value(false, 0),
        retention_value(2),
    ];
    disclosures(values, std::array::from_fn(|i| [i as u8 + 1; 16]))
}

/// Everything a device loss takes away: the archive and the store beside
/// it — never the identity, which is what opens the blob.
fn contents(w: &mut World) -> (Contents, [u8; 32]) {
    let set = full_set();
    let t = w.tick();
    let p = Proposal {
        formation: false,
        started_at: t,
        finalized_at: t + 600,
        participants: [kh("alice"), kh("bob")],
        witnesses: vec![Witness {
            keyhash: kh("w1"),
            nominated_by: kh("alice"),
            flags: 7,
        }],
        responses: vec![],
        root: disclosure_root(&set),
    };
    let back = vec![w.back("alice"), w.back("bob"), w.back("w1")];
    let rec = w.commit(TYPE_PRESENCE, &p.body(&back), &["alice", "bob", "w1"]);

    let mut store = ClientStore::default();
    store.records.insert(rec.txid, rec.bytes.clone());
    store.disclosures.insert(rec.txid, set);
    store.own.insert(
        rec.txid,
        OwnCapture {
            counterparty: kh("bob"),
            ceremony_id: [4; 32],
            finalized_at: t + 600,
        },
    );
    let capture = Capture {
        template: vec![3; 32],
        frames: vec![Frame {
            at_ms: 7,
            bytes: b"a frame".to_vec(),
        }],
        modality: 0,
        template_version: 1,
    };
    store.sealed.insert(
        rec.txid,
        seal(
            &SealParams::default(),
            &[1; 32],
            kh("bob"),
            kh("alice"),
            [4; 32],
            &capture,
        ),
    );
    (
        Contents {
            owner: Some(kh("alice")),
            records: vec![rec.bytes.clone()],
            store,
            provider: None,
            agreed: Vec::new(),
            threads: Vec::new(),
            extras: Default::default(),
        },
        rec.txid,
    )
}

// acceptance: ARC-23
#[test]
fn a_backup_is_enveloped_under_a_key_kept_apart_and_comes_back_whole() {
    let mut w = World::new();
    let (before, _) = contents(&mut w);
    let wrap = Wrap::identity();
    let blob = backup::export(&before, &wrap, &root("alice")).expect("exports");

    // **the KEK is never stored with the ciphertext** (design §13.7.1):
    // neither the identity root nor anything derived from it is in the
    // blob, and neither is the plaintext it protects
    assert!(
        !find(&blob, &root("alice")),
        "the identity root is not in the backup"
    );
    assert!(!find(&blob, b"a frame"), "nor a captured frame");

    let after = backup::import(&blob, &root("alice")).expect("imports");
    assert_eq!(
        after, before,
        "everything a device loss takes away comes back"
    );

    // the salt is fresh per backup, so two exports of the same contents
    // under the same identity are different bytes
    let again = backup::export(&before, &Wrap::identity(), &root("alice")).expect("exports");
    assert_ne!(again, blob, "a fresh salt and fresh nonces each time");
    assert_eq!(
        backup::import(&again, &root("alice")).expect("imports"),
        before
    );
}

// acceptance: ARC-24
#[test]
fn a_backup_refuses_a_wrong_secret_a_tampered_blob_and_a_truncated_one_by_name() {
    let mut w = World::new();
    let (before, _) = contents(&mut w);
    let blob = backup::export(&before, &Wrap::identity(), &root("alice")).expect("exports");

    // **another identity's key is the wrong key, which is a different
    // thing to tell a person than a tampered payload**, and both are
    // authentication failures
    assert_eq!(backup::import(&blob, &root("bob")), Err(Failure::Secret));
    assert_eq!(backup::import(&blob, b""), Err(Failure::Secret));

    // altering the header makes the data key refuse to unwrap: the header
    // is the wrap's aad, so a changed salt is not a different derivation
    // but a failure.  The salt's first byte sits at offset 7: the outer
    // array head, the header's two-byte bstr head, then the header's own
    // head, version, method and the salt's head
    let mut headered = blob.clone();
    headered[7] ^= 1;
    assert!(
        matches!(
            backup::import(&headered, &root("alice")),
            Err(Failure::Secret) | Err(Failure::Malformed(_))
        ),
        "an altered header does not open"
    );

    // altering the payload authenticates the key and fails the body: the
    // two steps are distinguishable, which is what lets a person be told
    // which one went wrong
    let mut tampered = blob.clone();
    let n = tampered.len();
    tampered[n - 20] ^= 1;
    assert_eq!(
        backup::import(&tampered, &root("alice")),
        Err(Failure::Payload)
    );

    // **nothing is returned from a backup that did not authenticate
    // whole**: a truncated blob is refused rather than half-imported
    for cut in [blob.len() - 1, blob.len() / 2, 8, 0] {
        let short = &blob[..cut];
        assert!(
            backup::import(short, &root("alice")).is_err(),
            "a backup cut at {cut} opens nothing"
        );
    }
}

// acceptance: ARC-25
#[test]
fn the_wrapping_is_replaceable_without_touching_what_it_wraps() {
    let mut w = World::new();
    let (before, _) = contents(&mut w);

    // **a wrap method this reader does not implement is named, not
    // guessed** (design §13.7.1: a hardware token later, split shares
    // later still — none of which changes the format)
    let blob = backup::export(&before, &Wrap::identity(), &root("alice")).expect("exports");
    let future = with_wrap_method(&blob, 7);
    assert_eq!(
        backup::import(&future, &root("alice")),
        Err(Failure::UnsupportedWrap(7))
    );
    // method 0 was a passphrase run through Argon2id, retired the day the
    // identity became the key (2026-10-24): the number is not reused, and
    // a reader meeting it says so
    let retired = with_wrap_method(&blob, 0);
    assert_eq!(
        backup::import(&retired, &root("alice")),
        Err(Failure::UnsupportedWrap(0))
    );

    // and a later format version likewise
    let later = with_version(&blob, 2);
    assert_eq!(
        backup::import(&later, &root("alice")),
        Err(Failure::Version(2))
    );
}

fn find(hay: &[u8], needle: &[u8]) -> bool {
    hay.windows(needle.len()).any(|w| w == needle)
}

/// Rewrite the header's wrap method, leaving everything else alone.
fn with_wrap_method(blob: &[u8], method: u64) -> Vec<u8> {
    rewrite_header_field(blob, 1, method)
}

fn with_version(blob: &[u8], version: u64) -> Vec<u8> {
    rewrite_header_field(blob, 0, version)
}

/// The header is `[version, method, salt, m, t, p, nonces]`; both fields
/// this rewrites are small uints, so the length does not move.
fn rewrite_header_field(blob: &[u8], index: usize, value: u64) -> Vec<u8> {
    use rhtn_codec::cbor::{Item, parse_all};
    let item = parse_all(blob).expect("a backup");
    let Item::Array(parts) = &item else {
        panic!("three fields")
    };
    let Item::Bytes(hr) = &parts[0] else {
        panic!("a header")
    };
    let header = &blob[hr.clone()];
    let hitem = parse_all(header).expect("a header");
    let Item::Array(f) = &hitem else {
        panic!("an array")
    };
    let Item::Uint(_) = &f[index] else {
        panic!("a uint")
    };
    let mut fresh = header.to_vec();
    // a uint under 24 is one byte at a known offset: the array head, then
    // one byte per preceding small uint
    let at = 1 + index;
    assert!(
        value < 24 && fresh[at] < 24,
        "only small values move no bytes"
    );
    fresh[at] = value as u8;
    let mut out = Vec::new();
    rhtn_codec::encode::emit_array_head(&mut out, 3);
    rhtn_codec::encode::emit_bstr(&mut out, &fresh);
    for p in &parts[1..] {
        let Item::Bytes(r) = p else { panic!("bytes") };
        rhtn_codec::encode::emit_bstr(&mut out, &blob[r.clone()]);
    }
    out
}

/// **Import is where the leak occurs** (design §13.7.1): age-based
/// flushing acts on live data, and a restored backup reintroduces files
/// that aged while offline.  So the scan runs on the way in, and it covers
/// device migration and manual copies as well as restore.
// acceptance: ARC-26
#[test]
fn a_scan_on_import_discards_what_is_past_its_window_and_keeps_the_history() {
    let mut w = World::new();
    let (before, txid) = contents(&mut w);
    let finalized = before.store.own[&txid].finalized_at;
    let two_years = 2 * 365 * 86_400;

    // inside the window, everything lands
    let mut fresh = before.clone();
    assert_eq!(
        fresh.scan(finalized + 60, two_years),
        backup::Discarded::default(),
        "nothing is past anything yet"
    );
    assert_eq!(fresh, before);

    // a day past it, the likeness goes and the history stays
    let mut aged = before.clone();
    let out = aged.scan(finalized + two_years + 86_400, two_years);
    assert_eq!(
        out,
        backup::Discarded {
            captures: 1,
            own: 1
        },
        "the capture and the seed"
    );
    assert!(
        aged.store.sealed.is_empty(),
        "no likeness past the window it was committed under"
    );
    assert!(
        aged.store.own.is_empty(),
        "nor the seed that would release one"
    );

    // **history is not likeness and is not touched** — §13.7.1's concern
    // is photographs outliving the commitment made about them, and L §2
    // separately forbids deleting presence records with a chain prune
    assert_eq!(aged.store.records, before.store.records, "the records stay");
    assert_eq!(
        aged.store.disclosures, before.store.disclosures,
        "and what they committed to"
    );
    assert_eq!(aged.records, before.records, "and the archive");
}

/// The scan runs through the client, on its own clock and its own window,
/// and says what it threw away rather than swallowing it.
// acceptance: ARC-27
#[test]
fn a_client_scans_what_it_imports_and_reports_what_it_dropped() {
    let mut w = World::new();
    let (before, txid) = contents(&mut w);
    let finalized = before.store.own[&txid].finalized_at;
    let blob = backup::export(&before, &Wrap::identity(), &root("alice")).expect("exports");

    // a client whose clock is inside the window imports the lot
    let mut c = fresh("alice", (finalized + 60) * 1000);
    let (kept, dropped) = c.import(&blob).expect("imports");
    assert_eq!(dropped, backup::Discarded::default());
    assert_eq!(kept.store.sealed.len(), 1);

    // one whose clock is past it gets the history and not the likeness,
    // and is told so
    c = fresh("alice", (finalized + 2 * 365 * 86_400 + 1) * 1000);
    let (kept, dropped) = c.import(&blob).expect("imports");
    assert_eq!(
        dropped,
        backup::Discarded {
            captures: 1,
            own: 1
        },
        "reported, not swallowed"
    );
    assert!(kept.store.sealed.is_empty());
    assert_eq!(kept.store.records, before.store.records);

    // and a backup that does not open discards nothing, because nothing
    // was opened: another identity's client holds another key
    assert!(fresh("bob", (finalized + 60) * 1000).import(&blob).is_err());

    // the round trip through the client's own export
    let mut source = fresh("alice", (finalized + 60) * 1000);
    source.store = before.store.clone();
    let own = source.export().expect("exports");
    let (back, _) = source.import(&own).expect("imports");
    assert_eq!(
        back.store, before.store,
        "what this client wrote, this client reads"
    );
}

/// A client at a stated instant, for the scan's clock.
fn fresh(name: &str, at_ms: u64) -> rhtn_client::ceremony::Client {
    let clock = std::rc::Rc::new(std::cell::Cell::new(at_ms));
    let (device, _) = common::harness::device(clock, 7, 0);
    rhtn_client::ceremony::Client::new(id(name), ids(), Default::default(), device)
}

// acceptance: ARC-28
#[test]
fn an_operators_provider_credential_rides_in_the_envelope_and_never_in_the_archive() {
    let mut w = World::new();
    let (mut c, _t) = contents(&mut w);
    let credential = b"provider-account:token-7f3a9c:region-eu".to_vec();
    c.provider = Some(credential.clone());
    let wrap = Wrap::identity();
    let blob = rhtn_client::backup::export(&c, &wrap, &root("alice")).unwrap();

    // under the identity it comes back whole; under another it does not
    // come back at all
    let back = rhtn_client::backup::import(&blob, &root("alice")).unwrap();
    assert_eq!(back.provider.as_deref(), Some(credential.as_slice()));
    assert_eq!(back, c);
    assert_eq!(
        rhtn_client::backup::import(&blob, &root("bob")).unwrap_err(),
        Failure::Secret,
        "the credential opens only under the identity"
    );
    assert!(
        !find(&blob, &credential),
        "no byte of it is in the clear in the envelope"
    );

    // the archive a sibling replicates is the records, and they hold no
    // byte of it: the credential is the operator's business, not the
    // network's
    for r in &c.records {
        assert!(!find(r, &credential), "a record carries none of it");
    }
    let store = c.store.encode();
    assert!(
        !find(&store, &credential),
        "nor does the store the client writes"
    );

    // a client holding one exports it, and one holding none exports the
    // slot empty rather than absent
    let mut client = fresh("alice", 1_790_000_000_000);
    client.provider_credential = Some(credential.clone());
    let blob = client.export().unwrap();
    let (got, _) = client.import(&blob).unwrap();
    assert_eq!(got.provider, Some(credential));
    client.provider_credential = None;
    let blob = client.export().unwrap();
    assert_eq!(client.import(&blob).unwrap().0.provider, None);
}

/// A backup is installed into a client that holds nothing: the records
/// appended in order, the store and the credential taken, the positions
/// derived; and refused into one that already has an archive.
#[test]
fn a_backup_installs_into_an_empty_client_and_is_refused_into_one_with_an_archive() {
    let mut w = World::new();
    let (mut c, t) = contents(&mut w);
    c.provider = Some(b"provider".to_vec());
    // the owner is named in its own right: opening the blob says which key
    // the reader holds, not which identity wrote it
    c.owner = Some(kh("alice"));
    let blob = rhtn_client::backup::export(&c, &Wrap::identity(), &root("alice")).unwrap();

    let mut fresh_alice = fresh("alice", 1_790_000_000_000);
    let (got, discarded) = fresh_alice.import(&blob).unwrap();
    assert_eq!(discarded, backup::Discarded::default());
    assert_eq!(fresh_alice.install(got).unwrap(), 1);
    assert!(fresh_alice.archive.records().any(|r| r.txid == t));
    assert_eq!(fresh_alice.store.records.len(), 1);
    assert_eq!(
        fresh_alice.provider_credential.as_deref(),
        Some(&b"provider"[..])
    );

    // a second install would replace an intact identity: refused
    let (got, _) = fresh_alice.import(&blob).unwrap();
    assert!(fresh_alice.install(got).is_err());
    assert_eq!(fresh_alice.archive.len(), 1, "and nothing changed");
}

/// **A store written before locators were kept still opens.** The first
/// install of the locator bundle refused every phone's stored state —
/// six collections where the decoder demanded seven — and no kernel
/// started. The load path's posture is that what no longer parses is
/// skipped, never the whole store refused: a six-shape document opens
/// holding no locators, which is what that client had; a seven-shape one
/// round-trips with them.
#[test]
fn a_store_written_before_locators_were_kept_still_opens() {
    let mut st = ClientStore::default();
    st.records.insert([1u8; 32], vec![0xa0]);
    st.contacts.insert(
        [2u8; 32],
        rhtn_client::contacts::Contact::new(
            vec![0x82, 0xa0, 0xa0],
            rhtn_client::contacts::How::Introduced,
            7,
        ),
    );
    st.direct_hints.insert(
        [3u8; 32],
        vec![0x81, 0x83, 0x00, 0x44, 10, 0, 0, 7, 0x19, 0x1d, 0x08],
    );
    st.held_for.insert([4u8; 32], vec![0x83, 0x40, 0x40, 0x40]);
    st.default_alias = Some("Dana".into());
    st.placements.insert([5u8; 32], vec![0xa0]);
    let t = rhtn_client::store::Transfer {
        node: [6u8; 32],
        former: [7u8; 32],
        new_patron: [8u8; 32],
        block: Some(vec![0x80]),
        stage: rhtn_client::store::Stage::MoveOffered,
    };
    st.transfers.insert(t.id(), t);
    st.operator_instances.insert(
        "67.205.185.130:7449".into(),
        rhtn_model::OperatorInstance {
            at: "67.205.185.130:7449".into(),
            subnet: Some("a".repeat(64)),
            label: "Malkovich Reach".into(),
            provider: "digitalocean".into(),
            remote_id: "624811523".into(),
            runner: 3,
            unassigned: false,
            endpoint: "67.205.185.130:7431".into(),
            asn: Some(14061),
            zone: "nyc1".into(),
            host_key: Some("ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAItest".into()),
            token: Some("tok".into()),
            visited_ms: 1_800_000_000_000,
        },
    );
    st.invited.insert([9u8; 32], "67.205.185.130:7431".into());
    let seven = st.encode();
    let back = ClientStore::decode(&seven).expect("the current shape opens");
    assert_eq!(
        back, st,
        "and round-trips, contacts, direct hints, held blobs, the default alias, the placements, the transfers, the operator instances and the invitations included"
    );

    // the same store as the earlier shapes wrote it: the first six
    // collections, no seventh; the first seven, before profiles were
    // kept (2026-10-15); the first nine, before the direct hints and the
    // blobs held for peers (2026-10-24)
    let items = rhtn_codec::cbor::array_item_ranges(&seven, 0).unwrap();
    assert_eq!(items.len(), 16);
    // the fourteen-shape, before operator instances and invitations
    // (2026-11-30): opens with none, its transfers kept
    let mut fourteen_shape = Vec::new();
    rhtn_codec::encode::emit_array_head(&mut fourteen_shape, 14);
    for r in &items[..14] {
        fourteen_shape.extend_from_slice(&seven[r.clone()]);
    }
    let opened = ClientStore::decode(&fourteen_shape).expect("the fourteen-shape opens");
    assert_eq!(opened.transfers, st.transfers, "with its transfers");
    assert!(
        opened.operator_instances.is_empty(),
        "and no operator instances"
    );
    assert!(opened.invited.is_empty(), "and no invitations");
    // the thirteen-shape, before the transfers (2026-11-28): opens with
    // none, its placements kept
    let mut thirteen_shape = Vec::new();
    rhtn_codec::encode::emit_array_head(&mut thirteen_shape, 13);
    for r in &items[..13] {
        thirteen_shape.extend_from_slice(&seven[r.clone()]);
    }
    let opened = ClientStore::decode(&thirteen_shape).expect("the thirteen-shape opens");
    assert_eq!(opened.placements, st.placements, "with its placements");
    assert!(opened.transfers.is_empty(), "and no transfers");
    // the twelve-shape, before the placements (2026-11-20): opens with
    // none, its name kept
    let mut twelve_shape = Vec::new();
    rhtn_codec::encode::emit_array_head(&mut twelve_shape, 12);
    for r in &items[..12] {
        twelve_shape.extend_from_slice(&seven[r.clone()]);
    }
    let opened = ClientStore::decode(&twelve_shape).expect("the twelve-shape opens");
    assert_eq!(opened.default_alias, st.default_alias, "with its name");
    assert!(opened.placements.is_empty(), "and no placements");
    // the eleven-shape, before the default alias (2026-10-29): opens with
    // no name
    let mut eleven_shape = Vec::new();
    rhtn_codec::encode::emit_array_head(&mut eleven_shape, 11);
    for r in &items[..11] {
        eleven_shape.extend_from_slice(&seven[r.clone()]);
    }
    let opened = ClientStore::decode(&eleven_shape).expect("the eleven-shape opens");
    assert_eq!(opened.held_for, st.held_for, "with its held blobs");
    assert!(
        opened.default_alias.is_none(),
        "and no name, as that client kept none"
    );
    // and a store with no name encodes null there and round-trips
    let mut unnamed = st.clone();
    unnamed.default_alias = None;
    assert_eq!(ClientStore::decode(&unnamed.encode()), Some(unnamed));
    let mut nine_shape = Vec::new();
    rhtn_codec::encode::emit_array_head(&mut nine_shape, 9);
    for r in &items[..9] {
        nine_shape.extend_from_slice(&seven[r.clone()]);
    }
    let opened = ClientStore::decode(&nine_shape).expect("the nine-shape opens");
    assert_eq!(opened.contacts, st.contacts, "with its contacts");
    assert!(
        opened.direct_hints.is_empty(),
        "and no hints, as that client kept none"
    );
    assert!(opened.held_for.is_empty());
    // and the ten-shape, which ran on the bench for an afternoon: the hints
    // and no held blobs
    let mut ten_shape = Vec::new();
    rhtn_codec::encode::emit_array_head(&mut ten_shape, 10);
    for r in &items[..10] {
        ten_shape.extend_from_slice(&seven[r.clone()]);
    }
    let opened = ClientStore::decode(&ten_shape).expect("the ten-shape opens");
    assert_eq!(opened.direct_hints, st.direct_hints, "with its hints");
    assert!(opened.held_for.is_empty());
    let mut seven_shape = Vec::new();
    rhtn_codec::encode::emit_array_head(&mut seven_shape, 7);
    for r in &items[..7] {
        seven_shape.extend_from_slice(&seven[r.clone()]);
    }
    let opened = ClientStore::decode(&seven_shape).expect("the seven-shape opens");
    assert_eq!(opened.contacts, st.contacts, "with its contacts");
    assert!(opened.profiles.is_empty());
    let mut six = Vec::new();
    rhtn_codec::encode::emit_array_head(&mut six, 6);
    for r in &items[..6] {
        six.extend_from_slice(&seven[r.clone()]);
    }
    let opened = ClientStore::decode(&six).expect("the earlier shape opens");
    assert_eq!(opened.records, st.records);
    assert!(
        opened.contacts.is_empty(),
        "nothing held, as that client held nothing"
    );
    // and a shape that is neither is not a store
    let mut five = Vec::new();
    rhtn_codec::encode::emit_array_head(&mut five, 5);
    for r in &items[..5] {
        five.extend_from_slice(&seven[r.clone()]);
    }
    assert!(ClientStore::decode(&five).is_none());
}

/// **Backup restore brings back serving-node agreements, in-memory `known`
/// contacts, and DM-thread snapshots** [bench, 2026-11-30]: a restored client
/// immediately knows where to attach, verifies contacts' profiles without a
/// restart, and recovers every thread file.
#[test]
fn backup_restore_recovers_agreed_nodes_known_contacts_and_dm_threads() {
    let alice = id("alice");
    let bob = id("bob");
    let mut c = fresh("alice", 1_790_000_000_000);
    c.store.contacts.insert(
        bob.public.keyhash,
        rhtn_client::contacts::Contact::new(
            bob.public.key_material(),
            rhtn_client::contacts::How::Counterparty,
            1_800_000_000,
        ),
    );
    let node_kh = alice.public.keyhash;
    c.agree_to(node_kh, vec!["137.184.194.43:7431".into()]);
    let dm_snap = vec![
        ("dm/index".to_string(), br#"[{"peer":"bob"}]"#.to_vec()),
        ("dm/bob".to_string(), b"0\t{\"mine\":true}\n".to_vec()),
    ];
    let blob = c
        .export_with_threads(dm_snap.clone())
        .expect("export with agreed + threads");

    // Restore onto a wiped device knowing nobody yet.
    let mut restored = fresh("alice", 1_790_000_000_000);
    assert!(restored.agreed().is_empty());
    let (contents, _discarded) = restored.import(&blob).expect("import");
    let (_records, restored_threads) = restored
        .install_returning_threads(contents)
        .expect("install");

    assert_eq!(restored_threads, dm_snap, "DM snapshot round-trips");
    assert_eq!(
        restored.agreed(),
        vec![(node_kh, vec!["137.184.194.43:7431".to_string()])],
        "agreed serving node restored automatically"
    );
    assert!(
        restored
            .known
            .iter()
            .any(|k| k.keyhash == bob.public.keyhash),
        "install re-derives `known` from restored contacts immediately"
    );

    // Pre-6-field operator backup fallback: empty `agreed` with an assigned
    // operator instance in `ClientStore` still recovers the operator's own
    // serving agreement.
    let mut legacy = fresh("alice", 1_790_000_000_000);
    let (mut old_contents, _) = legacy.import(&blob).expect("import");
    old_contents.agreed.clear();
    old_contents.store.operator_instances.insert(
        "137.184.194.43".into(),
        rhtn_model::OperatorInstance {
            at: "137.184.194.43".into(),
            label: "137.184.194.43".into(),
            endpoint: "137.184.194.43:7431".into(),
            provider: "digitalocean".into(),
            remote_id: "12345".into(),
            unassigned: false,
            ..Default::default()
        },
    );
    legacy.install(old_contents).expect("legacy install");
    assert_eq!(
        legacy.agreed(),
        vec![(node_kh, vec!["137.184.194.43:7431".to_string()])],
        "legacy 5-field operator backup falls back to operator_instances"
    );
}

/// **Multi-subnet, non-operator, and all-contact-classes backup restore**
/// [bench, 2026-11-30]: proves restoration treats neither subnets nor serving
/// nodes as singletons — restoring multiple active subnets (operator, patron-
/// served non-operator, and unmet-grandpatron-served non-operator via
/// `payload.carried`), pending relocations, per-subnet Boards (including a
/// past subnet's), horizon state, and every contact category (multi-horizon,
/// past-subnet, met-without-subnet, and introduced-without-subnet).
#[test]
fn backup_restore_handles_multiple_subnets_non_operator_nodes_and_all_contact_classes() {
    let alice = id("alice");
    let patron_b = id("patron_b");
    let grandpatron_c = id("grandpatron_c");
    let horizon_b = id("horizon_b");
    let horizon_c = id("horizon_c");
    let past_peer = id("past_peer");
    let met_no_subnet = id("met_no_subnet");
    let introduced_no_subnet = id("introduced_no_subnet");

    let mut c = fresh("alice", 1_790_000_000_000);

    // 1. Multiple serving-node agreements: own operator node, patron's node,
    //    and an unmet grandpatron's node whose key lives ONLY in `payload.carried`.
    c.agree_to(alice.public.keyhash, vec!["10.0.0.1:7431".into()]);
    c.agree_to(patron_b.public.keyhash, vec!["10.0.0.2:7431".into()]);
    c.agree_to(grandpatron_c.public.keyhash, vec!["10.0.0.3:7431".into()]);
    c.payload.carried.insert(
        grandpatron_c.public.keyhash,
        grandpatron_c.public.key_material(),
    );

    // 2. Per-subnet anchor -> serving node mappings and per-peer last_from routing.
    let anchor_a = alice.public.keyhash;
    let anchor_b = patron_b.public.keyhash;
    let anchor_c = grandpatron_c.public.keyhash;
    c.serve_at(anchor_a, alice.public.keyhash);
    c.serve_at(anchor_b, patron_b.public.keyhash);
    c.serve_at(anchor_c, grandpatron_c.public.keyhash);
    c.payload
        .last_from
        .insert(horizon_b.public.keyhash, anchor_b);
    c.payload
        .last_from
        .insert(horizon_c.public.keyhash, anchor_c);

    // 3. Pending relocation on one subnet node.
    let subnet_b_id = [0xbb; 32];
    c.offer_relocation(
        patron_b.public.keyhash,
        "10.0.0.22:7431".into(),
        Some(subnet_b_id),
        Some("Patron B".into()),
    );

    // 4. All contact classes (with verified EncryptionKeys so each is sealable):
    let add_contact = |store: &mut ClientStore,
                       who: &rhtn_crypto::SigningIdentity,
                       how: rhtn_client::contacts::How,
                       alias: &str,
                       at: u64| {
        let mut ct = rhtn_client::contacts::Contact::new(who.public.key_material(), how, at);
        ct.alias = Some(alias.into());
        ct.encryption_key = Some(rhtn_crypto::encryption_key::own(who));
        store.contacts.insert(who.public.keyhash, ct);
    };
    add_contact(
        &mut c.store,
        &patron_b,
        rhtn_client::contacts::How::Counterparty,
        "Patron B",
        100,
    );
    add_contact(
        &mut c.store,
        &horizon_b,
        rhtn_client::contacts::How::Horizon,
        "Horizon B",
        101,
    );
    add_contact(
        &mut c.store,
        &horizon_c,
        rhtn_client::contacts::How::Horizon,
        "Horizon C",
        102,
    );
    add_contact(
        &mut c.store,
        &past_peer,
        rhtn_client::contacts::How::Counterparty,
        "Past Subnet Peer",
        103,
    );
    add_contact(
        &mut c.store,
        &met_no_subnet,
        rhtn_client::contacts::How::Counterparty,
        "Met No Subnet",
        104,
    );
    add_contact(
        &mut c.store,
        &introduced_no_subnet,
        rhtn_client::contacts::How::Introduced,
        "Introduced No Subnet",
        105,
    );
    // Note: grandpatron_c is deliberately NOT in store.contacts!

    // 5. A past subnet's Board post preserved across restore.
    let past_subnet_id = [0x44; 32];
    let past_pos = rhtn_archive::tx::Locator::root_in(
        alice.public.keyhash,
        rhtn_archive::tx::Seqno {
            series: 1,
            counter: 0,
        },
        Some(past_subnet_id),
    );
    let post_bytes = rhtn_archive::board::Post::build(
        &rhtn_archive::board::Writer::own(&alice, &alice.public.key_material()),
        &rhtn_archive::board::Draft {
            position: &past_pos,
            up: 2,
            down: 2,
            written_at: 1_790_000_000,
            thread: None,
            title: Some("Past subnet note"),
            text: "Survives device loss",
            alias: Some("Alice"),
        },
    )
    .expect("build board post");
    let mut past_pool = rhtn_client::board::Pool::new(rhtn_client::board::POOL_BYTES);
    past_pool.take(
        &past_subnet_id,
        &alice.public.keyhash,
        &post_bytes,
        1_790_000_000,
        None,
    );
    past_pool.delivered(&alice.public.keyhash, 99);
    // Encode the single-pool board relation directly via Client::restore_board.
    let mut board_blob = Vec::new();
    rhtn_codec::encode::emit_array_head(&mut board_blob, 2);
    rhtn_codec::encode::emit_uint(&mut board_blob, 1);
    rhtn_codec::encode::emit_array_head(&mut board_blob, 1);
    rhtn_codec::encode::emit_array_head(&mut board_blob, 2);
    rhtn_codec::encode::emit_bstr(&mut board_blob, &past_subnet_id);
    rhtn_codec::encode::emit_bstr(&mut board_blob, &past_pool.encode());
    assert_eq!(c.restore_board(&board_blob), Some(1));

    // 6. Horizon seen fact preserved.
    c.horizon.restore_seen([0x77; 32], 1_790_000_123);

    // Export & restore onto a wiped device knowing nobody.
    let dm_snap = vec![
        (
            "dm/index".to_string(),
            br#"[{"peer":"p1"},{"peer":"p2"}]"#.to_vec(),
        ),
        ("dm/p1".to_string(), b"0\t{\"mine\":true}\n".to_vec()),
        ("dm/p2".to_string(), b"0\t{\"mine\":false}\n".to_vec()),
    ];
    let blob = c.export_with_threads(dm_snap.clone()).expect("export");

    let mut restored = fresh("alice", 1_790_000_000_000);
    let (contents, _) = restored.import(&blob).expect("import");
    let (_, restored_threads) = restored
        .install_returning_threads(contents)
        .expect("install");

    assert_eq!(restored_threads, dm_snap, "all DM threads restored");

    // All 3 agreed nodes (operator + patron + unmet grandpatron) restored.
    let agreed: std::collections::BTreeMap<_, _> = restored.agreed().into_iter().collect();
    assert_eq!(agreed.len(), 3, "all three subnet serving nodes restored");
    assert_eq!(
        agreed.get(&alice.public.keyhash),
        Some(&vec!["10.0.0.1:7431".to_string()])
    );
    assert_eq!(
        agreed.get(&patron_b.public.keyhash),
        Some(&vec!["10.0.0.2:7431".to_string()])
    );
    assert_eq!(
        agreed.get(&grandpatron_c.public.keyhash),
        Some(&vec!["10.0.0.3:7431".to_string()])
    );

    // Unmet grandpatron's key material restored into BOTH `payload.carried` and `known`!
    assert_eq!(
        restored.payload.carried.get(&grandpatron_c.public.keyhash),
        Some(&grandpatron_c.public.key_material()),
        "unmet grandpatron carried material preserved"
    );
    assert!(
        restored
            .known
            .iter()
            .any(|k| k.keyhash == grandpatron_c.public.keyhash),
        "unmet grandpatron pinned in known for TLS verification"
    );

    // Multi-subnet serving_at, last_from, and pending relocations restored.
    let serving: std::collections::BTreeMap<_, _> = restored.serving_at().into_iter().collect();
    assert_eq!(serving.get(&anchor_a), Some(&alice.public.keyhash));
    assert_eq!(serving.get(&anchor_b), Some(&patron_b.public.keyhash));
    assert_eq!(serving.get(&anchor_c), Some(&grandpatron_c.public.keyhash));
    assert_eq!(
        restored.last_from(&horizon_b.public.keyhash),
        Some(anchor_b)
    );
    assert_eq!(
        restored.last_from(&horizon_c.public.keyhash),
        Some(anchor_c)
    );
    assert_eq!(
        restored.relocation(&patron_b.public.keyhash).map(|r| r.to),
        Some("10.0.0.22:7431".to_string()),
        "pending relocation restored"
    );

    // Past subnet's Board post restored intact.
    let threads = restored.board_threads_held(&past_subnet_id);
    assert_eq!(threads.len(), 1, "past subnet board thread restored");
    assert_eq!(threads[0].title.as_deref(), Some("Past subnet note"));

    // Horizon seen fact restored.
    assert!(
        restored
            .horizon
            .seen()
            .iter()
            .any(|(t, _)| *t == [0x77; 32]),
        "horizon seen state restored"
    );

    // Every contact class restored into `contacts_held()` (all sealable) and `known`.
    let held: std::collections::BTreeMap<_, _> = restored
        .contacts_held()
        .into_iter()
        .map(|ct| (ct.keyhash, ct))
        .collect();
    for (label, who) in [
        ("patron_b", &patron_b),
        ("horizon_b", &horizon_b),
        ("horizon_c", &horizon_c),
        ("past_peer", &past_peer),
        ("met_no_subnet", &met_no_subnet),
        ("introduced_no_subnet", &introduced_no_subnet),
    ] {
        let row = held
            .get(&who.public.keyhash)
            .unwrap_or_else(|| panic!("{label} missing from contacts_held"));
        assert!(row.sealable, "{label} must remain sealable after restore");
        assert!(
            restored
                .known
                .iter()
                .any(|k| k.keyhash == who.public.keyhash),
            "{label} must be in known after restore"
        );
    }
}
