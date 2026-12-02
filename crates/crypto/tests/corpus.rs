//! The test-vector corpus (`test-vectors/corpus.json`, rhtn-test-corpus/1)
//! run through the codec and crypto crates: every bytes-class entry, deep
//! verification of envelopes, presentations and standalone records, and the
//! cross-entry bindings.  Descended from the standalone Rust corpus runner,
//! retired on 2026-09-22 once this test carried every entry.

use rhtn_codec::cbor::*;
use rhtn_codec::cose::{self, aad};
use rhtn_codec::frame::{self, Stream};
use rhtn_codec::schema::{self, Family};
use rhtn_crypto::identity::testkit::test_identity;
use rhtn_crypto::verify;

mod common;

pub use common::{NAMES, corpus, held, identities};

/// The reply family a corpus reply entry belongs to, as the corpus states
/// it on the entry.
///
/// **The name table is `common`'s**, and is not repeated here: two copies
/// of it disagreed once, when a family was added to one and not the other,
/// and the corpus entry that named it panicked in the tests that used the
/// other copy.
fn reply_family(e: &serde_json::Value) -> Family {
    let name = e["family"]
        .as_str()
        .unwrap_or_else(|| panic!("{}: no reply family stated", e["id"]));
    match common::family_by_name(name) {
        Some(f) => f,
        None => panic!("{}: unknown reply family {name}", e["id"]),
    }
}

/// A frame parses on whichever stream accepts it; the type spaces overlap
/// and the fixtures do not say which stream carried them.
fn parse_frame(raw: &[u8]) -> Result<frame::Frame, Error> {
    match frame::parse(Stream::Control, raw) {
        Ok(f) if f.family.is_some() => Ok(f),
        _ => frame::parse(Stream::Request, raw),
    }
}

// functional: SCH-002
// functional: SCH-003
// functional: SCH-004
// functional: SCH-005
// functional: SCH-006
// functional: SCH-007
// functional: SCH-008
// functional: SCH-009
// functional: SCH-010
// functional: SCH-012
// functional: SCH-013
// functional: SCH-014
// functional: SCH-015
// functional: SCH-016
// functional: SCH-017
// functional: SCH-018
// functional: SCH-019
// functional: SCH-020
// functional: SCH-021
// functional: SCH-022
// functional: SCH-023
// functional: SCH-024
// functional: SCH-025
// functional: SCH-026
// functional: ENC-001
// functional: ENC-003
// functional: ENC-006
// functional: ENC-007
// functional: TX-001
// functional: TX-010
// functional: TX-013
// functional: TX-020
// functional: TX-021
// functional: TX-022
// functional: TX-023
// functional: TX-024
// functional: TX-025
// functional: TX-029
#[test]
fn every_bytes_entry_agrees_with_its_expectation() {
    let corpus = corpus();
    assert_eq!(corpus["format"], "rhtn-test-corpus/1");
    let ids = held();
    let mut pass = 0u32;
    let mut failures: Vec<String> = Vec::new();
    let mut adopt_min: Vec<u8> = Vec::new();
    let mut pc1_txid: Vec<u8> = Vec::new();
    let mut normal_qid: Vec<u8> = Vec::new();
    let mut push_payload: Vec<u8> = Vec::new();
    let mut keygrant: Vec<u8> = Vec::new();

    for e in corpus["entries"].as_array().unwrap() {
        let id = e["id"].as_str().unwrap();
        if e["class"] != "bytes" {
            continue;
        }
        let expect = &e["expect"];
        let outcome = expect["outcome"].as_str().unwrap();
        let kind = expect["kind"].as_str().unwrap_or("");
        let layer = expect["layer"].as_str().unwrap_or("");
        // a shape fixture the corpus marks as carrying a stale signature is
        // checked structurally; every other signed fixture verifies
        let stale = expect["reason"]
            .as_str()
            .unwrap_or("")
            .contains("signature stale");
        let raw = hex::decode(e["hex"].as_str().unwrap()).unwrap();

        let verdict: Result<(), String> = if kind == "frame" {
            match (outcome, parse_frame(&raw)) {
                ("accept", Ok(_)) => Ok(()),
                ("accept", Err(err)) => Err(format!("frame must be accepted but: {err}")),
                ("reject", Err(_)) => Ok(()),
                ("reject", Ok(_)) => Err("reject frame passed".into()),
                _ => Err("unhandled".into()),
            }
        } else if kind == "reply" {
            let fam = reply_family(e);
            let r = parse_all(&raw)
                .map_err(|e| e.0)
                .and_then(|_| schema::check_unsigned(fam, &raw, 0).map_err(|e| e.0));
            match (outcome, r) {
                ("accept", Ok(())) => Ok(()),
                ("accept", Err(err)) => Err(format!("reply must be accepted but: {err}")),
                ("reject", Err(_)) => Ok(()),
                ("reject", Ok(())) => Err("reject reply passed".into()),
                _ => Err("unhandled".into()),
            }
        } else {
            let parsed = parse_all(&raw);
            match (outcome, parsed) {
                ("reject", Err(_)) if layer == "cbor" => Ok(()),
                ("reject", Ok(_)) if layer == "cbor" => Err("cbor-layer reject parsed".into()),
                (_, Err(err)) => Err(format!("must parse but: {err}")),
                ("accept", Ok(item)) => match kind {
                    "Delegation" => verify::delegation(&ids, &raw)
                        .map(|_| ())
                        .map_err(|e| e.to_string()),
                    "EncryptionKey" => verify::encryption_key(&ids, &raw)
                        .map(|_| ())
                        .map_err(|e| e.to_string()),
                    "envelope" => verify::envelope(&ids, &raw)
                        .map(|_| ())
                        .map_err(|e| e.to_string()),
                    "presentation" => verify::presentation(&ids, &raw).map_err(|e| e.to_string()),
                    k if verified_record_kind(k) && !stale => match (
                        schema::check_kind(&raw, k, &item),
                        verify::record(&ids, k, &raw),
                    ) {
                        (Err(e2), _) => Err(e2.0.into()),
                        (Ok(()), Ok(())) => Ok(()),
                        (Ok(()), Err(e2)) => Err(e2.to_string()),
                    },
                    _ => schema::check_kind(&raw, kind, &item).map_err(|e| e.0.into()),
                },
                // an envelope reject is one the verifier refuses: its
                // structure, its signer set, or an embedded block (§3.5, §4.1)
                ("reject", Ok(_)) if kind == "envelope" => match verify::envelope(&ids, &raw) {
                    Err(_) => Ok(()),
                    Ok(_) => Err("reject envelope passed our verifier".into()),
                },
                ("reject", Ok(item)) => {
                    let schema_ok = schema::check_kind(&raw, kind, &item).is_ok();
                    let sig_fails = (verified_record_kind(kind)
                        && !stale
                        && verify::record(&ids, kind, &raw).is_err())
                        || (kind == "Delegation" && verify::delegation(&ids, &raw).is_err())
                        || (kind == "EncryptionKey" && verify::encryption_key(&ids, &raw).is_err());
                    if !schema_ok || sig_fails {
                        Ok(())
                    } else if implemented_kind(kind) || verified_record_kind(kind) {
                        Err("reject entry passed our validator".into())
                    } else {
                        continue;
                    }
                }
                _ => Err("unhandled".into()),
            }
        };

        match id {
            "P-adopt-min" => adopt_min = raw.clone(),
            "P-alice-c1-record" => {
                if let Some(r) = value_slice(&raw, 3) {
                    pc1_txid = cose::sha256(&raw[r]).to_vec();
                }
            }
            "P-frame-13" => {
                let p = &raw[4..];
                let outer = array_item_ranges(p, 0).unwrap();
                let triple = array_item_ranges(p, outer[1].start).unwrap();
                let q = &p[triple[0].clone()];
                let r6 = value_slice(q, 6).unwrap();
                normal_qid = q[r6.start + 2..r6.end].to_vec();
                assert_eq!(
                    cose::sha256(&map_without_key(q, 6).unwrap()).to_vec(),
                    normal_qid,
                    "frame-13 query_id"
                );
                let c = &p[triple[1].clone()];
                let __ca_item = parse_all(c).unwrap();
                let Item::Array(ca) = &__ca_item else {
                    panic!()
                };
                let gp = |it: &Item| match it {
                    Item::Bytes(r) => c[r.clone()].to_vec(),
                    _ => Vec::new(),
                };
                let alice = test_identity("alice").public;
                assert!(
                    alice.verify_ed(
                        &gp(&ca[3]),
                        &cose::sig_structure_sign1(&gp(&ca[0]), aad::CONSENT, &normal_qid)
                    ),
                    "frame-13 consent"
                );
            }
            "P-frame-06" => {
                let p = &raw[4..];
                let __fa_item = parse_all(p).unwrap();
                let Item::Array(fa) = &__fa_item else {
                    panic!()
                };
                if let Item::Map(fm) = &fa[1]
                    && let Some(Item::Bytes(pr)) = map_get(fm, 2)
                {
                    push_payload = p[pr.clone()].to_vec();
                    verify::envelope(&ids, &push_payload).expect("inner envelope");
                }
            }
            "P-e2e-01" => keygrant = raw.clone(),
            _ => {}
        }
        match verdict {
            Ok(()) => pass += 1,
            Err(msg) => failures.push(format!("{id}: {msg}")),
        }
    }
    assert_eq!(
        push_payload, adopt_min,
        "TopologyPush payload is P-adopt-min"
    );
    let __kg_item = parse_all(&keygrant).unwrap();
    let Item::Map(kg) = &__kg_item else { panic!() };
    let gb = |k: u64| match map_get(kg, k) {
        Some(Item::Bytes(r)) => keygrant[r.clone()].to_vec(),
        _ => Vec::new(),
    };
    assert_eq!(gb(1), pc1_txid, "KeyGrant names the prior record");
    assert_eq!(gb(2), normal_qid, "KeyGrant names the current query");
    assert!(
        failures.is_empty(),
        "{} failures:\n{}",
        failures.len(),
        failures.join("\n")
    );
    eprintln!("corpus: {pass} entries agree");
    assert!(
        pass >= 149,
        "expected at least the runner's 149 agreements, got {pass}"
    );
}

/// Standalone records whose fixtures carry live signatures, verified as
/// such; a shape fixture that says its signature is stale by design is the
/// one exception, taken per fixture.
fn verified_record_kind(kind: &str) -> bool {
    matches!(
        kind,
        "CurrencyAttestation"
            | "CatalogEntry"
            | "AbuseReport"
            | "AnchorEntry"
            | "SubtreeAck"
            | "NodeKey"
            | "Profile"
            | "EndpointRecord"
            | "SignedLocator"
    )
}

fn implemented_kind(kind: &str) -> bool {
    matches!(
        kind,
        "VerifierResponse"
            | "Locator"
            | "NetworkPoint"
            | "LocationEvidence"
            | "Scope"
            | "Capabilities"
            | "CatalogEntry"
            | "CurrencyAttestation"
            | "ResolveReply"
            | "ResourceResponse"
            | "ArchiveRequest"
            | "NodeKey"
            | "Profile"
            | "NodeKeyRequest"
            | "NodeKeyBatchRequest"
            | "NodeKeyBatchReply"
            | "Sealed"
            | "SealedBody"
            | "Witness"
            | "body"
            | "SignedLocator"
            | "VerificationQuery"
            | "CatalogReply"
            | "RelayedPayload"
            | "Delegation"
            | "EncryptionKey"
            | "ArchiveReply"
            | "NodeKeyReply"
            | "OpticalContribution"
            | "TranscriptConfirm"
            | "IntentExchange"
            | "BundleContinuation"
            | "Candidates"
            | "CandidateHandover"
            | "CaptureKeyHandover"
            | "DeviceIntroduction"
            // **both introduction kinds, so a reject entry that started
            // passing would fail here** rather than be skipped as a kind
            // this side does not read: the schema implements each
            // (`wire-format.md` §§2.3, 2.4) [2026-10-13]
            | "Introduction"
            | "Card"
            | "DeviceCredential"
            | "ConsentReply"
            | "FishingProposal"
            | "WitnessRequest"
            | "WitnessAnswer"
            // the opening's kinds (s7.10.1, 20 to 25) [author, 2026-10-19]
            | "WitnessEngagement"
            | "ExchangeTrace"
            | "WitnessSet"
            | "WitnessKeep"
            | "WitnessStanddown"
            | "GatheredResponses"
            | "BackPointers"
            | "ProposedBody"
            | "SigningReply"
    )
}
