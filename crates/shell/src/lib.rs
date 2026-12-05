//! **What every shell computes before it draws, once** [author,
//! 2026-11-29].
//!
//! A shell is a platform: its views, its storage handles, its camera, its
//! web view. What it works out before it draws — whether a thing blocks a
//! page, what a question says, which fields a form has — is the same on
//! every platform, and was written once in Kotlin and once in the
//! desktop's Rust, held together by comments and by each side's own tests.
//! It is here instead, with its tests, and each shell calls it.
//!
//! **The reason is the third shell** [author, 2026-11-29]: an iOS client is
//! built from a release-ready Android one with every design decision
//! frozen, so that the work is the difference between platforms and makes
//! no decision for the project. A rule or a sentence that lived in a shell
//! would have to be written again there, and could be written differently.
//!
//! **Three layers, and what each may hold.** `rhtn-model` holds the nouns
//! and no behaviour. The kernel computes them and holds every session and
//! every key. This crate reads nouns and returns what a screen shows or
//! asks: it has **no state, no clock, no storage and no network**, so
//! every function is a value of its arguments and a test holds it as it
//! is. English lives here and nowhere below.
//!
//! Under the `ffi` feature each function derives its binding, so the
//! Kotlin a shell calls is generated from these definitions
//! (`uniffi.rhtn_shell`).

#![forbid(unsafe_code)]
#![warn(missing_docs)]

#[cfg(feature = "ffi")]
uniffi::setup_scaffolding!();

pub mod acts;
pub mod frame;
pub mod offering;
pub mod phrase;
pub mod relocate;
pub mod rich;
pub mod scan;
pub mod sizing;
pub mod store;
