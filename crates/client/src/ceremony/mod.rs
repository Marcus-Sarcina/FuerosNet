//! The presence ceremony as a client runs it (design §7.1, §7.5.2,
//! §8.1.2; `light-client-requirements.md` §1): each party's decisions,
//! taken against what that party holds and sees, and the messages the
//! ceremony's direct channel carries between them.  Those messages are
//! carried by no wire object (§8.1.2's rule), so here they are values; an
//! in-process [`Harness`] moves them and records every path they take.

use crate::backup;
use crate::device::{Device, Held, Hold, Tick};
use crate::diag::id8;
use crate::horizon::{Askable, Horizon, Reach, Upstream};
use crate::keys::{capture_key, pre_commitment};
use crate::notice::{Notice, Role};
use crate::payload::{self, PayloadError, PayloadState};
use crate::query::{KeyGrant, QueryRequest, Response, Verdict, VerificationQuery};
use crate::record::{
    self, DisclosureSet, Proposal, Refusal, disclosure_root, disclosures, participant_check,
    sort_responses, witness_check,
};
use crate::rotation::Rotation;
use crate::selection::{self, Acquaintance, SelectionBasis, attempt, required};
use crate::store::{Capture, ClientStore, OwnCapture, SealParams, SealedCapture, seal};
use crate::subject::{SubjectConfig, SubjectState};
use crate::utility;
use crate::verifier::{GrantOutcome, QueryOutcome, VerifierConfig, VerifierState, Verifying};
use crate::{Keyhash, Txid};
use rhtn_archive::chain::Archive;
use rhtn_archive::record::Record;
use rhtn_archive::tx::{
    Adoption, Evidence, Locator, Seqno, TYPE_ADOPTION, TYPE_DEPARTURE, TYPE_PRESENCE, Witness,
    adoption_body, departure_body, envelope, envelope_from_entries, recovery_block,
    recovery_response_with_consent,
};
use rhtn_codec::cose::aad;
use rhtn_crypto::verify;
use rhtn_crypto::{Identity, SigningIdentity};
use std::collections::{BTreeMap, BTreeSet};
use zeroize::Zeroizing;

/// A client's own numbers for the ceremony.
#[derive(Clone)]
pub struct Config {
    /// How far a claimed `started_at` may sit from this clock, in seconds
    /// (`light-client-requirements.md` §1.2: the witness's to set).
    pub clock_tolerance_s: u64,
    /// **The window a witness will not sign inside**, in seconds, measured
    /// from its own receipt of the request (design §7.1 item 9;
    /// `light-client-requirements.md` §1.2).  Four minutes is the design's
    /// figure and the default a releasable build carries; **the field-test
    /// flavour relaxes it to thirty seconds** [author, 2026-10-21], which
    /// is what CER-026 anticipates when it says a build that relaxes this
    /// is a build whose runs say nothing about that row.
    ///
    /// **Zero turns the wait off**, the idiom [`crate::device::Continuity`]
    /// already uses for its own window: the in-process harness drives whole
    /// ceremonies against a real clock and would otherwise wait out every
    /// one of them.
    pub witness_window_s: u64,
    /// The retention this client declares, in years (design §7.5.1).
    pub retention_years: u64,
    /// The template version this client captures and compares under.
    pub template_version: u64,
    /// The guided capture's figures.
    pub capture: crate::device::CaptureParams,
    /// How what it keeps at rest is sealed.
    pub seal: SealParams,
    /// The window a capture is held across (design §7.5).  The floor is
    /// inactive by default [author, 2026-10-18].
    pub continuity: crate::device::Continuity,
    /// Its numbers as a subject.
    pub subject: SubjectConfig,
    /// Its numbers as a verifier.
    pub verifier: VerifierConfig,
    /// The trust policy this client computes standing with: the reference
    /// metric unless something substitutes one (design §16.1).  **Nothing
    /// the client stores or sends consults it** (design §16.4), so a
    /// client running a substitute produces the same wire traffic.
    pub policy: std::sync::Arc<dyn rhtn_policy::Policy<Keyhash>>,
    /// How many contacts this client keeps before pruning toward what
    /// still resolves (`light-client-requirements.md` §4.3).
    pub contacts_limit: usize,
    /// How long a query or a grant waits for its verifier's answer
    /// before the person is asked whether to go on without it.  At half
    /// of this with nothing back, it goes again on a fresh session: a
    /// verifier that lost its sessions (a process that ended before it
    /// wrote) refuses everything sent on the old one and has no session
    /// to say so on, and only the sender can open another.
    pub query_patience_s: u64,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            contacts_limit: 4096,
            query_patience_s: 60,
            clock_tolerance_s: 300,
            // the design's four minutes, relaxed for a bench that runs
            // ceremonies back to back [author, 2026-10-21]
            witness_window_s: if cfg!(feature = "fieldtest") { 30 } else { 240 },
            retention_years: 2,
            template_version: 1,
            capture: Default::default(),
            seal: SealParams::default(),
            continuity: crate::device::Continuity::default(),
            subject: SubjectConfig::default(),
            verifier: VerifierConfig::default(),
            policy: std::sync::Arc::new(rhtn_policy::ReferenceMetric::default()),
        }
    }
}

/// Why a ceremony stopped short of a record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Abort {
    /// The person declined to start.
    Declined,
    /// **A node is in no subnet until its operator chooses one**
    /// [author, 2026-11-21]: there is no subnet under this key yet, so a
    /// record placing an instance on its line would make the instance the
    /// node of whatever subnet the next adoption creates, unasked.
    Unassigned,
    /// No ceremony is under way with this counterparty.
    NotActive,
    /// A ceremony is under way but its id is not fixed yet: the
    /// counterparty's contribution has not been taken (§14.3.1), so
    /// nothing can be anchored to it or derived from it.
    NoCeremonyId,
    /// A carriage that would not open under the local session's key
    /// (`wire-format.md` §14.3.2).  Says only that the bytes came from
    /// somebody without the key: a peer whose shell does not encrypt, a
    /// tampered byte, or another ceremony's traffic.  **Not an anchor
    /// failure** — §14.3.1's checks run on the plaintext and are what say
    /// which ceremony a carriage claimed.
    Unsealable,
    /// The counterparty's claimed start is far from this clock.
    ClockFar,
    /// A bearer-carried message echoes a contribution this device did not
    /// read off the counterparty's screen (`wire-format.md` §14.3.1): the
    /// bearer disagrees with the screen, and the ceremony stops.
    ContributionMismatch,
    /// The counterparty's ceremony-id is not the one this device computed
    /// (§14.3.1): where a man in the middle shows.
    CeremonyIdMismatch,
    /// A §14.3 object did not decode, or decoded as the wrong kind.
    Malformed(String),
    /// The engine produced a template of the wrong length.
    TemplateLength,
    /// This party could not hold its counterparty across the window
    /// (design §7.5): the meeting ends, since a party that lost the face
    /// it was holding has nothing to attest.
    LostHold(crate::device::Lost),
    /// A party refused to sign.
    Refused(Refusal),
    /// The proposed root is not the root of the agreed disclosure set.
    RootMismatch,
    /// The body does not carry this signer's own back-pointers.
    BackPointers,
    /// The record did not parse or append.
    Record(String),
    /// The recovering subject holds no prior key to rotate from.
    NoPriorKey,
    /// This device holds no seed: the act belongs to the ceremony device
    /// (design §23.3).
    NoSeed,
    /// The bundle payload names another subject, or the signed bundle is
    /// not over this device's current material.
    NotMine(&'static str),
    /// This client's archive shows no relationship with that patron, so
    /// there is nothing for it to leave.
    NoRelationship(Keyhash),
    /// The relationship's counter is at its maximum, so a departure
    /// cannot advance it within this series (`wire-format.md` §2.3).
    CounterExhausted,
    /// The verifier never met the prior key, or does not recognise the
    /// person; or the subject gathered no recognition.
    NotRecognised,
    /// The patron's check of the evidence against the adoption's own
    /// fields failed, or it holds no position to adopt under.
    PatronRefused(String),
    /// **The party being adopted refused the body it was shown**, with
    /// the reason: an adoption of somebody else, evidence that is not a
    /// meeting of these two, a position that is not the patron's to
    /// issue, a series this key has occupied, or back-pointers that are
    /// not this archive's.  Not a protocol failure and not a fault of the
    /// patron's necessarily — the reason is what the person is shown.
    NodeRefused(String),
    /// No code has been read yet, so the counterparty is not known: the
    /// step needs the first QR (`wire-format.md` §14.3.1).
    NoCounterparty,
    /// The counterparty's intent claims the same side as this device's
    /// own, both having begun or neither (`wire-format.md` §14.3.2): with
    /// two proposers or none the conversation cannot run, so the intent is
    /// refused where it is read.
    InitiatorClaim,
    /// The intent's locator is not the sender's own, or does not verify
    /// under the key pinned for them from the screen (`wire-format.md`
    /// §14.3.2): refused where it is read, before anything of the intent
    /// is kept.
    Locator(String),
    /// The conversation's next step waits on something that has not
    /// arrived (`wire-format.md` §7.10.1): what, in words.
    Waiting(&'static str),
    /// Proposing is the initiator's; this side is shown the body.
    NotProposer,
    /// A message of the conversation could not be sent to the
    /// counterparty: the payload path's reason.
    Payload(String),
}

/// One archive fetch under way with a party: the nonce the next reply must
/// echo, the frontier it was asked for, the chronology owed from earlier
/// pages, and the page size.
#[derive(Debug, Clone)]
struct Fetch {
    nonce: [u8; 16],
    frontier: Vec<Txid>,
    bounds: BTreeMap<Txid, u64>,
    max: u64,
}

/// What a restore from the device's own storage found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Restored {
    /// How many records came back.
    pub records: usize,
    /// What the horizon did with the snapshot it found.
    pub horizon: crate::horizon::Woke,
}

/// What one party says to another on the direct channel, or to a verifier
/// on a request stream.  `Grant` and `Query` are the only two that travel
/// to a verifier; everything else stays between the participants and
/// their witnesses.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Msg {
    /// What each side commits to as the meeting opens.
    Intent(Intent),
    /// The capture key, wiped wherever a copy is dropped.
    CaptureKey(Zeroizing<[u8; 32]>),
    /// A query for the subject to consent to.
    ConsentRequest(VerificationQuery),
    /// The subject's consent to one.
    Consent {
        /// The query consented to.
        query_id: [u8; 32],
        /// The signed consent over it.
        consent: Vec<u8>,
    },
    /// A `KeyGrant`, subject to verifier.
    Grant(Vec<u8>),
    /// A type-4 request body, querier to verifier.
    Query(Vec<u8>),
    /// A signed response, verifier to querier.
    Response(Vec<u8>),
    /// The same bytes, verifier to subject.
    ResponseCopy(Vec<u8>),
    /// The responses one party gathered, handed to the proposer.
    Responses(Vec<Vec<u8>>),
    /// What a nominee is asked to witness.
    WitnessRequest(WitnessRequest),
    /// Its answer: the flags it will sign under, or a decline.
    WitnessAnswer(Option<u64>),
    /// One signer's back-pointers for the body.
    BackPointers(Vec<Txid>),
    /// The body every signer reviews, with its disclosure set.
    Proposal(Box<Proposed>),
    /// A signer's envelope entries over the body, or its refusal.
    Signed(Result<Vec<u8>, Refusal>),
    /// The finalised envelope, proposer to every signer.
    Record(Vec<u8>),
    /// A nomination to one of this side's own contacts, with the intent
    /// (`wire-format.md` §7.10.2, kind 20) [author, 2026-10-19].
    Engagement(crate::conversation::Engagement),
    /// One event of the optical exchange's shape, to this side's own
    /// nominees as it happens (kind 21).
    Trace(crate::conversation::Trace),
    /// This side's nominees by locator, for the counterparty's prune
    /// (kind 22).
    WitnessSet(Vec<Vec<u8>>),
    /// Of the counterparty's set, the kept (kind 23).
    WitnessKeep(Vec<Keyhash>),
    /// A nominee of this side's that did not survive the prune (kind 24).
    Standdown([u8; 32]),
    /// The recovering subject names the prior key whose history it claims.
    ClaimPrior(Keyhash),
    /// A recovery verifier's signed response, hybrid, to the subject.
    RecoveryResponse(Vec<u8>),
    /// The assembled `Recovery` block and the old archive's head, to the
    /// patron.
    RecoveryProposal {
        /// The assembled `Recovery` block.
        block: Vec<u8>,
        /// The old archive's head, where the subject presents one.
        presented_head: Option<Txid>,
    },
    /// The adoption body the patron proposes.
    AdoptionBody(Vec<u8>),
    /// A sealed line, to whoever holds a locator for it.
    Seal(Vec<u8>),
    /// **Node keys wanted, for these recipients** (`wire-format.md` §7.8):
    /// the courier asks each one's node under a key minted for the
    /// connection, a batch where one node serves several, and hands each
    /// reply to [`Client::take_node_key_reply`].
    NodeKeyRequest(Vec<Keyhash>),
    /// A `CatalogQuery` (`wire-format.md` §6.4), to the serving node.
    CatalogQuery(Vec<u8>),
    /// A `CatalogPageRequest` (`wire-format.md` §6.9), to the node named:
    /// what this client holds a grant on there, the reply taken by
    /// [`Client::take_catalog_page`].
    CatalogPage {
        /// The node asked.
        node: Keyhash,
        /// The encoded request.
        bytes: Vec<u8>,
    },
    /// A `BoardPost` (`wire-format.md` §10.3), to the node named: a post
    /// this client wrote, on the session it holds there. No reply.
    BoardPost {
        /// The node serving this client in the post's subnet.
        node: Keyhash,
        /// The encoded frame body.
        bytes: Vec<u8>,
    },
    /// A `BoardRequest` (`wire-format.md` §10.3), to the node named: what
    /// this client missed there, the reply taken by
    /// [`Client::take_board_reply`].
    BoardAsk {
        /// The node asked.
        node: Keyhash,
        /// The encoded request.
        bytes: Vec<u8>,
    },
    /// A `ResourceRequest` (`wire-format.md` §11.1), to the node hosting
    /// the resource it names.
    ResourceRequest {
        /// The node asked, which hosts the resource.
        node: Keyhash,
        /// The request's bytes.
        bytes: Vec<u8>,
    },
    /// This client's own signed `Profile` (`wire-format.md` §7.11), to
    /// the serving node.
    PublishProfile(Vec<u8>),
    /// **One row of this client's horizon, to the node serving it**
    /// (`wire-format.md` §7.12): a member it issued an adoption for, with
    /// the material that lets the node recognise it. Carries no signature;
    /// the node bounds it by where this client sits.
    AssertHorizon {
        /// The encoded `HorizonAssertion`.
        bytes: Vec<u8>,
        /// Its nonce, which the reply echoes.
        nonce: [u8; 16],
    },
    /// A `ProfileRequest` (`wire-format.md` §7.11), to where the
    /// subject's locator leads.
    ProfileRequest(Vec<u8>),
    /// **`[kind, bytes]` on the direct path to `to`** (`wire-format.md`
    /// §7.10.1): the transport is end to end between the two, so nothing
    /// is sealed on it. Where the path fails the courier hands it back to
    /// [`Client::reseal`], which seals it for the recipient's node.
    Payload {
        /// The recipient.
        to: Keyhash,
        /// `[kind, bytes]`, as [`payload::wrap`] made it.
        bytes: Vec<u8>,
    },
    /// **A sealed message for the recipient's node** (`wire-format.md`
    /// §7.10), submitted under a key minted for the connection. `plain` is
    /// what was sealed, so a refusal for a stale node key is met by
    /// [`Client::reseal`] after the newest is fetched.
    Sealed {
        /// The recipient.
        to: Keyhash,
        /// The `Sealed`, encoded.
        sealed: Vec<u8>,
        /// `[kind, bytes]`, as sealed.
        plain: Vec<u8>,
    },
    /// **A conversation step for the co-present counterparty**, sealed
    /// under the local session (`wire-format.md` §14.3.2) and carried by
    /// the bearer (design §7.1).
    ///
    /// No node takes part in this and none is asked to: the counterparty
    /// is co-present by definition, so its leg of kinds 9 to 18 crosses
    /// the local interface while a witness's leg goes over the end-to-end
    /// path [author, 2026-10-05]. **This is what makes a formation
    /// ceremony work with no node reachable**, which design §6.4's escape
    /// from a false social universe depends on, by the formation path of
    /// design §13.2.
    Carriage(Vec<u8>),
}

/// One turn of the capture's hold, as [`Client::capture_tick`] reports it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CaptureTurn {
    /// Whether the window has elapsed and the seal may be taken.
    pub done: bool,
    /// When the next turn is due, in milliseconds; zero once done.
    pub next_ms: u64,
    /// The frames retained so far.
    pub frames: u64,
    /// Whether a template is in hand, so the queries can go.
    pub template_ready: bool,
    /// Whether this turn's frame held a face.
    pub face: bool,
    /// How long a face has been absent in all, in milliseconds.
    pub away_ms: u64,
}

/// What the proposer shows every signer: the proposal, the disclosure set
/// its root commits to, and the back-pointers each signer supplied.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Proposed {
    /// The body as every signer will sign it.
    pub proposal: Proposal,
    /// The disclosure set its root commits to.
    pub set: DisclosureSet,
    /// The back-pointers each signer supplied, in signer order.
    pub back: Vec<Vec<Txid>>,
}

impl Msg {
    /// The bytes a message carries, for a path check.
    pub fn payload(&self) -> Vec<u8> {
        match self {
            Msg::CaptureKey(k) => k.to_vec(),
            Msg::Grant(b)
            | Msg::Query(b)
            | Msg::Response(b)
            | Msg::ResponseCopy(b)
            | Msg::Record(b)
            | Msg::RecoveryResponse(b)
            | Msg::AdoptionBody(b)
            | Msg::Seal(b)
            | Msg::PublishProfile(b)
            | Msg::ProfileRequest(b) => b.clone(),
            Msg::Payload { bytes, .. }
            | Msg::Sealed { sealed: bytes, .. }
            | Msg::ResourceRequest { bytes, .. }
            | Msg::CatalogPage { bytes, .. }
            | Msg::BoardPost { bytes, .. }
            | Msg::BoardAsk { bytes, .. } => bytes.clone(),
            Msg::NodeKeyRequest(v) => v.concat(),
            Msg::RecoveryProposal { block, .. } => block.clone(),
            Msg::Consent { consent, .. } => consent.clone(),
            Msg::Responses(v) => v.concat(),
            Msg::Signed(Ok(e)) => e.clone(),
            _ => format!("{self:?}").into_bytes(),
        }
    }
}

/// What a participant announces (design §7.1 step 1): its contribution to
/// the pre-commitment, the witnesses it nominates from the counterparty's
/// neighbourhood, the bundle of its prior records for the counterparty's
/// selection, its clock, and its declared retention.
/// **`Debug` redacts the contribution** (the impl below): since 2026-10-05
/// the two contributions key the local session (`wire-format.md` §14.3.2),
/// so one of them in a log line is half of a key that a party who read the
/// other screen completes [reviewer, 2026-10-06].
#[derive(Clone, PartialEq, Eq)]
pub struct Intent {
    /// This party's contribution to the pre-commitment.
    pub contribution: [u8; 16],
    /// Its bundle: introductions to the prior counterparties it names,
    /// each with the most recent locator it holds for them
    /// (`wire-format.md` §2.3, §5.4), for the counterparty's selection.
    pub bundle: Vec<Vec<u8>>,
    /// Its clock, in milliseconds since the epoch.
    pub started_at: u64,
    /// The retention it declares, in years.
    pub retention_years: u64,
    /// Whether this side initiated.
    pub initiator: bool,
    /// Its own `SignedLocator`, the most recent it has signed.
    pub locator: Vec<u8>,
    /// Its own `EncryptionKey` (`wire-format.md` §2.5), so the
    /// counterparty can write to it afterwards with no fetch.
    pub encryption_key: Vec<u8>,
    /// The number this device reports for itself, where the shell read one
    /// ([`Client::declare_number`]).
    pub number: Option<String>,
    /// The node serving the subnet the meeting's adoption is into, this
    /// identity's own or its patron's with that patron's adoption of it
    /// and material, where the shell declared one
    /// ([`Client::declare_node`]).
    pub node: Option<crate::local::CarriedNode>,
}

impl std::fmt::Debug for Intent {
    /// Everything but the contribution, which is key material: the field is
    /// named and its value is not, so a log line still says an intent was
    /// here [reviewer, 2026-10-06].
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Intent")
            .field("contribution", &"<redacted>")
            .field("bundle", &self.bundle.len())
            .field("started_at", &self.started_at)
            .field("retention_years", &self.retention_years)
            .field("initiator", &self.initiator)
            // the counterparty's number is not a log's business, and
            // neither is this device's
            .field("number", &self.number.is_some())
            .field("node", &self.node.is_some())
            .finish()
    }
}

/// What a nominee is told when asked to witness (design §7.1 step 8).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WitnessRequest {
    /// The ceremony being witnessed.
    pub ceremony_id: [u8; 32],
    /// The two parties, in body order.
    pub participants: [Keyhash; 2],
    /// The claimed start, which a witness checks its own clock against.
    pub started_at: u64,
    /// The engagement handle this request closes (`wire-format.md`
    /// §7.10.2 field 5) [author, 2026-10-19]: minted by the nominating
    /// side at `begin`, one per ceremony attempt, so what the witness
    /// watched under it binds to the record it may later sign.
    pub handle: [u8; 32],
    /// Both participants' introductions (`wire-format.md` §7.10.2 field
    /// 6), in `participants`' order [author, 2026-11-15]: a witness holds
    /// a locator for the side that nominated it and nothing of the
    /// other's, and answers both.
    pub introductions: [Vec<u8>; 2],
}

/// What a patron is proposing, beside who and into which subnet.
///
/// Grouped because the four move together: the evidence the binding rests
/// on, the series of the relationship line it opens, the head a recovering
/// subject presented, and the key material an adoption of a party the
/// patron is introducing carries.
pub struct Adopting {
    /// The evidence the binding rests on.
    pub evidence: Evidence,
    /// The series of the relationship line it opens.
    pub series: u32,
    /// The head a recovering subject presented, where one did.
    pub presented_head: Option<Txid>,
    /// The key material of a party the patron is introducing, where the
    /// adoption carries it.
    pub key_material: Option<Vec<u8>>,
    /// The scope the node brings under the patron, where it brings one
    /// (`wire-format.md` §4.1 field 10): the node's own claim, copied.
    pub carrying: Option<Txid>,
}

/// The state of the one ceremony this client is a participant in.
pub(crate) struct Active {
    /// Who is in front of me: fixed by the first QR read, which carries
    /// their key material (`wire-format.md` §14.3.1; design §12.3's first
    /// contact), or given at `begin` where a prior code already named them.
    pub(crate) counterparty: Option<Keyhash>,
    pub(crate) initiator: bool,
    pub(crate) started_at: u64,
    /// The device's clock when `begin` ran, for the durations the
    /// diagnostic events carry.
    began_ms: u64,
    contribution: [u8; 16],
    /// The counterparty's, as this device read it **off their screen**
    /// (`wire-format.md` §14.3.1).  Everything the bearer then carries is
    /// checked against it, which is the whole of what the anchor buys.
    their_contribution: Option<[u8; 16]>,
    ceremony_id: Option<[u8; 32]>,
    /// The engagement handle (`wire-format.md` §7.10.2) this side minted
    /// at `begin`: one per ceremony attempt, carried by every message of
    /// the opening and closed by the witness request's field 5.
    pub(crate) handle: [u8; 32],
    /// The nominees this side's engagement (kind 20) has reached.  A
    /// nominee whose binding is not held yet stays pending and is
    /// engaged by the next call, availability being discovered after
    /// selecting (`light-client-requirements.md` §1.1); one still
    /// unreached when the set crosses was unavailable, and is not
    /// offered to the prune [author, 2026-10-19].
    pub(crate) engaged_to: BTreeSet<Keyhash>,
    /// Whether this kernel has tried to engage at all.  Where a caller
    /// carries the engagements itself — the terminal participant hands
    /// them over as lines — the kernel has discovered nothing about
    /// availability and the caller's nominee list stands [author,
    /// 2026-10-19].
    pub(crate) engage_attempted: bool,
    /// Whether this side's set (kind 22) has crossed to the counterparty:
    /// once, when the ceremony-id fixed.
    pub(crate) set_sent: bool,
    /// The counterparty's keep of this side's set (kind 23): this side's
    /// survivors, once the prune has answered.  `None` until it does.
    pub(crate) my_survivors: Option<BTreeSet<Keyhash>>,
    /// What this side kept of the counterparty's set (kind 23): their
    /// survivors.  `None` until their set arrived and was pruned.
    pub(crate) their_survivors: Option<Vec<Keyhash>>,
    pub(crate) my_nominees: BTreeSet<Keyhash>,
    pub(crate) their_nominees: Vec<Keyhash>,
    their_bundle: Vec<Vec<u8>>,
    their_retention: u64,
    /// The node the counterparty's intent carried, where it carried one:
    /// kept with the finished meeting's result.
    their_node: Option<crate::local::CarriedNode>,
    sealed: Option<SealedCapture>,
    /// The hold the capture runs as, from [`Client::capture_begin`] until
    /// [`Client::capture_seal`] takes it (design §7.1 item 5).
    hold: Option<Hold>,
    /// Whether the hold's window has elapsed: what the seal waits on.
    hold_done: bool,
    /// The template of the counterparty, in memory for the queries and
    /// gone with the ceremony.
    template: Option<Vec<u8>>,
    image_count: u64,
    pub(crate) issued: BTreeSet<[u8; 32]>,
    pub(crate) responses: Vec<Vec<u8>>,
    /// The conversation on the end-to-end path (`crate::sequence`): what
    /// this side put out and what came back.
    pub(crate) conversation: crate::sequence::Conversation,
}

impl Drop for Active {
    /// **The ceremony's key material goes with the ceremony**
    /// [reviewer, 2026-10-06]. The two contributions key the local session
    /// (`wire-format.md` §14.3.2) and the template is a likeness; neither
    /// has a use once this ceremony is over, and §14.3.2 gives the session
    /// key exactly the ceremony's lifetime. Dropping `Active` is every way
    /// one ends: finished, stopped, abandoned, or replaced by the next.
    ///
    /// **No capture seed is here to wipe** [author, 2026-10-17]: the
    /// capture key derives from the identity root (design §7.5.2.6), so
    /// what this ceremony held was never a secret of its own.
    fn drop(&mut self) {
        use zeroize::Zeroize;
        self.contribution.zeroize();
        if let Some(theirs) = self.their_contribution.as_mut() {
            theirs.zeroize();
        }
        if let Some(t) = self.template.as_mut() {
            t.zeroize();
        }
    }
}

impl Active {
    /// The counterparty, once a code has named them.
    pub(crate) fn peer(&self) -> Result<Keyhash, Abort> {
        self.counterparty.ok_or(Abort::NoCounterparty)
    }
}

/// **What this key is in one subnet**, as a crown is drawn from
/// (`Robot/light-client-screens.md`, the crowns).
///
/// **Three facts, each off a local record** [author, 2026-10-28]. Which
/// of them a crown shows is the shell's precedence, not this type's:
/// they overlap, and only the highest is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SubnetRank {
    /// The subnet (design §13.8).
    pub subnet: Txid,
    /// Whether this key is the patron in the subnet's anchoring record,
    /// which is what makes it the root.
    pub root: bool,
    /// Whether this key published an endpoint record on the line it
    /// holds here, which is what makes it an infra node in this subnet.
    pub operator: bool,
    /// How many subordinates it still holds here.
    pub subordinates: usize,
}

/// An ask a resource made and the person has not answered
/// (`crate::utility`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingAsk {
    /// The node that served the resource, which the answer goes through.
    pub node: Keyhash,
    /// The resource that asked, which the answer goes to and the claim
    /// is addressed to.
    pub resource: Keyhash,
    /// The ask.
    pub ask: utility::Ask,
    /// When it arrived, in milliseconds.
    pub at: u64,
}

/// **Where a resource's icon is asked for** (`light-client-requirements.md`
/// §8) [author, 2026-11-23, 2026-11-25]: the path the web's own browsers
/// try. **The node hosting the resource answers it**, from the file the
/// package's installation delivered, so asking reaches no resource and
/// runs nothing of one.
pub const ICON_PATH: &str = "/favicon.ico";

/// Counterparty, ceremony-id, expiry timestamp, and zeroized session key for
/// local bearer carriage sealing ([`Client::seal_local_frame`]).
pub(super) struct LocalSession {
    pub(super) peer: Keyhash,
    pub(super) cid: [u8; 32],
    pub(super) key: Zeroizing<[u8; 32]>,
    pub(super) expires_at: Option<u64>,
}

/// A participant client: its identity, archive and store, its two query
/// roles, whom it recognises, and the device it runs on.
pub struct Client {
    /// Whom this client is: the identity it speaks as on every device.
    pub public: Identity,
    /// The seed, on the devices its holder put it on and nowhere else
    /// (design §23.3).  A delegated device holds none, and every act the
    /// signing table gives the identity key is refused on it with
    /// [`Abort::NoSeed`].  Boxed: a signing identity carries its expanded
    /// post-quantum key inline, and a client is moved around a harness by
    /// value.
    signer: Option<Box<SigningIdentity>>,
    /// An operator's provider credential, opaque here
    /// (`light-client-requirements.md` §2): held for the backup and never
    /// written to the archive.
    pub provider_credential: Option<Vec<u8>>,
    /// The identities whose keys this client holds, for checking
    /// signatures.
    pub known: Vec<Identity>,
    /// Its own archive.
    pub archive: Archive,
    /// Its persisted state: sealed captures, own-capture rows, records,
    /// disclosures.
    pub store: ClientStore,
    /// A digest of the last backup each peer was handed, so a round that
    /// changed nothing deposits nothing.  This process's memory alone: a
    /// restart deposits once more, which is the cheaper error.
    deposited: BTreeMap<Keyhash, [u8; 32]>,
    /// **The number this device reports for itself**, as the shell read it
    /// off the handset [author, 2026-11-10]
    /// (`light-client-requirements.md` §1.5): carried beside the intent
    /// over the local bearer and nowhere else. **This process's memory
    /// alone and never written**: it is read again at each meeting, so a
    /// SIM that changed, or a platform that stops answering, changes what
    /// goes out without anything having to be forgotten.
    number: Option<String>,
    /// **The node serving the subnet the meeting's adoption is into**, as
    /// the shell declared it before the meeting and as it is carried
    /// [author, 2026-11-21; author, 2026-11-22]: beside the intent as the
    /// number is, and in this process's memory alone by the same
    /// reasoning. **The kernel carries what it was given** and decides
    /// nothing about who adopts whom: the shell, which knows the choices
    /// made, declares it and clears it.
    node: Option<crate::local::CarriedNode>,
    /// **The node the last meeting's counterparty carried**, and who
    /// carried it: kept from the record's finalization to the adoption
    /// that follows it, and replaced by the next meeting. Memory alone,
    /// and nothing until an adoption places this identity under the party
    /// that sent it.
    met_node: Option<(Keyhash, crate::local::CarriedNode)>,
    /// **The last finalised ceremony's local session** (counterparty,
    /// ceremony-id, session key, bounded 5-minute TTL), kept in memory after
    /// [`Client::finalize`] until expiry or the next [`Client::begin`] /
    /// [`Client::abandon`] so in-person post-ceremony Adoption and Peering
    /// frames can cross the local Bluetooth link sealed under the optical
    /// ceremony's session key without depending on direct UDP or a serving node.
    last_local: Option<LocalSession>,
    /// Nonces already opened on the current or just-finalised local session,
    /// preventing exact-frame replay over the open local bearer.
    local_seen_nonces: BTreeSet<[u8; 12]>,
    /// The node the last adoption's meeting invited this identity to
    /// serve from, held as an invitation, until the shell asks
    /// ([`Client::take_adoption_invited`]).
    adoption_invited: Option<Keyhash>,
    /// Rounds a peer has been greeted without a word back, and the count
    /// at which what was deposited with it is taken as lost and goes
    /// again: a peer restored from its phrase holds no deposit. Doubling,
    /// so a peer that is gone costs a deposit ever more rarely.
    peer_silence: BTreeMap<Keyhash, (u32, u32)>,
    /// Its state as a subject.
    pub subject: SubjectState,
    /// Its state as a verifier.
    pub verifier: VerifierState,
    /// Whom it recognises, by tier, which is what selection draws on.
    pub acquaintance: Acquaintance,
    /// Its own numbers.
    pub cfg: Config,
    /// The device it runs on.
    pub device: Device,
    /// Where this client sits, in each subnet it is in.
    ///
    /// **Absent an adoption it self-anchors**: `wire-format.md` §2.1 names
    /// the empty path the self-anchor case, and design Appendix A has a
    /// root name itself. That is a position like any other, which is what
    /// makes adopting somebody as a newly minted root ordinary rather than
    /// a case needing anything special [author, 2026-09-14].
    ///
    /// **One per subnet**, because a party adopted under two patrons is in
    /// two of them (`wire-format.md` §2.3's one series per patron
    /// relationship, §7.6's one record per line) and a subordinate's
    /// locator is its patron's path *in that subnet* with a nibble added.
    /// A single position could not say which tree an adoption was into.
    positions: BTreeMap<Txid, Locator>,
    /// The subnet under this client's own key where it is a root: its
    /// scope id there, the txid of its first adoption as a lone root
    /// (design §13.8); none while it has adopted nobody.
    root_subnet: Option<Txid>,
    /// This client's scope id in each subnet it has adopted somebody in,
    /// by subnet (design §13.8): the txid of its first adoption there.
    /// Latent while it sits under a patron, and the name its subtree goes
    /// by once it has departed.
    scopes: BTreeMap<Txid, Txid>,
    /// Whether the scope under this client's own key is carried under a
    /// patron now (`wire-format.md` §4.1 field 10): while it is, it is no
    /// subnet of its own.
    root_carried: bool,
    /// The catalog this client has browsed, and the sweep of its serving
    /// node that produced it (`wire-format.md` §6.4).
    ///
    /// **One node at a time**, because that is what a light client can
    /// ask: it holds one session, and the answer it gets is that node's
    /// portion — its own entries and those of the clients it serves
    /// (design §11.5), not a directory of anything wider.
    pub catalog: crate::catalog::View,
    /// **The boards this client keeps**, a pool a subnet
    /// (`light-client-requirements.md` §4.5).
    pub boards: crate::board::Boards,
    browsing: Option<(Keyhash, crate::catalog::Sweep)>,
    /// Archive fetches outstanding, by subject: the nonce sent and the
    /// head asked for.  One at a time per subject, which is what lets a
    /// reply be tied to a request (design §15).
    ///
    /// `(contact, subnet)` pairs and the wall second they were last asked for
    /// profiles since the last attach, preventing a `K × M` profile-request
    /// storm during replay while allowing retries after
    /// [`Client::PROFILE_RETRY_COOLDOWN_S`] once a newly adopted member
    /// publishes its profile.
    asked_profiles: BTreeMap<(Keyhash, Txid), u64>,
    fetching: BTreeMap<Keyhash, Fetch>,
    /// **When a node key a message waits on is asked for again**, by
    /// recipient: the second it is next due and the interval that led to
    /// it, which doubles after each ask (`Client::maintain`). Held in
    /// memory alone: a restart asks again from the first interval.
    key_retry: BTreeMap<Keyhash, (u64, u64)>,
    /// **The population the last attach swept, and when** (design
    /// §14.2.4.5): swept again by maintenance on the nodes' rotation
    /// schedule, so a refresh says a key changed and not that this client
    /// meant to write. Not kept across a restart, whose attach sweeps.
    swept: (Vec<Keyhash>, u64),
    /// As a recovering subject: the rotation from the prior key, holding
    /// that key until the lines are sealed.
    pub rotation: Option<Box<Rotation>>,
    /// **Asks resources have made of this client and the person has not
    /// yet answered** (`crate::utility`), by the number handed out with
    /// each: the resource and node to answer, and the ask.  In-flight
    /// state bound to a screen, bounded, and nothing of it outlives the
    /// process.
    pub asks: BTreeMap<u64, PendingAsk>,
    /// The number the next ask gets.
    pub asked: u64,
    /// **What each resource serves as its icon** (`light-client-requirements.md`
    /// §8) [author, 2026-11-23], by resource: a format tag of `wire-format.md`
    /// §7.11's profile image and the bytes, or none where it served none
    /// that is one. **Held in memory alone**, as nothing else a resource
    /// answers is kept: a restart asks again at the next sweep.
    pub icons: BTreeMap<Keyhash, Option<(u64, Vec<u8>)>>,
    /// **The device's application secret** (`crate::utility`): what every
    /// per-audience application key expands from.  Minted at first need,
    /// kept with the device's own state and never in the backup — a
    /// device restored from its phrase signs under a new key.
    pub application_secret: Option<Zeroizing<[u8; 32]>>,
    /// Records this client made and has not yet handed to its serving
    /// node.
    ///
    /// **A client cannot flood and does not try.** What it can do is give
    /// the one node it is attached to a transaction it signed; §10.1's
    /// forwarding rule does the rest. Kept here rather than returned from
    /// the call that made the record, because the call that made it is the
    /// ceremony's and the carrying is the adaptors', and the two happen on
    /// different sides of the boundary.
    pub(crate) outbox: Vec<Msg>,
    /// **Which nouns changed since a reader last asked** (`rhtn_model::Noun`;
    /// the sync of `Robot/implementation-plan.md` section 8): marked at the
    /// choke points below, drained by whoever keeps a copy in step.
    pub(crate) changed: std::collections::BTreeSet<rhtn_model::Noun>,
    /// As a recovering subject: the responses gathered at recovery
    /// meetings, verified, awaiting the block.
    pub recovery_responses: Vec<Vec<u8>>,
    /// Payload confidentiality: material, sessions and what waits.
    pub payload: PayloadState,
    /// What this client keeps of its own horizon (design §15.1.1): a copy
    /// of what its serving node propagated, kept so a patron that is not
    /// answering can be routed around.
    pub horizon: Horizon,
    pub(crate) active: Option<Active>,
    /// The ceremonies this client was asked to witness and accepted, by
    /// ceremony-id, at most [`crate::sequence::PENDING_WITNESS_REQUESTS`]
    /// of them.
    pub(crate) witnessing: BTreeMap<[u8; 32], crate::sequence::Witnessing>,
    /// The engagements this client holds as a nominee (kind 20), by
    /// handle: the opening it is watching before any request arrives
    /// [author, 2026-10-19].  Bounded as `witnessing` is.
    pub(crate) engaged: BTreeMap<[u8; 32], crate::sequence::Engaged>,
    /// The pairing with another device of this identity for a dataset
    /// hand-over (`wire-format.md` §14.3.3), while one is under way.
    pairing: Option<Pairing>,
    /// **The address each attachment was opened through**, as the session
    /// landed: the one socket a light client certainly has (`wire-format.md`
    /// §7.7.1), and so the one node it can always put a resolution to.
    /// This process's memory alone: a start attaches again and records it
    /// anew.
    attached_through: BTreeMap<Keyhash, Vec<String>>,
    /// **A placement a serving node handed whose patron's material is not
    /// held yet**, by that node (`wire-format.md` §8.2 field 7): checked
    /// when the material comes, and kept nowhere until it has been. This
    /// process's memory alone: the next attach is handed it again.
    placement_waiting: BTreeMap<Keyhash, Vec<u8>>,
}

/// The patron an adoption handed as a placement names (`wire-format.md`
/// §4.1 field 2), where it parses.
fn placing_patron(adoption: &[u8]) -> Option<Keyhash> {
    Record::parse(adoption).ok()?.field_hash(2)
}

/// Two devices of one identity paired for a dataset hand-over
/// (`wire-format.md` §14.3.3): this device's contribution as shown, and the
/// other's with its heads as read.  The contributions are half a key each
/// and are wiped when the pairing ends.
struct Pairing {
    mine: [u8; 16],
    theirs: Option<([u8; 16], Vec<Txid>)>,
}

/// A pairing with both contributions in: what the carriage is sealed under,
/// what binds it, and the other device's heads.
struct Paired {
    key: Zeroizing<[u8; 32]>,
    id: [u8; 32],
    heads: Vec<Txid>,
}

impl Drop for Pairing {
    fn drop(&mut self) {
        zeroize::Zeroize::zeroize(&mut self.mine);
        if let Some((t, _)) = &mut self.theirs {
            zeroize::Zeroize::zeroize(t);
        }
    }
}

/// What arrived on the end-to-end channel, delivered where it belongs
/// (design §14.2.4.6).
#[derive(Debug)]
pub enum Dispatched {
    /// Application payload, for whatever is above this client, with the
    /// kind it arrived under: 0 is application payload proper, and **any
    /// kind this client does not know is application payload to it**
    /// (`wire-format.md` §7.10.1), which the application can only place
    /// if it is told which [author, 2026-10-14].
    Application {
        /// The kind on the wire.
        kind: u64,
        /// The plaintext.
        bytes: Vec<u8>,
    },
    /// A `KeyGrant`, and what it came to at this verifier.
    Grant(GrantOutcome),
    /// A `LateResponse`: the record it attached to, or why it did not.
    Late(Result<Txid, String>),
    /// The peer's candidates for the direct path, for the transport to
    /// dial.
    Candidates(Vec<u8>),
    /// A verifier's copy of its response about me: the query it answered,
    /// or why the copy was refused.
    ResponseCopy(Result<[u8; 32], String>),
    /// A query put to this client as a verifier on the end-to-end path:
    /// its id, where the body decoded, and what it came to.  An answer
    /// waiting on a grant is answered when the grant lands, or expires.
    Query {
        /// The query's id, where the body decoded.
        query: Option<[u8; 32]>,
        /// What it came to.
        outcome: QueryOutcome,
    },
    /// A verifier's response to a query I issued: the query and the
    /// verdict, or why the response was refused.
    Response(Result<([u8; 32], Verdict), String>),
    /// An archive fetch this client answered from its own archive: how
    /// many records went back, and whether more remain.  The reply is in
    /// the outbox.
    Served {
        /// How many records went back.
        records: usize,
        /// Whether more remain to be fetched.
        more: bool,
    },
    /// A reply to a fetch this client made: the records it verified into
    /// its own store, or why it took none of them.
    Fetched(Result<usize, String>),
    /// A message of the ceremony's conversation (`wire-format.md` §7.10.1,
    /// kinds 9 to 18): what it came to, as a participant or a witness.
    /// What the step owes in answer is in the outbox.
    Conversation(crate::sequence::Conversed),
    /// A message between peers (design §6.3; kinds 26 to 29): what it
    /// came to, in words a screen can show.  What it owes in answer is in
    /// the outbox.
    Peer(String),
    /// A message of a transfer (`wire-format.md` §7.10.4; kinds 31 to
    /// 36): an ask held for this person, or the step an agreement already
    /// given takes — what it came to, in words.
    Transfer(String),
    /// **Application payload from a sender this client cannot attribute**
    /// [author, 2026-11-19]: no introduction held or carried for the
    /// keyhash it names, so its tag could not be checked. Shown under the
    /// alias it carries and marked unverified, never as the person, and
    /// not answered: the header indexes a thread and reaches nobody
    /// [author, 2026-11-20].
    Unverified {
        /// The keyhash the message names, unverified.
        sender: Keyhash,
        /// The alias it carries, display only.
        alias: String,
        /// The kind on the wire.
        kind: u64,
        /// The plaintext.
        bytes: Vec<u8>,
    },
}

/// What [`Client::reconcile_from_peer`] took.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Reconciled {
    /// Records appended to the archive.
    pub records: usize,
    /// Contacts inserted.
    pub contacts: usize,
    /// Everything else inserted: own-capture rows, late responses,
    /// disclosure sets, profiles, direct hints.
    pub other: usize,
    /// Records that did not verify or did not chain.
    pub refused: usize,
}

/// Insert what `theirs` has and `mine` lacks; how many.
fn insert_absent<K: Ord, V>(mine: &mut BTreeMap<K, V>, theirs: BTreeMap<K, V>) -> usize {
    let mut n = 0;
    for (k, v) in theirs {
        if let std::collections::btree_map::Entry::Vacant(e) = mine.entry(k) {
            e.insert(v);
            n += 1;
        }
    }
    n
}

/// The refusal a device holding no seed gives to an act of the identity
/// key.
const NO_SEED: &str = "this device holds no seed";

/// The shape of the dataset one device of an identity hands another
/// (design §23.3): `[version, owner, heads, contents, agreed]`, the last
/// `[* [node, [* address]]]`.
pub const DATASET_VERSION: u64 = 2;

/// **The agreements a dataset carries**: `[* [node, [* address]]]`, each
/// node a keyhash.  `None` where any does not read.
fn dataset_agreements(
    bytes: &[u8],
    item: &rhtn_codec::cbor::Item,
) -> Option<Vec<(Keyhash, Vec<String>)>> {
    use rhtn_codec::cbor::Item;
    let Item::Array(rows) = item else {
        return None;
    };
    rows.iter()
        .map(|row| {
            let Item::Array(pair) = row else { return None };
            let [Item::Bytes(n), Item::Array(addrs)] = pair.as_slice() else {
                return None;
            };
            let node: Keyhash = bytes[n.clone()].try_into().ok()?;
            let addresses = addrs
                .iter()
                .map(|a| match a {
                    Item::Text(t) => std::str::from_utf8(&bytes[t.clone()])
                        .ok()
                        .map(String::from),
                    _ => None,
                })
                .collect::<Option<Vec<String>>>()?;
            Some((node, addresses))
        })
        .collect()
}

/// A `Transfer` block as `wire-format.md` §4.1 field 9 carries it:
/// `{1: former, 2: COSE_Sign}`.
fn transfer_map(former: &Keyhash, block: &[u8]) -> Vec<u8> {
    use rhtn_codec::encode::{emit_bstr, emit_map_head, emit_uint};
    let mut out = Vec::new();
    emit_map_head(&mut out, 2);
    emit_uint(&mut out, 1);
    emit_bstr(&mut out, former);
    emit_uint(&mut out, 2);
    out.extend_from_slice(block);
    out
}

/// A `TransferGrant` (`wire-format.md` §7.10.4): `{1: node, 2: Transfer}`.
fn transfer_grant(node: &Keyhash, former: &Keyhash, block: &[u8]) -> Vec<u8> {
    use rhtn_codec::encode::{emit_bstr, emit_map_head, emit_uint};
    let mut out = Vec::new();
    emit_map_head(&mut out, 2);
    emit_uint(&mut out, 1);
    emit_bstr(&mut out, node);
    emit_uint(&mut out, 2);
    out.extend_from_slice(&transfer_map(former, block));
    out
}

fn hex8(k: &Keyhash) -> String {
    k[..4].iter().map(|b| format!("{b:02x}")).collect()
}

/// **The key a `Recovery` block says is being succeeded**
/// (`wire-format.md` §4.1 field 1), where the block reads as one.
///
/// **Read from the block rather than taken from a caller** (design §9.1):
/// the address a rotation reuses is the succeeded key's, so a composer
/// able to name that key could take an address belonging to somebody
/// else. The block is the party's own statement and is verified with the
/// rest of the body.
fn succeeded_key(block: &[u8]) -> Option<Keyhash> {
    use rhtn_codec::cbor::{Item, map_get, parse_all};
    let item = parse_all(block).ok()?;
    let Item::Map(m) = &item else { return None };
    match map_get(m, 1) {
        Some(Item::Bytes(r)) if r.len() == 32 => block[r.clone()].try_into().ok(),
        _ => None,
    }
}

/// An abort on its way out of a step: the step and the variant are the
/// event, and the abort is returned as it was, so `return Err(abort(..))`
/// reads as the `return Err(..)` it replaces.  Compiled out of a
/// releasable build with every other hook (`crate::diag`).
pub(crate) fn abort(step: &'static str, e: Abort) -> Abort {
    tracing::warn!(target: "cer", step, abort = %crate::diag::abort(&e), "cer.abort");
    e
}

/// An anchored carriage refused: which message, and why
/// (`ContributionMismatch`, `CeremonyIdMismatch` or `ClockFar`).
fn anchor_refused(which: &'static str, e: Abort) -> Abort {
    tracing::warn!(target: "cer", which, why = %crate::diag::abort(&e), "cer.anchor.refused");
    e
}

pub(crate) mod carriage;
mod core;
mod harness;
mod records;

#[allow(unused_imports)]
use carriage::*;
pub use carriage::{conversation_from, conversation_payload, participants};
#[allow(unused_imports)]
use harness::*;
pub use harness::{
    Harness, RELATION_ARCHIVE, RELATION_DELEGATIONS, RELATION_HOLDER, RELATION_HORIZON,
    RELATION_PAYLOAD, RELATION_STORE, RELATION_VERSION, RELATIONS, Sent,
};
