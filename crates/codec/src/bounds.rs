//! The global structural bounds of `wire-format.md` §1.3.  Exceeding one is
//! malformed, not merely unusual; none is derived from a capacity study.
//!
//! **Each is a ceiling on a decoder's exposure to a hostile peer**, set well
//! above any use anyone has articulated, so a value past one of them means
//! the input is malformed and not that the system is overloaded.  §1.3 says
//! what follows from that: the numbers carry no evidence that they are
//! correct, only that they are safe, and a legitimate use that ever
//! approaches one means the ceiling is wrong and should move.
//!
//! Where §1.3 gives a reason for a number, it is repeated below.  Where it
//! gives none, there is none to give: the row is a chosen ceiling.

/// **The subtree beneath an instance at enrolment: nothing** [author,
/// 2026-10-25].  An anchor entry is always signed at enrolment, beside the
/// endpoint record, and its size is a fact about the node rather than a
/// choice its operator makes: design §12.2 defines anchors by subtree
/// size, and `infra-client-requirements.md` §4.4 has the entry re-signed
/// when that size changes.  A fresh instance has no subordinate, so this
/// is what it claims, and a table admitting subtrees of any size
/// (`rhtn_node::resolution::AnchorTable::new(0, ..)`) takes it.
pub const FRESH_SUBTREE: u64 = 0;

/// Archive subset references (§1.3).
pub const ARCHIVE_SUBSET_REFS: usize = 256;
/// Verifier responses per recovery (§1.3).
pub const VERIFIER_RESPONSES_PER_RECOVERY: usize = 32;
/// Witnesses per presence record (§1.3).  With the two participants this
/// is the 18 logical signers the envelope bound derives from.
pub const WITNESSES_PER_RECORD: usize = 16;
/// Path length in nibbles (§1.3): depth 24 at a fanout of 10 exceeds any
/// plausible network.
pub const PATH_NIBBLES: u64 = 24;
/// A profile's alias (§7.11): a name, not a biography.
pub const PROFILE_ALIAS_BYTES: usize = 64;
/// A profile's image (§7.11): a small picture, near a node-key fetch in
/// cost, and what §3.3's horizon of 221 multiplies.
pub const PROFILE_IMAGE_BYTES: usize = 65_536;
/// A node-hosted custom emoji/sticker WebP image: capped at 64 KiB matching
/// profile images.
pub const EMOJI_IMAGE_BYTES: usize = 65_536;
/// A node-hosted custom emoji/sticker shortcode length in bytes (`[a-z0-9_-]{2..32}`).
pub const EMOJI_NAME_BYTES: usize = 32;
/// Maximum custom emoji/stickers listed in one `EmojiReply`.
pub const EMOJI_LIST_ENTRIES: usize = 256;
/// Back-pointers per signer in a merge (§1.3).  Longer than one means the
/// transaction reunites that many branch heads (§3.1).
pub const MERGE_BACK_POINTERS_PER_SIGNER: usize = 8;
/// Verifier responses per presence record (§1.3): two subjects times a
/// per-subject threshold capped at ten, with headroom.  **Sixteen does not
/// fit** — two well-connected participants require ten each.
pub const VERIFIER_RESPONSES_PER_RECORD: usize = 32;
/// Asserted locations per record (§1.3).
pub const ASSERTED_LOCATIONS_PER_RECORD: usize = 4;
/// Corroborations per record (§1.3): one per witness.
pub const CORROBORATIONS_PER_RECORD: usize = 16;
/// Keyhashes in an explicit scope list (§1.3).
pub const EXPLICIT_SCOPE_KEYHASHES: usize = 256;
/// `NetworkPoint` entries per anchor entry or endpoint record (§1.3, §7.2,
/// §7.6).  **This bound is those two structures' alone**: peering carries
/// exactly one `NetworkPoint` or `Locator` per endpoint (§4.4).
pub const NETWORK_POINTS_PER_RECORD: usize = 8;
/// A `NetworkPoint`'s zone label (§1.3, §4.4): a provider's own slug —
/// "ams3", "fsn1" — and no provider's is near this.  **Carried in signed
/// records only**, which is why the point's signed and unsigned field
/// tables differ: in an unsigned object the key is unknown, and §1 has a
/// decoder reject it.
pub const ZONE_LABEL_BYTES: usize = 32;
/// A `CatalogEntry`'s total encoded bytes (§1.3).
pub const CATALOG_ENTRY_BYTES: usize = 2048;
/// `CatalogReply` entries (§1.3): an answering node answers for itself plus
/// the ≤110 users it serves (§6.4, design §11.5).  **Not the trust
/// horizon's population**, which is larger (design §15.1) and irrelevant
/// here, the bound being per answering node.  The frame bound caps it at
/// 127 regardless.
pub const CATALOG_REPLY_ENTRIES: usize = 111;
/// A board post (§10.3): 16 KiB of the post itself, which a control
/// frame's 64 KiB carries with room. Provisional [author, 2026-11-23].
pub const BOARD_POST_BYTES: usize = 16_384;
/// Posts per `BoardReply` (§10.3), and fewer where the frame bound is met
/// first.
pub const BOARD_REPLY_POSTS: usize = 256;
/// A post's title (§10.3.1), in bytes.
pub const BOARD_TITLE_BYTES: usize = 128;
/// A post's words (§10.3.1), in bytes: what the post bound leaves once the
/// writer's keys, the signature and a delegation stapled by a device
/// holding no seed are in it.
pub const BOARD_TEXT_BYTES: usize = 8192;

/// A catalog page item's name, in bytes (`wire-format.md` §6.9): the same
/// as an entry's instance name, which it is where one is held.
pub const PAGE_NAME_BYTES: usize = 128;

/// The application roles one page item names (`wire-format.md` §6.9,
/// `resource-requirements.md` §3): what a principal may hold.
pub const PAGE_ROLES: usize = 64;

/// A role name's length in bytes (`resource-requirements.md` §3).
pub const ROLE_BYTES: usize = 32;

/// **A notice's line**, in bytes (`wire-format.md` §6.9 field 6): one line
/// a resource gives beside its count, shown in a notification.
pub const NOTICE_LINE_BYTES: usize = 128;
/// Unknown extension keys per map (§1.3).
pub const UNKNOWN_KEYS_PER_MAP: usize = 16;
/// An unknown extension value, in **bytes of encoded CBOR** (§1.3): the
/// complete encoded slice, which is measurable for every value type and is
/// what bounds a parser's work.  Not the aggregate of the byte or text
/// content inside it.
pub const UNKNOWN_VALUE_BYTES: usize = 1024;
/// `Capabilities` map entries (§1.3).
pub const CAPABILITIES_ENTRIES: usize = 64;
/// A `Capabilities` value, in bytes (§1.3).
pub const CAPABILITIES_VALUE_BYTES: usize = 1024;
/// `SiblingRef` entries in an `AttachAck` or a `SiblingUpdate` (§1.3):
/// f − 1, the update replacing the same logical list.
pub const SIBLING_REFS: usize = 9;
/// Peering audit history entries (§1.3).
pub const PEERING_AUDIT_HISTORY: usize = 8;
/// `Introduction` entries per `IntentExchange` or `BundleContinuation`
/// (§1.3, §14.3.2): a bound on the **carriage**; the bundle itself has none
/// (§5.4).
pub const INTENT_BUNDLE_ENTRIES: usize = 256;
/// Characters of the number a device reports for itself, carried beside
/// the intent (§1.3, §14.3.2) [author, 2026-11-10]. E.164 allows fifteen
/// digits and a plus; a handset reports its own string, and this leaves
/// room for the separators one may carry without admitting a field.
pub const NUMBER_CHARS: usize = 32;
/// `Candidate` entries per `CandidateHandover`, and per candidate exchange
/// on the payload path (§1.3, §14.3.2).
pub const CANDIDATES_PER_EXCHANGE: usize = 8;
/// Delegations per `DeviceCredential` (§1.3, §14.3.3): the run an instance
/// is provisioned with, 90 days end to end (design §12.6.5).
pub const DELEGATIONS_PER_CREDENTIAL: usize = 45;
/// The ceremony's conversation on the end-to-end channel (§7.10.2).  A
/// `FishingProposal` is one `Introduction` (§5.1): one candidate per turn.
/// `VerifierResponse` entries per `GatheredResponses`: the per-record bound.
pub const GATHERED_RESPONSES: usize = 32;
/// Nominees a participant engages, and `Introduction` entries per
/// `WitnessSet` (§7.10.2): eight, of which the counterparty keeps
/// `min(3, offered)` (design §7.1 item 4).
pub const WITNESSES_ENGAGED: usize = 8;
/// Keyhashes per `WitnessKeep` (§7.10.2): the survivors of the prune.
pub const WITNESSES_KEPT: usize = 3;
/// `COSE_Signature` entries per `SigningReply`: one logical signer (§3.5).
pub const SIGNING_REPLY_ENTRIES: usize = 2;
/// A `DeviceCredential` delegation entry: a hybrid signature and its
/// fields, bounded with room (§14.3.3).
pub const DELEGATION_ENTRY_BYTES: usize = 4096;
/// Stream-0 control frames (§8.0): the length prefix's ceiling.
pub const CONTROL_FRAME_BYTES: usize = 65_536;
/// Bidirectional request frames (§9.2).
pub const REQUEST_FRAME_BYTES: usize = 262_144;
/// One HTTP message of a resource exchange, either way (§11): a request
/// or a response larger than a frame travels as a sequence of them on the
/// one stream, and this is what the whole may come to.  Per message, not
/// per frame, which is what a scan or a photograph needs and a frame does
/// not [author, 2026-10-31].
pub const RESOURCE_MESSAGE_BYTES: usize = 16 << 20;

/// Envelope `COSE_Signature` entries for a transaction type: twice the
/// logical-signer ceiling, which is the sum of the type's per-role bounds
/// (§1.3, derived and never asserted independently).
///
/// **§1.3 requires the derivation and forbids the assertion.** An
/// independently stated envelope bound can contradict the per-role bounds,
/// so that a record one permits the other rejects; deriving it makes that
/// contradiction structurally impossible rather than something a reader has
/// to notice.  The doubling is §3.5's: each logical signer contributes one
/// classical entry and one post-quantum entry.
///
/// `None` for a transaction type this profile does not define.
pub fn envelope_entry_ceiling(tx_type: u64) -> Option<usize> {
    let signers = match tx_type {
        1 | 4 | 7 => 2,
        2 | 3 => 1,
        5 => 2 + WITNESSES_PER_RECORD,
        _ => return None,
    };
    Some(signers * 2)
}
