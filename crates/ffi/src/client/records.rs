use super::*;

/// What a restore from a backup did.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct Restored {
    /// Records the import took.
    pub records: u64,
    /// Sealed captures the import scan discarded as past their retention
    /// (design §13.7.1), which the person is told rather than not.
    pub discarded: u64,
}

/// One turn of the capture's hold, as [`Participant::capture_tick`] reports
/// it.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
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

/// A verifier the client selected, and why it was eligible.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct Selected {
    /// The verifier.
    pub verifier: Id,
    /// 0 met, 1 in the horizon, 2 reachable, 3 discretionary
    /// (`wire-format.md` §5.5's `selection_basis`).
    pub basis: u32,
}

/// A response about the counterparty, as a screen shows it.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct Response {
    /// The verifier that answered.
    pub verifier: Id,
    /// Whom the answer is about.
    pub subject: Id,
    /// What it said.
    pub answer: Answer,
}

/// A witness's place on a record (`wire-format.md` §4.5 field 4).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct Witnessing {
    /// The witness.
    pub witness: Id,
    /// Which participant nominated it.
    pub nominated_by: Id,
    /// The witness flags the record carries for it.
    pub flags: u64,
}

/// The nomination itself (`wire-format.md` §7.10.2, kind 20) [author,
/// 2026-10-19]: what a nominee is sent with the intent, before the
/// counterparty has accepted anything.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct Engaging {
    /// The engagement handle, minted per ceremony attempt.
    pub handle: Id,
    /// The claimed start, the intent's time.
    pub started_at: u64,
    /// The counterparty, where the nominator has read its code.
    pub counterparty: Option<Id>,
}

impl Engaging {
    pub(super) fn of(e: &rhtn_client::conversation::Engagement) -> Engaging {
        Engaging {
            handle: e.handle.to_vec(),
            started_at: e.started_at,
            counterparty: e.counterparty.map(|k| k.to_vec()),
        }
    }

    pub(super) fn inward(&self) -> Result<rhtn_client::conversation::Engagement, Refused> {
        Ok(rhtn_client::conversation::Engagement {
            handle: self
                .handle
                .as_slice()
                .try_into()
                .map_err(|_| Refused::new("a handle is 32 bytes"))?,
            started_at: self.started_at,
            counterparty: match &self.counterparty {
                Some(k) => {
                    Some(keyhash(k).ok_or_else(|| Refused::new("a counterparty is 32 bytes"))?)
                }
                None => None,
            },
        })
    }
}

/// **How far the engagement has got** (`wire-format.md` §7.10.2, kind 20)
/// [author, 2026-10-19]: a shell shows the pair while the opening runs,
/// and a nominee still unreached when the ceremony-id fixes is one that
/// does not appear.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Record)]
pub struct Engaged {
    /// Nominees the engagement reached.
    pub engaged: u32,
    /// Nominees nominated.
    pub nominated: u32,
}

/// One event of the optical exchange's shape (`wire-format.md` §7.10.2,
/// kind 21), as the shell observes it [author, 2026-10-19].
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum TraceStep {
    /// Both block counts are known.
    Shape {
        /// Blocks this sender has to transmit.
        mine: u64,
        /// Blocks the counterparty declares.
        theirs: u64,
    },
    /// An inbound block landed, by index.
    Inbound {
        /// The block's index.
        index: u64,
    },
    /// An outbound block was acknowledged on the counterparty's display.
    Outbound {
        /// The block's index.
        index: u64,
    },
}

/// What a nominee is asked to witness.
///
/// Like the ceremony's own exchange, the network does not carry this: a
/// nominee is asked over
/// whatever the three devices have between them, and no document fixes an
/// encoding for the asking.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct WitnessAsk {
    /// The ceremony being witnessed.
    pub ceremony: Id,
    /// The two parties meeting.
    pub participants: Vec<Id>,
    /// When the meeting began, in milliseconds since the epoch.
    pub started_at: u64,
    /// The engagement handle the request closes (`wire-format.md`
    /// §7.10.2 field 5).
    pub handle: Id,
    /// Both participants' introductions, in `participants`' order
    /// (`wire-format.md` §7.10.2 field 6) [author, 2026-11-15].
    pub introductions: Vec<Vec<u8>>,
}

/// The record two parties are proposing, before anybody has signed it.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct Proposed {
    /// When the meeting began, in milliseconds since the epoch.
    pub started_at: u64,
    /// When the proposer finalised the body.
    pub finalized_at: u64,
    /// The two parties, in the order the body carries them.
    pub participants: Vec<Id>,
    /// The witnesses and their places.
    pub witnesses: Vec<Witnessing>,
    /// Signed `VerifierResponse`s, in the order the body carries them.
    pub responses: Vec<Vec<u8>>,
    /// The disclosure root the body commits to.
    pub root: Vec<u8>,
    /// Subtype 1, a formation record: two identities at their genesis, no
    /// witness and no response (`wire-format.md` §3.2; design §13.2).
    pub formation: bool,
}

/// One of the six values a record discloses, with the salt it is hashed
/// under (`wire-format.md` §4.5.1.1).  The six arrive in label order and
/// the label is carried so a shell can show which is which.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct Revealed {
    /// Which of the six this is.
    pub label: String,
    /// The salt the value is hashed under.
    pub salt: Vec<u8>,
    /// The value itself.
    pub value: Vec<u8>,
}

/// A verifier's answer: the copy for the querier, and the copy for the
/// subject where one is owed.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct Answered {
    /// The query answered.
    pub query: Id,
    /// The querier's copy, encoded.
    pub to_querier: Vec<u8>,
    /// The subject's copy, where one is owed.
    pub to_subject: Option<SubjectCopy>,
}

/// The subject's copy of an answer: whom it goes to and the bytes.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct SubjectCopy {
    /// Whom the copy goes to.
    pub subject: Id,
    /// The copy, encoded.
    pub bytes: Vec<u8>,
}

/// What consenting yielded: the consent the querier's request carries,
/// and, where this subject holds a record with the query's verifier, the
/// grant that releases the capture key.  **The grant is owed to that
/// verifier directly and to nobody else** (design §7.5.2), and the client
/// cannot see what carries it, so honouring that is the caller's.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct Consented {
    /// The consent the querier's request carries.
    pub consent: Vec<u8>,
    /// The grant owed to the query's verifier, where one is.
    pub grant: Option<Vec<u8>>,
}

/// What an intake code turned out to carry (`wire-format.md` §§2.3, 2.4,
/// 7.6).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct Intake {
    /// What the code carried, in words a screen can show.
    pub kind: String,
    /// Whom it was about: the party introduced, or the node.
    pub who: Id,
}

/// How one peer stood after a contact round ([`Participant::contact_peers`]).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct PeerContact {
    /// The peer.
    pub who: Id,
    /// Whether a direct path is held now.
    pub held: bool,
    /// What happened, in the kernel's words: `held`, `dialled`, `no hint`
    /// or `unreached`.
    pub how: String,
}

/// **A resource's answer, its page and what it asked** are the model's
/// nouns (`rhtn_model`), so every shell's page policy reads one shape of
/// them (`rhtn_shell::frame`); the kernel composes them here.
pub use rhtn_model::{OperatorInstance, PageShape, ResourceAnswer, ResourcePage, UtilityAsk};

/// **What the person did with an ask.**  The kernel checks it against the
/// ask, signs where the utility signs, composes the answer and sends it;
/// a shell supplies the capture and nothing else.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum UtilityOutcome {
    /// Declined, with why: the person said no, or this device has no
    /// such utility.  The application sees the refusal.
    Declined {
        /// Why, in words.
        reason: String,
    },
    /// Bytes under a media type: a scan, a capture, a file.
    Bytes {
        /// The declared type.
        media: String,
        /// The bytes.
        bytes: Vec<u8>,
    },
    /// Text: a geohash, what a tag said.
    Text {
        /// The text.
        text: String,
    },
    /// Approved and nothing to carry: a signature over the ask's own
    /// payload, a live session, a standing permission, an export taken.
    Approved,
}

impl UtilityOutcome {
    pub(super) fn inward(self) -> rhtn_client::utility::Outcome {
        use rhtn_client::utility::Outcome;
        match self {
            UtilityOutcome::Declined { reason } => Outcome::Declined(reason),
            UtilityOutcome::Bytes { media, bytes } => Outcome::Bytes { media, bytes },
            UtilityOutcome::Text { text } => Outcome::Text(text),
            UtilityOutcome::Approved => Outcome::Approved,
        }
    }
}

impl Participant {
    /// The host control key, derived for one call and handed to no shell.
    pub(super) fn host_control(&self) -> Result<rhtn_crypto::ssh::HostControlKey, Refused> {
        self.handle.with_blocking(|c| {
            c.signer().map(|id| id.host_control_key()).map_err(|_| {
                Refused::new("this device holds no seed, so it derives no key for the machine")
            })
        })
    }
}

/// A delegation this identity signed ([`Participant::own_delegation`]).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct OwnDelegation {
    /// The transport key it delegates.
    pub transport_key: Vec<u8>,
    /// When its window opens, in seconds.
    pub not_before: u64,
    /// When its window closes: where the next run opens.
    pub not_after: u64,
}

/// What an instance's surface answered ([`Participant::surface_exchange`]).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct SurfaceAnswer {
    /// The HTTP status.
    pub status: u16,
    /// The body.
    pub body: Vec<u8>,
    /// The host key the machine showed, `ssh-ed25519 <base64>`.
    pub host_key: String,
}

/// What a command on a machine printed ([`Participant::machine_run`]).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct MachineSaid {
    /// Its exit status, where it gave one.
    pub status: Option<u32>,
    /// Its output and its errors together.
    pub said: String,
    /// The host key the machine showed.
    pub host_key: String,
}

/// **The address of a machine, from how a shell names an instance**: an
/// address alone, or one with a port, which is dropped.
pub(super) fn machine_of(named: &str) -> Result<String, Refused> {
    let named = named.trim();
    if let Ok(ip) = named.parse::<std::net::IpAddr>() {
        return Ok(ip.to_string());
    }
    named
        .parse::<SocketAddr>()
        .map(|s| s.ip().to_string())
        .map_err(|_| Refused::new(format!("`{named}` is not the address of a machine")))
}

/// **A runner, signed for a machine**: the script this client carries, the
/// operator's signature over it, and the version it names.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct RunnerRefresh {
    /// The script, byte for byte.
    pub runner: String,
    /// The operator's SSHSIG over it, armored.
    pub signature: String,
    /// The version its `RUNNER_VERSION=` line names.
    pub version: u32,
}

/// One candidate provider, as a provisioning screen orders them
/// (`light-client-requirements.md` §6; PRD-11).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ProviderRow {
    /// The provider's ASN, as the caller named it.
    pub asn: u64,
    /// How many parties inside this client's own horizon are already seen
    /// peering from inside that ASN.
    pub nodes: u32,
    /// **The display tag `light-client-requirements.md` §6 asks for** —
    /// "mark the crowded ones rather than hiding them" — set where this
    /// operator already has presence inside that provider. **How it is
    /// styled, and whether a share of the horizon rather than any
    /// presence at all should set it, are screen-design decisions**
    /// [author, 2026-10-16]: the count is beside it either way, and
    /// nothing is hidden.
    pub crowded: bool,
}

/// One candidate zone of one provider, as a provisioning screen orders
/// them (`light-client-requirements.md` §6; PRD-11). Separate from
/// [`ProviderRow`] because the questions are: *which company*, then
/// *which of its places*.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ZoneRow {
    /// The zone as the provider names it, as the caller named it.
    pub zone: String,
    /// How many parties inside this client's own horizon are already seen
    /// peering from that provider's zone of that name. **Parties at the
    /// provider with no zone stated are not here** — the provider's own
    /// count has them, and placing them would be guessing.
    pub nodes: u32,
    /// The display tag, on the same terms as [`ProviderRow::crowded`].
    pub crowded: bool,
}

/// The two nominee lists a ceremony holds: this side's and the other's.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct Nominees {
    /// This side's nominees.
    pub mine: Vec<Id>,
    /// The counterparty's.
    pub theirs: Vec<Id>,
}

/// Where the ceremony's conversation stands on the end-to-end path
/// (`wire-format.md` §7.10.1), for the shell to decide its next step.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct Progress {
    /// Whether this side proposes: the initiator does.
    pub proposer: bool,
    /// Whether this side has opened the conversation already: its
    /// nominees asked and its back-pointers handed over.
    pub opened: bool,
    /// Whether it has handed the proposer what it gathered already.
    pub handed: bool,
    /// **Whether proposing would now produce a body.** Ask this; do not
    /// propose to find out. A refusal used as a poll result had the
    /// proposer asking 28 times in 3 s on the bench [client review,
    /// 2026-10-11].
    pub proposable: bool,
    /// Whether a proposal is otherwise ready and no nominee has attested:
    /// past genesis that is a record which cannot finalize, and is the
    /// person's to wait out or stop.
    pub no_witness: bool,
    /// What a proposal waits on, in words to show a person — not to
    /// parse.
    pub waiting_on: Option<String>,
    /// Queries issued and not yet answered.
    pub queries_outstanding: u32,
    /// Surviving witnesses, of either side, whose answer has not arrived:
    /// the one count a shell paces its proposal by inside the window.
    pub witnesses_outstanding: u32,
    /// Nominees that will attest.
    pub attesting: Vec<Id>,
    /// Nominees that declined.
    pub declined: Vec<Id>,
    /// Signers whose back-pointers are held.
    pub back_from: Vec<Id>,
    /// Whether the counterparty's gathered responses are held.
    pub their_responses: bool,
    /// Whether the body is out, or has been shown.
    pub proposed: bool,
    /// Signers whose entries are held, at the proposer.
    pub signed: Vec<Id>,
    /// Signers that refused, at the proposer.
    pub refused: Vec<Id>,
}

impl Progress {
    pub(super) fn of(p: &rhtn_client::sequence::Progress) -> Progress {
        let ids = |v: &[Keyhash]| v.iter().map(id_of).collect();
        Progress {
            proposer: p.proposer,
            opened: p.opened,
            handed: p.handed,
            proposable: p.proposable,
            no_witness: p.no_witness,
            waiting_on: p.waiting_on.clone(),
            queries_outstanding: p.queries_outstanding as u32,
            witnesses_outstanding: p.witnesses_outstanding as u32,
            attesting: p
                .answered
                .iter()
                .filter(|(_, f)| f.is_some())
                .map(|(k, _)| id_of(k))
                .collect(),
            declined: p
                .answered
                .iter()
                .filter(|(_, f)| f.is_none())
                .map(|(k, _)| id_of(k))
                .collect(),
            back_from: ids(&p.back_from),
            their_responses: p.their_responses,
            proposed: p.proposed,
            signed: ids(&p.signed),
            refused: ids(&p.refused),
        }
    }
}

/// What a proposer holds after proposing: the record as every signer is
/// shown it, and the six disclosures it commits to.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct Proposal {
    /// The record body as every signer is shown it.
    pub proposed: Proposed,
    /// The six disclosures the body's root commits to.
    pub revealed: Vec<Revealed>,
}

/// One signer's entries on a record body.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct SignedEntries {
    /// Whose entries these are.
    pub signer: Id,
    /// The entries, encoded.
    pub entries: Vec<u8>,
}

impl Witnessing {
    pub(super) fn of(w: &rhtn_archive::tx::Witness) -> Witnessing {
        Witnessing {
            witness: id_of(&w.keyhash),
            nominated_by: id_of(&w.nominated_by),
            flags: w.flags,
        }
    }

    pub(super) fn inward(&self) -> Result<rhtn_archive::tx::Witness, Refused> {
        Ok(rhtn_archive::tx::Witness {
            keyhash: keyhash(&self.witness).ok_or_else(|| Refused::new("a witness is 32 bytes"))?,
            nominated_by: keyhash(&self.nominated_by)
                .ok_or_else(|| Refused::new("a nominator is 32 bytes"))?,
            flags: self.flags,
        })
    }
}

impl WitnessAsk {
    pub(super) fn of(r: &rhtn_client::ceremony::WitnessRequest) -> WitnessAsk {
        WitnessAsk {
            ceremony: r.ceremony_id.to_vec(),
            participants: r.participants.iter().map(id_of).collect(),
            started_at: r.started_at,
            handle: r.handle.to_vec(),
            introductions: r.introductions.to_vec(),
        }
    }

    pub(super) fn inward(&self) -> Result<rhtn_client::ceremony::WitnessRequest, Refused> {
        let ceremony: [u8; 32] = self
            .ceremony
            .as_slice()
            .try_into()
            .map_err(|_| Refused::new("a ceremony id is 32 bytes"))?;
        let p: Option<Vec<Keyhash>> = self.participants.iter().map(|k| keyhash(k)).collect();
        let p = p.ok_or_else(|| Refused::new("a participant is 32 bytes"))?;
        let participants: [Keyhash; 2] = p
            .try_into()
            .map_err(|_| Refused::new("a ceremony has two participants"))?;
        Ok(rhtn_client::ceremony::WitnessRequest {
            ceremony_id: ceremony,
            participants,
            started_at: self.started_at,
            handle: self
                .handle
                .as_slice()
                .try_into()
                .map_err(|_| Refused::new("a handle is 32 bytes"))?,
            introductions: self
                .introductions
                .clone()
                .try_into()
                .map_err(|_| Refused::new("a request carries two introductions"))?,
        })
    }
}

impl Proposed {
    pub(super) fn of(p: &rhtn_client::record::Proposal) -> Proposed {
        Proposed {
            started_at: p.started_at,
            finalized_at: p.finalized_at,
            participants: p.participants.iter().map(id_of).collect(),
            witnesses: p.witnesses.iter().map(Witnessing::of).collect(),
            responses: p.responses.clone(),
            root: p.root.to_vec(),
            formation: p.formation,
        }
    }

    pub(super) fn inward(&self) -> Result<rhtn_client::record::Proposal, Refused> {
        let p: Option<Vec<Keyhash>> = self.participants.iter().map(|k| keyhash(k)).collect();
        let p = p.ok_or_else(|| Refused::new("a participant is 32 bytes"))?;
        let participants: [Keyhash; 2] = p
            .try_into()
            .map_err(|_| Refused::new("a ceremony has two participants"))?;
        let witnesses: Result<Vec<_>, Refused> =
            self.witnesses.iter().map(|w| w.inward()).collect();
        Ok(rhtn_client::record::Proposal {
            started_at: self.started_at,
            finalized_at: self.finalized_at,
            participants,
            witnesses: witnesses?,
            responses: self.responses.clone(),
            root: self
                .root
                .as_slice()
                .try_into()
                .map_err(|_| Refused::new("a disclosure root is 32 bytes"))?,
            formation: self.formation,
        })
    }

    /// Everybody who signs this record: the two participants and the
    /// witnesses, which is what a shell needs to know who to carry it to.
    #[must_use]
    pub fn signers(&self) -> Vec<Id> {
        self.inward()
            .map(|p| p.signers().iter().map(id_of).collect())
            .unwrap_or_default()
    }
}

/// The six disclosures, out and back.
///
/// **Label order is the record's, not the shell's** (`wire-format.md`
/// §4.5.1.1): the six come back in the order they went out, and one
/// carrying a label that does not belong at its position is refused rather
/// than sorted into place.
pub(super) fn revealed_of(set: &rhtn_client::record::DisclosureSet) -> Vec<Revealed> {
    set.iter()
        .map(|d| Revealed {
            label: d.label.to_string(),
            salt: d.salt.to_vec(),
            value: d.value.clone(),
        })
        .collect()
}

pub(super) fn revealed_inward(
    set: &[Revealed],
) -> Result<rhtn_client::record::DisclosureSet, Refused> {
    if set.len() != rhtn_client::record::LABELS.len() {
        return Err(Refused::new(format!(
            "a disclosure set is {} values, not {}",
            rhtn_client::record::LABELS.len(),
            set.len()
        )));
    }
    let mut out: Vec<rhtn_client::record::Disclosure> = Vec::with_capacity(set.len());
    for (i, r) in set.iter().enumerate() {
        let label = rhtn_client::record::LABELS[i];
        if r.label != label {
            return Err(Refused::new(format!(
                "disclosure {i} is `{}` where the record's order has `{label}`",
                r.label
            )));
        }
        out.push(rhtn_client::record::Disclosure {
            label,
            salt: r
                .salt
                .as_slice()
                .try_into()
                .map_err(|_| Refused::new("a salt is 16 bytes"))?,
            value: r.value.clone(),
        });
    }
    out.try_into()
        .map_err(|_| Refused::new("a disclosure set is six values"))
}

pub(super) fn answered_of(a: &rhtn_client::verifier::Answer) -> Answered {
    Answered {
        query: a.query_id.to_vec(),
        to_querier: a.to_querier.clone(),
        to_subject: Some(SubjectCopy {
            subject: id_of(&a.to_subject.0),
            bytes: a.to_subject.1.clone(),
        }),
    }
}

pub(super) fn back_inward(back: &[Vec<Vec<u8>>]) -> Result<Vec<Vec<rhtn_archive::Txid>>, Refused> {
    back.iter()
        .map(|one| {
            one.iter()
                .map(|t| {
                    t.as_slice()
                        .try_into()
                        .map_err(|_| Refused::new("a transaction id is 32 bytes"))
                })
                .collect()
        })
        .collect()
}

/// One candidate's standing under this client's own policy.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct Standing {
    /// Who it is about.
    pub who: Id,
    /// What the policy makes of them, on its own scale.
    pub score: f64,
}

/// What one computation over a set came to (design §16.2).
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct Evaluation {
    /// Each candidate's own standing, in the order considered.
    pub individual: Vec<Standing>,
    /// The candidates the policy admits together, in its own order.
    pub admitted: Vec<Id>,
    /// What the admitted set can carry at once, which a conserving policy
    /// bounds below the sum of its members.
    pub joint: f64,
}

/// The block a rotation adoption carries, and the head of the archive the
/// prior key left behind.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct RecoveryBlock {
    /// The successor statement and the recognitions gathered.
    pub block: Vec<u8>,
    /// The old archive's head, where the prior key had one.
    pub old_head: Option<Id>,
}

/// One line sealed as the old key's last act.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct SealedLine {
    /// The patron whose line this seals.
    pub patron: Id,
    /// The self-signed locator that closes it.
    pub seal: Vec<u8>,
}

/// An in-person application frame opened off the local ceremony bearer
/// ([`Participant::open_local_frame`]).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct LocalFrame {
    /// The ceremony counterparty that sent it.
    pub from: Id,
    /// The application payload kind (e.g. Adoption or Peering).
    pub kind: u64,
    /// The frame bytes.
    pub bytes: Vec<u8>,
}
