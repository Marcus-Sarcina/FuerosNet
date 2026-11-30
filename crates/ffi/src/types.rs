//! What crosses the boundary.
//!
//! A generated binding carries records, enums and byte strings; it does not
//! carry Rust's lifetimes, traits or errors. The types here are the
//! translation, and the rule for each is that it loses nothing a shell
//! needs to render and adds nothing the library did not say.
//!
//! Every one of them is plain data with no borrow and no generic, because
//! that is what a generator can read whichever generator is chosen.

use rhtn_archive::Keyhash;
use rhtn_client::device::Prompt;
use rhtn_client::notice::{Notice, Role};
use rhtn_client::query::Verdict;

/// A keyhash as it crosses: its 32 bytes.
///
/// **No display form is fixed for one** by any document, so how a person
/// is shown a keyhash is the shell's, and the two shells must agree: the
/// same identity rendered two ways reads as two identities to the person
/// comparing them aloud.
pub type Id = Vec<u8>;

/// A keyhash as it crosses the boundary.
pub fn id_of(k: &Keyhash) -> Id {
    k.to_vec()
}

/// A keyhash from a shell, which is 32 bytes or nothing.
pub fn keyhash(id: &[u8]) -> Option<Keyhash> {
    id.try_into().ok()
}

/// What the capture asks the counterparty to do (design §7.5).
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum Ask {
    /// Turn your head left.
    TurnLeft,
    /// Turn your head right.
    TurnRight,
    /// Look up.
    LookUp,
    /// Look down.
    LookDown,
    /// Smile.
    Smile,
    /// Rest your face.
    Neutral,
    /// Blink.
    Blink,
    /// Come closer to the camera.
    Closer,
}

impl Ask {
    /// The ask the client's own prompt names.
    pub fn of(p: Prompt) -> Ask {
        match p {
            Prompt::TurnLeft => Ask::TurnLeft,
            Prompt::TurnRight => Ask::TurnRight,
            Prompt::LookUp => Ask::LookUp,
            Prompt::LookDown => Ask::LookDown,
            Prompt::Smile => Ask::Smile,
            Prompt::Neutral => Ask::Neutral,
            Prompt::Blink => Ask::Blink,
            Prompt::Closer => Ask::Closer,
        }
    }
}

/// A verifier's answer about a subject (`wire-format.md` §5.5).
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum Answer {
    /// The verifier recognises the subject.
    Match,
    /// It does not.
    NoMatch,
    /// Comparison was attempted and settled nothing.
    Inconclusive,
    /// It holds nothing to compare against. **Silence counts for neither
    /// side** (design §7.4.3).
    Unavailable,
}

impl Answer {
    /// The answer the client's own verdict names.
    pub fn of(v: Verdict) -> Answer {
        match v {
            Verdict::Match => Answer::Match,
            Verdict::NoMatch => Answer::NoMatch,
            Verdict::Inconclusive => Answer::Inconclusive,
            Verdict::Unavailable => Answer::Unavailable,
        }
    }
}

/// What the person is told, as a closed set.
///
/// **A shell that meets a notice it does not know must still show
/// something**, so the set is versioned rather than open: a new one is a
/// new variant here and a shell that has not been rebuilt renders
/// [`Told::Unknown`] with its text rather than nothing (design §19.6).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum Told {
    /// What the record will contain and who can read it, at capture.
    RecordDisclosure {
        /// Which role the reader holds in the ceremony.
        role: String,
    },
    /// A query about this subject arrived.
    QuerySurfaced {
        /// The verifier that was asked.
        verifier: Id,
    },
    /// A requester exceeded its allowance and gets no grant.
    ProbingRefused {
        /// Who asked too often.
        requester: Id,
    },
    /// This party's nominees are absent from or outnumbered in a proposal.
    NomineesOutnumbered {
        /// How many witnesses this party nominated.
        mine: u32,
        /// How many the counterparty did.
        theirs: u32,
    },
    /// The selector recognises nobody in the counterparty's pool.
    NoCandidateRecognised,
    /// A catalog entry declares a practice this client does not know.
    UnrecognisedDeclaration {
        /// The resource whose entry declares it.
        resource: Id,
        /// The value this client does not know.
        value: u64,
    },
    /// Payload arrived that could not be attributed to the sender named.
    PayloadUnattributable {
        /// Who it claimed to be from.
        from: Id,
    },
    /// A notice this build of the shell does not know, described.
    Unknown {
        /// The notice in words, for a shell to show as it is.
        described: String,
    },
}

impl Told {
    /// The notice as a shell reads it; one this build does not know becomes
    /// [`Told::Unknown`] with its text.
    pub fn of(n: &Notice) -> Told {
        match n {
            Notice::RecordDisclosure { role } => Told::RecordDisclosure {
                role: match role {
                    Role::Participant => "participant".into(),
                },
            },
            Notice::QuerySurfaced { verifier } => Told::QuerySurfaced {
                verifier: id_of(verifier),
            },
            Notice::ProbingRefused { requester } => Told::ProbingRefused {
                requester: id_of(requester),
            },
            Notice::NomineesOutnumbered { mine, theirs } => Told::NomineesOutnumbered {
                mine: *mine as u32,
                theirs: *theirs as u32,
            },
            Notice::NoCandidateRecognised => Told::NoCandidateRecognised,
            Notice::UnrecognisedDeclaration { resource, value } => Told::UnrecognisedDeclaration {
                resource: id_of(resource),
                value: *value,
            },
            Notice::PayloadUnattributable { from } => {
                Told::PayloadUnattributable { from: id_of(from) }
            }
        }
    }
}

/// Machine-readable classification of a [`Refused`] error so shells
/// (Android, Desktop, and future iOS) can branch cleanly on failure classes
/// without parsing human-facing sentences.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum RefusedKind {
    /// Caller supplied malformed or out-of-range input.
    InvalidInput,
    /// Named identity, contact, record, or resource was not found.
    NotFound,
    /// Operation requires a signing seed, delegation, or operator authority
    /// this device or identity does not hold.
    Unauthorised,
    /// A ceremony, pairing, or exclusive operation is already in flight.
    Busy,
    /// Network, QUIC, or SSH transport did not complete.
    Transport,
    /// Remote SSH host presented a key differing from the pinned fingerprint.
    HostKeyChanged,
    /// Refused by protocol policy, bounds, or relocation/trust rules.
    Policy,
    /// Local persistence or custody storage failed.
    Storage,
    /// Wire/cryptographic verification or protocol invariant failed.
    Protocol,
    /// Capability or operation is unsupported on this device or mode.
    Unsupported,
    /// Unclassified refusal; display `reason` to the user.
    Other,
}

/// Why something could not be done, as a value.
///
/// **Every one of these is something the person is owed an explanation
/// for**, so none of them crosses as a bare failure: both a typed
/// [`RefusedKind`] and the human-facing `reason` are carried so the shell
/// can branch on the kind and decide how to display the reason.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Error)]
pub enum Refused {
    /// The refusal variant carrying its structured [`RefusedKind`] and
    /// human-facing `reason`.
    Reason {
        /// Machine-readable refusal class.
        kind: RefusedKind,
        /// The reason, in words a screen can show.
        reason: String,
    },
}

impl Refused {
    /// A refusal with an explicit [`RefusedKind`] and `reason`.
    pub fn of(kind: RefusedKind, reason: impl Into<String>) -> Refused {
        Refused::Reason {
            kind,
            reason: reason.into(),
        }
    }

    /// A refusal carrying `reason`, classified heuristically when callers do
    /// not specify an explicit [`RefusedKind`].
    pub fn new(reason: impl Into<String>) -> Refused {
        let reason = reason.into();
        let kind = classify(&reason);
        Refused::Reason { kind, reason }
    }

    /// The structured refusal class.
    pub fn kind(&self) -> RefusedKind {
        match self {
            Refused::Reason { kind, .. } => *kind,
        }
    }

    /// The reason, in words a screen can show.
    pub fn reason(&self) -> &str {
        match self {
            Refused::Reason { reason, .. } => reason,
        }
    }
}

fn classify(reason: &str) -> RefusedKind {
    let low = reason.to_ascii_lowercase();
    if low.contains("host key") || low.contains("host changed") || low.contains("pinned") {
        RefusedKind::HostKeyChanged
    } else if low.contains("no seed")
        || low.contains("delegated")
        || low.contains("unauthorised")
        || low.contains("unauthorized")
        || low.contains("not allowed")
    {
        RefusedKind::Unauthorised
    } else if low.contains("not found") || low.contains("no such") || low.contains("unknown ") {
        RefusedKind::NotFound
    } else if low.contains("already in") || low.contains("busy") || low.contains("in progress") {
        RefusedKind::Busy
    } else if low.contains("32 bytes")
        || low.contains("64 hex")
        || low.contains("invalid")
        || low.contains("empty")
        || low.contains("must be")
    {
        RefusedKind::InvalidInput
    } else if low.contains("timed out")
        || low.contains("unreachable")
        || low.contains("connect")
        || low.contains("ssh")
        || low.contains("socket")
        || low.contains("attached")
    {
        RefusedKind::Transport
    } else if low.contains("storage") || low.contains("custody") || low.contains("disk") {
        RefusedKind::Storage
    } else if low.contains("relocation") || low.contains("policy") || low.contains("refused") {
        RefusedKind::Policy
    } else if low.contains("unsupported") || low.contains("no such utility") {
        RefusedKind::Unsupported
    } else {
        RefusedKind::Other
    }
}

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.reason())
    }
}

impl std::error::Error for Refused {}

// --------------------------------------------------- the payload's kinds

/// What a message on the end-to-end channel is (design §14.2.4.6).  A
/// shell sends and reads the first of these; the rest are the client's own
/// traffic and the adaptors answer them without the shell seeing them.
pub const KIND_APPLICATION: u64 = rhtn_client::payload::KIND_APPLICATION;
/// A subject releasing a capture key, which the adaptors answer without
/// the shell seeing it.
pub const KIND_KEY_GRANT: u64 = rhtn_client::payload::KIND_KEY_GRANT;
/// A verifier's response arriving after finalization, likewise.
pub const KIND_LATE_RESPONSE: u64 = rhtn_client::payload::KIND_LATE_RESPONSE;

/// The payload kind a shell's own traffic carries, for a binding that
/// cannot read a constant.
#[uniffi::export]
pub fn kind_application() -> u64 {
    KIND_APPLICATION
}
