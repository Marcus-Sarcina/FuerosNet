//! The boundary the mobile shells bind to.
//!
//! The ceremony needs a camera (`light-client-requirements.md` §1.3), which
//! exists on a phone and not in a Rust process, so the light client application is Kotlin and Swift over
//! this crate. Everything above the boundary is a platform shell;
//! everything below it is the reference library.
//!
//! **One crate, deliberately.** The application tier depends on this and
//! nothing else in the workspace, so the shells have one surface to track
//! and a later move of the applications to their own repository has one
//! seam to cut.
//!
//! **The traffic is one-way in each direction.** [`client`] carries what a
//! shell asks of the client; [`device`] carries the platform's hardware
//! inward, implementing the interfaces `rhtn-client` already declares;
//! [`types`] holds what crosses in either direction.
//!
//! **No decision is taken here.** A rule enforced at this boundary and not
//! below it would be absent from every other client, so the facade
//! translates and never adjudicates.
//!
//! **`uniffi` is the binding generator.** The facade stays plain Rust — the
//! scaffolding reads it rather than shaping it — and the Kotlin the Android
//! shell speaks is generated from the built library by
//! `mobile/android/tools/build-native.sh`.
#![warn(missing_docs)]

uniffi::setup_scaffolding!();

// **What every shell computes before it draws** rides in this library:
// the binding generator finds `rhtn-shell`'s functions here and writes them
// as a package of their own, and a shell written in Rust names them as
// `rhtn_ffi::shell`, taking nothing from below the boundary to do it.
pub use rhtn_shell as shell;
rhtn_shell::uniffi_reexport_scaffolding!();

// Two flavours of one build, never both (see `rhtn-client`'s manifest).
#[cfg(all(feature = "releasable", feature = "fieldtest"))]
compile_error!(
    "rhtn-ffi: `releasable` and `fieldtest` are two flavours of one build; \
     build the field-test flavour with `--no-default-features --features fieldtest`"
);

/// What a shell asks of the kernel: every call the ceremony, the
/// conversation and the session need.
pub mod client;
/// What the kernel asks of the platform: the camera, the radios, the
/// clock, randomness, storage, custody and diagnostics.
pub mod device;
pub(crate) mod diag;
/// A node and identities in one process, for a shell's own tests.
#[cfg(feature = "harness")]
pub mod harness;
/// The launch across the boundary: the crate's composition and adapters
/// over the shell's HTTP (`light-client-requirements.md` §10).
pub mod launch;
/// What a shell written in Rust takes from below the boundary, named in
/// one place.
#[cfg(feature = "native")]
pub mod native;
/// The session and the payload path behind the boundary, and the events
/// a shell reads from them.
pub mod net;
/// An identity's conversations at rest, which the kernel keeps and seals.
pub mod threads;
/// The types that cross the boundary, in the shapes UniFFI can carry.
pub mod types;

/// Derive the 64-byte kernel seed pair (Ed25519 || ML-DSA-65) from a 32-byte
/// BIP-39 master via `rhtn_crypto::kdf::identity_seeds` (RFC 5869 HKDF-SHA-256).
///
/// Exported across the FFI boundary so Android, desktop, and any future shell
/// share the single vetted derivation in `rhtn-crypto` rather than duplicating
/// HKDF in platform code (`light-client-requirements.md` §9).
#[uniffi::export]
pub fn derive_identity_seeds(master: Vec<u8>) -> Result<Vec<u8>, types::Refused> {
    let seeds = rhtn_crypto::kdf::identity_seeds(&master).map_err(types::Refused::new)?;
    Ok(seeds.to_vec())
}

/// Zeroizing wrapper over [`rhtn_crypto::kdf::identity_seeds`] for Rust shells
/// linking `rhtn-ffi` directly.
pub fn identity_seeds(master: &[u8]) -> Result<zeroize::Zeroizing<[u8; 64]>, &'static str> {
    rhtn_crypto::kdf::identity_seeds(master)
}

#[cfg(test)]
mod scan_real_encoder_tests {
    use rhtn_shell::scan::{ScanKind, classify, classify_text, decode_hex_text};

    #[test]
    fn universal_scanner_classifies_every_real_wire_encoder_output() {
        // 1. Real package offering (`fueros://install?...`)
        let manifest = r#"{"name":"Demo","version":"0.1.0","capabilities":[]}"#;
        let offering = rhtn_client::offering::compose(&rhtn_client::offering::Offering {
            name: "Demo".into(),
            image: format!("ghcr.io/example/demo@sha256:{}", "a".repeat(64)),
            authority: "demo".into(),
            port: Some(8080),
            manifest: manifest.into(),
        });
        assert_eq!(classify_text(offering.clone()), ScanKind::Offering);
        assert_eq!(classify(offering.into_bytes()), ScanKind::Offering);

        // 2. Real node invitation (`fueros://attach?...`)
        let invitation = rhtn_client::invitation::compose(&rhtn_client::invitation::Invitation {
            at: "203.0.113.5:7431".into(),
            patron: Some([0x11; 32]),
            subnet: Some([0x22; 32]),
            member: Some([0x33; 32]),
            as_label: Some("Alice".into()),
        });
        assert_eq!(classify_text(invitation.clone()), ScanKind::Invitation);
        assert_eq!(classify(invitation.into_bytes()), ScanKind::Invitation);

        // 3. Real DeviceOffer (`wire-format.md` §14.3.3)
        let offer = rhtn_client::local::DeviceOffer {
            device: [0xaa; 32],
            secret: [0xbb; 32],
            reach: "192.168.1.10:7455".into(),
        }
        .encode();
        assert_eq!(classify(offer.clone()), ScanKind::PairingOffer);
        let offer_hex: String = offer.iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(classify_text(offer_hex.clone()), ScanKind::PairingOffer);
        assert_eq!(decode_hex_text(offer_hex), Some(offer));

        // 4. Real OpticalContribution (`wire-format.md` §14.3.2)
        let id = rhtn_crypto::SigningIdentity::from_seeds(&[1u8; 32], &[2u8; 32]);
        let optical = rhtn_client::local::OpticalContribution {
            material: id.public.key_material(),
            device: id.public.keyhash,
            contribution: [0xcc; 16],
        }
        .encode();
        assert_eq!(classify(optical), ScanKind::Ceremony);

        // 5. Real Introduction (`wire-format.md` §2.3)
        let ek = rhtn_crypto::encryption_key::own(&id);
        let loc = rhtn_archive::tx::Locator::root(
            id.public.keyhash,
            rhtn_archive::tx::Seqno {
                series: 1,
                counter: 0,
            },
        );
        let sloc = rhtn_archive::locator::signed_locator(&id, &loc);
        let intro = rhtn_archive::locator::introduction(&id.public.key_material(), &ek, &sloc);
        assert_eq!(classify(intro), ScanKind::Intake);
    }
}
