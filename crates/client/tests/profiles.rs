//! The profiles this client publishes about itself: when, and at what
//! counter.

mod common;

use common::harness::setup;
use common::kh;
use rhtn_archive::profile::Profile;
use rhtn_client::ceremony::Msg;

const PARTIES: [&str; 4] = ["alice", "bob", "w1", "w2"];

/// The counters of every own profile a batch of messages carries.
fn published_at(msgs: &[Msg]) -> Vec<u64> {
    msgs.iter()
        .filter_map(|m| match m {
            Msg::PublishProfile(b) => Profile::parse(b).ok().map(|p| p.published_at),
            _ => None,
        })
        .collect()
}

/// A client with a position and a default name publishes that name to
/// the subnet it acts in at once, and **re-signs it at every attach at a
/// higher counter** (`light-client-requirements.md` §4.4) — the held bytes
/// resent unchanged are what a node refuses as not later
/// (`infra-client-requirements.md` §6.2), and a refusal fails the attach.
// acceptance: PRD-20
#[test]
fn a_held_profile_is_re_signed_at_a_higher_counter_at_each_attach() {
    let mut s = setup(&PARTIES);
    // nothing to publish to before a position: the name is kept and goes
    // out when there is a subnet to go to
    let none = s
        .client("alice")
        .set_default_alias("Alice")
        .expect("a name is kept");
    assert!(
        published_at(&none).is_empty(),
        "no subnet yet, so nowhere to publish"
    );

    s.adopted("bob", "alice", "w1", 1);
    let subnet = s.client("alice").subnets()[0];

    // the first attach publishes the public KIND_OWN profile and the separate
    // 2-hop KIND_ENCRYPTION_KEY object for its one subnet
    let first = published_at(&s.client("alice").attach(kh("w1"), &[]));
    assert_eq!(
        first.len(),
        2,
        "public profile and encryption-key object for its one subnet: {first:?}"
    );
    assert_eq!(
        s.client("alice").own_alias(&subnet).as_deref(),
        Some("Alice"),
        "and holds it as its own profile there"
    );

    // each later attach carries both again, signed later than the last
    let second = published_at(&s.client("alice").attach(kh("w1"), &[]));
    let third = published_at(&s.client("alice").attach(kh("w1"), &[]));
    assert_eq!((second.len(), third.len()), (2, 2));
    assert!(
        first[0] < second[0] && second[0] < third[0],
        "each attach signs at a higher counter: {first:?} {second:?} {third:?}"
    );

    // the party adopted asks for the subnet's own name from its root,
    // the anchor of its position there, holding no anchoring record
    let asked: Vec<rhtn_archive::profile::ProfileRequest> = s
        .client("bob")
        .profile_requests()
        .iter()
        .filter_map(|m| match m {
            Msg::ProfileRequest(b) => rhtn_archive::profile::ProfileRequest::decode(b).ok(),
            _ => None,
        })
        .collect();
    assert!(
        asked
            .iter()
            .any(|r| r.kind == rhtn_archive::profile::KIND_SUBNET
                && r.subnet == subnet
                && r.subject == kh("alice")),
        "bob asks alice, the root, for the subnet's profile: {asked:?}"
    );

    // a name set for the subnet itself is not overwritten by the default
    s.client("alice")
        .publish_profile(subnet, 0, "Alice at home", None)
        .expect("published");
    s.client("alice").set_default_alias("A.").expect("kept");
    assert_eq!(
        s.client("alice").own_alias(&subnet).as_deref(),
        Some("Alice at home"),
        "an override stays an override"
    );
}

/// **The kernel says which nouns changed, and says each once**: a reader
/// keeping a copy refreshes those and no others, and a second ask with
/// nothing between finds nothing.
#[test]
fn the_kernel_marks_the_nouns_it_changes_and_drains_them_once() {
    use rhtn_model::Noun;
    let mut s = setup(&PARTIES);
    // a fresh client has marked nothing a reader could miss
    let first = s.client("alice").take_changed();
    assert!(
        first.is_empty() || first.contains(&Noun::Contacts),
        "nothing surprising: {first:?}"
    );
    s.client("alice").set_default_alias("Alice").expect("kept");
    let marked = s.client("alice").take_changed();
    assert!(
        marked.contains(&Noun::Profiles),
        "a name is a profile: {marked:?}"
    );
    assert!(s.client("alice").take_changed().is_empty(), "drained");

    // an adoption places both parties: subnets and lines on each side
    s.adopted("bob", "alice", "w1", 1);
    let alice = s.client("alice").take_changed();
    assert!(
        alice.contains(&Noun::Subnets) && alice.contains(&Noun::Lines),
        "the patron: {alice:?}"
    );
    let bob = s.client("bob").take_changed();
    assert!(
        bob.contains(&Noun::Subnets) && bob.contains(&Noun::Lines),
        "the adopted: {bob:?}"
    );
    assert!(
        s.client("bob").take_changed().is_empty(),
        "and nothing twice"
    );
}

/// **A meeting is its outcome**: the presence record held, with whom,
/// witnessed by whom, and what rested on it — composed from the archive
/// and nothing of the ceremony's in-flight state [author, 2026-10-29].
#[test]
fn a_meeting_is_read_off_the_records_with_what_rested_on_it() {
    use rhtn_model::Noun;
    let mut s = setup(&PARTIES);
    assert!(
        s.client("alice").meetings_held().is_empty(),
        "nothing met yet"
    );
    let adoption = s.adopted("bob", "alice", "w1", 1);
    let mine = s.client("alice").meetings_held();
    assert_eq!(
        mine.len(),
        1,
        "one meeting, the one the adoption rested on: {mine:?}"
    );
    let m = &mine[0];
    assert_eq!(m.counterparty, kh("bob"));
    assert_eq!(m.adoption, Some(adoption), "the adoption rested on it");
    assert_eq!(m.peering, None);
    // the harness's record is witnessless, and the noun says so rather
    // than filling it in
    assert!(
        m.witnesses.is_empty(),
        "no witness signed it: {:?}",
        m.witnesses
    );
    // and bob reads the same meeting from his side
    let his = s.client("bob").meetings_held();
    assert_eq!(his.len(), 1);
    assert_eq!(his[0].record, m.record);
    assert_eq!(his[0].counterparty, kh("alice"));
    // the kernel said so
    assert!(s.client("bob").take_changed().contains(&Noun::Meetings));
}

/// **A name a person chose is published and never recorded** (PRD-14,
/// `light-client-requirements.md` §4.3, §4.4; design §12.8): a profile is
/// fetched by whoever asks and replaced by its subject, where a record is
/// permanent and public to anyone shown it. A name inside one could never
/// be withdrawn or corrected.
///
/// The other two halves of PRD-14 are held elsewhere:
/// `a_held_profile_is_re_signed_at_a_higher_counter_at_each_attach` above
/// for the publishing, and `ChromeTest`'s
/// `an_orbs_mark_is_the_published_name_or_the_keyhash_and_never_a_guess`
/// for showing a contact by its alias or else by its keyhash.
// acceptance: PRD-14
#[test]
fn a_chosen_name_is_published_and_appears_in_no_record() {
    const NAME: &str = "Quillfeather";
    let mut s = setup(&PARTIES);
    s.client("alice")
        .set_default_alias(NAME)
        .expect("a name is kept");
    s.adopted("bob", "alice", "w1", 1);
    let subnet = s.client("alice").subnets()[0];
    let published = published_at(&s.client("alice").attach(kh("w1"), &[]));
    assert_eq!(
        published.len(),
        2,
        "the name went out as KIND_OWN beside KIND_ENCRYPTION_KEY"
    );
    assert_eq!(
        s.client("alice").own_alias(&subnet).as_deref(),
        Some(NAME),
        "and is held as this client's own there"
    );

    // **and it is in nothing that was signed.** Every record this client
    // holds, body and all: a name is in none of them.
    let records: Vec<Vec<u8>> = s.client("alice").store.records.values().cloned().collect();
    assert!(!records.is_empty(), "there are records to look through");
    for r in &records {
        assert!(
            !r.windows(NAME.len()).any(|w| w == NAME.as_bytes()),
            "a record carries the chosen name, which could then never be \
             withdrawn or corrected"
        );
    }
}

/// **Full trust-horizon contacts (`light-client-requirements.md` §4.3)**
/// [author, 2026-11-30]: a client (dave, adopted by alice) that has never met
/// bob (alice's other child) or carol (bob's child) receives their adoptions
/// via `TopologyPush` — even out of order (carol before bob) — pins their
/// verified `KeyMaterial`, records them as `How::Horizon` contacts, fetches
/// their `KIND_OWN` profiles carrying field 8 (`EncryptionKey`), and can seal
/// a direct message to carol without meeting or scanning a card.
#[test]
fn propagated_horizon_members_become_sealable_contacts_and_can_be_messaged() {
    let mut s = setup(&["alice", "bob", "carol", "c1", "w1", "w2"]);
    // alice adopts c1 first, then bob, then bob adopts carol.
    // c1 never meets bob or carol and starts knowing neither's key material.
    let _c1_adopt = s.adopted("c1", "alice", "w1", 1);
    s.stranger("c1", "bob");
    s.stranger("c1", "carol");
    let bob_adopt = s.adopted("bob", "alice", "w1", 1);
    let carol_adopt = s.adopted("carol", "bob", "w1", 1);
    let subnet = s.client("alice").subnets()[0];

    let bob_bytes = s
        .client("alice")
        .store
        .records
        .get(&bob_adopt)
        .expect("bob adoption")
        .clone();
    let carol_bytes = s
        .client("bob")
        .store
        .records
        .get(&carol_adopt)
        .expect("carol adoption")
        .clone();

    // Deliver out of order: carol's adoption arrives before bob's.
    // c1 does not yet know bob, so carol parks as Pending and is NOT pinned.
    let took_carol = s.client("c1").take_propagated(&carol_bytes);
    assert_eq!(took_carol, rhtn_client::horizon::Took::Pending);
    assert!(
        !s.client("c1")
            .contacts_held()
            .iter()
            .any(|c| c.keyhash == kh("carol")),
        "unverified pending adoption must not add carol as a contact"
    );

    // Now bob's adoption arrives (signed by alice, whom c1 already pins).
    // That verifies bob, adds bob as How::Horizon, AND cascades to release
    // carol's parked adoption and add carol as How::Horizon.
    let took_bob = s.client("c1").take_propagated(&bob_bytes);
    assert_eq!(took_bob, rhtn_client::horizon::Took::Applied);

    let contacts = s.client("c1").contacts_held();
    let bob_c = contacts
        .iter()
        .find(|c| c.keyhash == kh("bob"))
        .expect("bob added as horizon contact");
    let carol_c = contacts
        .iter()
        .find(|c| c.keyhash == kh("carol"))
        .expect("carol added via pending cascade as horizon contact");
    assert_eq!(bob_c.how, rhtn_model::How::Horizon);
    assert_eq!(carol_c.how, rhtn_model::How::Horizon);
    assert!(
        !bob_c.sealable,
        "not sealable before profile with EncryptionKey arrives"
    );
    assert!(!carol_c.sealable);

    // c1's missing_profile_requests asks for BOTH bob and carol in `subnet`.
    let missing: Vec<rhtn_archive::profile::ProfileRequest> = s
        .client("c1")
        .missing_profile_requests()
        .iter()
        .filter_map(|m| match m {
            Msg::ProfileRequest(b) => rhtn_archive::profile::ProfileRequest::decode(b).ok(),
            _ => None,
        })
        .collect();
    assert!(
        missing
            .iter()
            .any(|r| r.subject == kh("bob") && r.subnet == subnet),
        "c1 asks for bob's profile: {missing:?}"
    );
    assert!(
        missing
            .iter()
            .any(|r| r.subject == kh("carol") && r.subnet == subnet),
        "c1 asks for carol's profile: {missing:?}"
    );

    // Carol publishes her KIND_OWN display profile, which emits BOTH the
    // public KIND_OWN object (no field 8) and the separate 2-hop
    // KIND_ENCRYPTION_KEY object (field 8 EncryptionKey).
    let carol_pub = s
        .client("carol")
        .publish_profile(subnet, rhtn_archive::profile::KIND_OWN, "Carol", None)
        .expect("carol publishes profile");
    let published: Vec<Vec<u8>> = carol_pub
        .iter()
        .filter_map(|m| match m {
            Msg::PublishProfile(b) => Some(b.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(
        published.len(),
        2,
        "KIND_OWN publishes public display profile and separate KIND_ENCRYPTION_KEY"
    );
    let parsed_own = Profile::parse(&published[0]).expect("parse carol display profile");
    assert_eq!(parsed_own.kind, rhtn_archive::profile::KIND_OWN);
    assert!(
        parsed_own.encryption_key.is_none(),
        "public KIND_OWN display profile carries no field 8 EncryptionKey"
    );
    let parsed_ek = Profile::parse(&published[1]).expect("parse carol encryption-key object");
    assert_eq!(parsed_ek.kind, rhtn_archive::profile::KIND_ENCRYPTION_KEY);
    assert!(
        parsed_ek.encryption_key.is_some(),
        "KIND_ENCRYPTION_KEY carries field 8 EncryptionKey"
    );

    for bytes in published {
        let reply = rhtn_archive::profile::ProfileReply {
            nonce: [7u8; 16],
            profile: Some(bytes),
            code: None,
        }
        .encode();
        assert!(
            s.client("c1")
                .take_profile_reply(&reply)
                .expect("c1 takes carol's reply"),
            "profile reply accepted"
        );
    }

    let carol_after = s
        .client("c1")
        .contacts_held()
        .into_iter()
        .find(|c| c.keyhash == kh("carol"))
        .expect("carol contact");
    assert_eq!(carol_after.alias.as_deref(), Some("Carol"));
    assert!(carol_after.sealable, "carol is now sealable for DMs");

    // c1 can now reseal a direct message to carol (requests node key rather
    // than failing with NoEncryptionKey).
    let dm = rhtn_client::payload::wrap(rhtn_client::payload::KIND_APPLICATION, b"hello carol");
    let msgs = s
        .client("c1")
        .reseal(kh("carol"), dm)
        .expect("c1 can seal a DM to horizon contact carol");
    assert!(
        matches!(msgs.as_slice(), [Msg::NodeKeyRequest(ks)] if ks == &[kh("carol")]),
        "reseal proceeds to fetch carol's node key: {msgs:?}"
    );
}

/// A propagated adoption outside this client's 2-hop trust horizon is refused:
/// its carried key material is NOT pinned and no contact is created.
/// Repeated `missing_profile_requests()` calls do not re-ask already-asked
/// pairs until the next `attach()`.
#[test]
fn three_hop_adoption_is_refused_and_missing_profile_requests_deduplicate() {
    let mut s = setup(&["alice", "bob", "carol", "c1", "w1", "w2"]);
    // Chain: alice -> bob -> carol -> w2 (w2 is 3 hops from alice, 2 from bob)
    // and alice -> c1 (so c1 is 1 hop from bob, 2 from carol, 3 from w2).
    let _c1_adopt = s.adopted("c1", "alice", "w1", 1);
    s.stranger("c1", "bob");
    s.stranger("c1", "carol");
    s.stranger("c1", "w2");
    let bob_adopt = s.adopted("bob", "alice", "w1", 1);
    let carol_adopt = s.adopted("carol", "bob", "w1", 1);
    let w2_adopt = s.adopted("w2", "carol", "w1", 1);

    let bob_bytes = s
        .client("alice")
        .store
        .records
        .get(&bob_adopt)
        .unwrap()
        .clone();
    let carol_bytes = s
        .client("bob")
        .store
        .records
        .get(&carol_adopt)
        .unwrap()
        .clone();
    let w2_bytes = s
        .client("carol")
        .store
        .records
        .get(&w2_adopt)
        .unwrap()
        .clone();

    assert_eq!(
        s.client("c1").take_propagated(&bob_bytes),
        rhtn_client::horizon::Took::Applied
    );
    assert_eq!(
        s.client("c1").take_propagated(&carol_bytes),
        rhtn_client::horizon::Took::Applied
    );
    // w2 is 3 hops from c1 (c1 --sibling--> bob -> carol -> w2): refused!
    assert_eq!(
        s.client("c1").take_propagated(&w2_bytes),
        rhtn_client::horizon::Took::Refused,
        "3-hop adoption must be refused at the client boundary"
    );
    assert!(
        !s.client("c1")
            .contacts_held()
            .iter()
            .any(|c| c.keyhash == kh("w2")),
        "3-hop member must not be added to contacts"
    );

    // First missing_profile_requests asks for bob and carol; immediate repeat
    // within PROFILE_RETRY_COOLDOWN_S asks for nobody (no K x M storm), and
    // advancing the clock past the cooldown retries once a newly adopted peer
    // has had time to attach and publish.
    let first = s.client("c1").missing_profile_requests();
    assert!(
        !first.is_empty(),
        "first sweep asks for newly discovered horizon members"
    );
    let second = s.client("c1").missing_profile_requests();
    assert!(
        second.is_empty(),
        "repeated missing_profile_requests within cooldown must not re-ask: {second:?}"
    );
    s.clock
        .set(s.clock.get() + rhtn_client::ceremony::Client::PROFILE_RETRY_COOLDOWN_S * 1_000);
    let after_cooldown = s.client("c1").missing_profile_requests();
    assert!(
        !after_cooldown.is_empty(),
        "missing_profile_requests must retry once the cooldown elapses"
    );
}

#[test]
fn set_default_alias_updates_non_overridden_subnets_and_preserves_overrides() {
    let mut s = setup(&PARTIES);
    s.client("alice")
        .set_default_alias("Alice")
        .expect("initial default alias");
    s.adopted("bob", "alice", "w1", 1);
    let subnet_one = s.client("alice").subnets()[0];

    // Attach publishes "Alice" in subnet_one.
    let _ = s.client("alice").attach(kh("w1"), &[]);
    assert_eq!(
        s.client("alice").own_alias(&subnet_one).as_deref(),
        Some("Alice")
    );

    // Give alice an avatar while still using the default alias.
    let avatar = vec![0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a];
    s.client("alice")
        .publish_profile(subnet_one, 0, "Alice", Some((1, avatar.clone())))
        .expect("avatar published");

    // Changing default_alias propagates to subnet_one (since its alias matched the
    // previous default) AND preserves the chosen avatar image.
    let updated = s
        .client("alice")
        .set_default_alias("Alice M.")
        .expect("updated default alias");
    assert_eq!(
        published_at(&updated).len(),
        2,
        "updating default alias emits KIND_OWN and KIND_ENCRYPTION_KEY: {updated:?}"
    );
    assert_eq!(
        s.client("alice").own_alias(&subnet_one).as_deref(),
        Some("Alice M.")
    );
    let raw = s.client("alice").store.profiles.get(&subnet_one).unwrap();
    let parsed = Profile::parse(raw).unwrap();
    assert_eq!(
        parsed.image,
        Some((1, avatar)),
        "avatar image must be preserved when default alias is updated"
    );

    // Setting an explicit per-subnet override protects that subnet from future
    // default_alias edits.
    s.client("alice")
        .publish_profile(subnet_one, 0, "Alice at Work", None)
        .expect("override");
    let after_override = s
        .client("alice")
        .set_default_alias("Alice Z.")
        .expect("default updated again");
    assert!(
        published_at(&after_override).is_empty(),
        "overridden subnet must not be republished when default alias changes"
    );
    assert_eq!(
        s.client("alice").own_alias(&subnet_one).as_deref(),
        Some("Alice at Work")
    );
}

#[test]
fn placed_by_and_attach_tab_publish_default_alias() {
    let mut s = setup(&PARTIES);
    let adopt_txid = s.adopted("bob", "alice", "w1", 1);
    let adoption = s
        .client("alice")
        .store
        .records
        .get(&adopt_txid)
        .expect("adoption record")
        .clone();

    // Build a fresh restored-from-seed client for bob (no local archive) with a
    // default alias already set.
    let mut restored = setup(&PARTIES);
    restored
        .client("bob")
        .set_default_alias("Bob Restored")
        .expect("default alias kept");
    assert!(restored.client("bob").subnets().is_empty());

    // Learning placement via `placed_by` queues KIND_OWN + KIND_ENCRYPTION_KEY
    // immediately so the adaptor can publish without waiting for a reconnect.
    restored
        .client("bob")
        .placed_by(kh("alice"), Some(adoption), true)
        .expect("placement accepted");
    let queued = restored.client("bob").take_pending_profile_publications();
    assert_eq!(
        published_at(&queued).len(),
        2,
        "placed_by must queue KIND_OWN and KIND_ENCRYPTION_KEY: {queued:?}"
    );
    let subnet = restored.client("bob").subnets()[0];
    assert_eq!(
        restored.client("bob").own_alias(&subnet).as_deref(),
        Some("Bob Restored")
    );

    // `attach_tab` publishes the default alias if absent (e.g. a newly restored
    // client attaching a second tab before a full attach).
    let mut tabbed = setup(&PARTIES);
    tabbed.adopted("bob", "alice", "w1", 1);
    // Clear any auto-published profile and keep only default_alias.
    tabbed.client("bob").store.profiles.clear();
    tabbed.client("bob").store.default_alias = Some("Bob Tab".into());
    let tab_msgs = tabbed.client("bob").attach_tab(kh("w1"));
    assert_eq!(
        published_at(&tab_msgs).len(),
        2,
        "attach_tab must publish default KIND_OWN profile if absent"
    );
    let tab_subnet = tabbed.client("bob").subnets()[0];
    assert_eq!(
        tabbed.client("bob").own_alias(&tab_subnet).as_deref(),
        Some("Bob Tab")
    );
}

#[test]
fn legacy_pre_split_kind_own_profile_with_field_8_migrates_cleanly_on_attach() {
    use rhtn_archive::profile::{KIND_ENCRYPTION_KEY, KIND_OWN};
    use rhtn_codec::encode::{emit_array_head, emit_bstr, emit_map_head, emit_tstr, emit_uint};

    let mut s = setup(&PARTIES);
    s.adopted("bob", "alice", "w1", 1);
    let subnet = s.client("alice").subnets()[0];
    let avatar = vec![0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a];
    let legacy_ts: u64 = 1_900_000_000;

    // Construct a legacy pre-split KIND_OWN profile carrying field 8
    // (`EncryptionKey`), which strict post-split `Profile::parse` rejects.
    let ek = s
        .client("alice")
        .own_encryption_key()
        .expect("alice encryption key");
    let mut legacy = Vec::new();
    emit_map_head(&mut legacy, 8);
    emit_uint(&mut legacy, 1);
    emit_bstr(&mut legacy, &kh("alice"));
    emit_uint(&mut legacy, 2);
    emit_bstr(&mut legacy, &subnet);
    emit_uint(&mut legacy, 3);
    emit_uint(&mut legacy, KIND_OWN);
    emit_uint(&mut legacy, 4);
    emit_tstr(&mut legacy, "Legacy Alice");
    emit_uint(&mut legacy, 5);
    emit_array_head(&mut legacy, 2);
    emit_uint(&mut legacy, 1);
    emit_bstr(&mut legacy, &avatar);
    emit_uint(&mut legacy, 6);
    emit_uint(&mut legacy, legacy_ts);
    emit_uint(&mut legacy, 7);
    emit_bstr(&mut legacy, &[0u8; 64]);
    emit_uint(&mut legacy, 8);
    legacy.extend_from_slice(&ek);

    assert!(
        Profile::parse(&legacy).is_err(),
        "pre-split KIND_OWN carrying field 8 must be rejected by strict Profile::parse"
    );

    s.client("alice").store.profiles.insert(subnet, legacy);
    assert_eq!(
        s.client("alice").own_alias(&subnet).as_deref(),
        Some("Legacy Alice"),
        "client reads its own legacy alias before attach migration"
    );

    // On attach, `refreshed_profiles` migrates the legacy blob into a clean
    // split KIND_OWN (without field 8, preserving alias and avatar, counter >
    // legacy_ts) plus a separate KIND_ENCRYPTION_KEY (kind 2).
    let msgs = s.client("alice").attach(kh("w1"), &[]);
    let published: Vec<Profile> = msgs
        .iter()
        .filter_map(|m| match m {
            Msg::PublishProfile(b) => Profile::parse(b).ok(),
            _ => None,
        })
        .collect();
    assert_eq!(
        published.len(),
        2,
        "attach must emit clean split KIND_OWN and KIND_ENCRYPTION_KEY: {published:?}"
    );
    let own = published
        .iter()
        .find(|p| p.kind == KIND_OWN)
        .expect("KIND_OWN emitted");
    assert_eq!(own.alias, "Legacy Alice");
    assert_eq!(own.image, Some((1, avatar)));
    assert!(own.encryption_key.is_none());
    assert!(
        own.published_at > legacy_ts,
        "re-signed KIND_OWN must advance past legacy timestamp"
    );
    let ek_obj = published
        .iter()
        .find(|p| p.kind == KIND_ENCRYPTION_KEY)
        .expect("KIND_ENCRYPTION_KEY emitted");
    assert!(ek_obj.encryption_key.is_some());

    // Local store now holds strict post-split bytes.
    let stored = s.client("alice").store.profiles.get(&subnet).unwrap();
    let reparsed = Profile::parse(stored).expect("stored profile is now clean post-split KIND_OWN");
    assert_eq!(reparsed.alias, "Legacy Alice");

    // Corrupt garbage in `store.profiles` must not block `default_alias`.
    s.client("alice")
        .store
        .profiles
        .insert(subnet, vec![0xff, 0x00, 0x01]);
    let replaced = s
        .client("alice")
        .set_default_alias("Recovered Alice")
        .expect("default alias replaces corrupt entry");
    assert_eq!(published_at(&replaced).len(), 2);
    assert_eq!(
        s.client("alice").own_alias(&subnet).as_deref(),
        Some("Recovered Alice")
    );
}
