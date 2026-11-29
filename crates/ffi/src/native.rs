//! **What a shell written in Rust takes from the reference library**
//! [author, 2026-11-28].
//!
//! The application tier depends on this crate and nothing else in the
//! workspace (the crate's own first page). A shell in Kotlin or Swift
//! meets that through the binding; a shell in Rust links the kernel with
//! no binding between them [author, 2026-11-18], and could as easily link
//! every crate beneath it. So what such a shell takes from below is named
//! here and only here: the items, and the two small computations that
//! were being done above the boundary.
//!
//! **This is a list, and it is meant to stay short.** Each entry is
//! something a desktop does that a phone leaves to its platform or to a
//! screen: an HTTPS client of its own, the far end of the local interface,
//! a file's size held against the utility's limit. An entry is added when
//! a shell needs it and not before.
//!
//! Compiled with the `native` feature, which the phone's library leaves
//! off: it brings the launch's HTTPS client and the system's trust roots.

/// **The launch's adapters and the transport they are driven over**
/// (`light-client-requirements.md` §10): a shell on a desktop speaks to a
/// provider with [`TlsTransport`], over the operating system's own roots.
pub use rhtn_launch::tls::TlsTransport;
pub use rhtn_launch::{Provider, QUIC_PORT, SURFACE_SOCKET, Transport, provider, provider_names};

/// **The local interface's objects** (`wire-format.md` §14.3.3), composed
/// and read through the kernel's own codec: the far end of a pairing, as
/// a desktop is.
pub mod local {
    pub use rhtn_client::local::{
        DeviceCredential, DeviceIntroduction, DeviceNext, DeviceOffer, DeviceSession, DeviceStart,
    };
}

/// **A package offering, read** (`infra-client-requirements.md` §9.4).
pub mod offering {
    pub use rhtn_client::offering::{Offering, Refused, parse};
}

/// The most a board's pool holds (`rhtn_client::board`).
pub use rhtn_client::board::POOL_BYTES;
/// The most a utility's result carries (`rhtn_client::utility`).
pub use rhtn_client::utility::RESULT_BYTES;

/// `N` random bytes from the provider the kernel runs on.
pub use rhtn_transport::tls::random_bytes;

/// SHA-256, the kernel's own.
#[must_use]
pub fn sha256(bytes: &[u8]) -> [u8; 32] {
    rhtn_codec::cose::sha256(bytes)
}

/// **The public transport key `seed` makes**: what a device introduces
/// itself by at a pairing. The keyhash a credential is built with plays no
/// part in its key, so none is named.
#[must_use]
pub fn transport_key_of(seed: &[u8; 32]) -> [u8; 32] {
    rhtn_transport::tls::Credential::from_seed(seed, [0u8; 32]).public()
}

/// **An identity's keyhash, from its key material**; none where the
/// material is no identity's.
#[must_use]
pub fn keyhash_of(material: &[u8]) -> Option<[u8; 32]> {
    rhtn_crypto::Identity::from_key_material(material).map(|i| i.keyhash)
}

/// **When `run` ends**: the close of its last window, in seconds; none
/// where a delegation of it does not read.
#[must_use]
pub fn run_ends(run: &[Vec<u8>]) -> Option<u64> {
    run.iter()
        .map(|d| {
            rhtn_crypto::verify::delegation_fields(d)
                .ok()
                .map(|d| d.not_after)
        })
        .collect::<Option<Vec<_>>>()?
        .into_iter()
        .max()
}
