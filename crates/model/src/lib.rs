//! **The nouns, once** (`Robot/implementation-plan.md` section 8,
//! [author, 2026-10-29]: one model across the three clients).
//!
//! Every client of this protocol — the kernel a light client runs on, the
//! FFI that carries it to a phone, the desktop, and the node where a noun
//! is shared — reads these and no copy of its own. What is here is the
//! read model: **full identities** (a keyhash is thirty-two bytes, never
//! eight characters of hex), **wire-level enums** (a contact's `How` is
//! the wire's number, never a sentence), and **no screen's name on a
//! type**. What a screen shows for one of these is the screen's pure
//! part's business, where a test can hold it.
//!
//! **Nothing here has behaviour.** A noun is a value; what computes one
//! lives in the kernel, what draws one lives above the FFI.
//!
//! Under the `ffi` feature each type derives its binding, so the Kotlin
//! records are generated from these definitions and the shell holds none.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

/// Thirty-two bytes: a keyhash or a transaction id. Across the FFI it is
/// the bytes themselves, never hex.
pub type Hash32 = [u8; 32];

/// A participant's identity, by its keyhash.
pub type Keyhash = Hash32;

/// A transaction's id; a subnet is named by one (design §13.8).
pub type Txid = Hash32;

#[cfg(feature = "ffi")]
uniffi::setup_scaffolding!();

#[cfg(feature = "ffi")]
uniffi::custom_type!(Hash32, Vec<u8>, {
    remote,
    lower: |h| h.to_vec(),
    try_lift: |v| {
        let n = v.len();
        v.try_into()
            .map_err(|_| uniffi::deps::anyhow::anyhow!("an id is 32 bytes; that is {n}"))
    },
});

/// **How a contact came to be held** (`light-client-requirements.md`
/// §4.3's capture list), as the wire numbers it. What each is called is
/// the screen's.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "ffi", derive(uniffi::Enum))]
#[repr(u8)]
pub enum How {
    /// Met directly in a Proof-of-Presence ceremony.
    Counterparty = 0,
    /// Learned via a card or introduction.
    Introduced = 1,
    /// Nominated as a witness during a ceremony.
    Nominee = 2,
    /// Selected as a verifier for a ceremony query.
    Verifier = 3,
    /// Infrastructure node serving or adjacent to this client.
    Infra = 4,
    /// Counterparty or candidate explicitly declined.
    Declined = 5,
    /// Provisioned out of band (e.g., bench or operator seed list).
    Provisioned = 6,
    /// Learned from topology propagation inside a trust horizon
    /// (`light-client-requirements.md` §4.3) [author, 2026-11-30].
    Horizon = 7,
}

impl How {
    /// The wire's number back as a `How`, or none where it is not one.
    #[must_use]
    pub fn of(n: u64) -> Option<How> {
        Some(match n {
            0 => How::Counterparty,
            1 => How::Introduced,
            2 => How::Nominee,
            3 => How::Verifier,
            4 => How::Infra,
            5 => How::Declined,
            6 => How::Provisioned,
            7 => How::Horizon,
            _ => return None,
        })
    }
}

/// **A party this client holds** (`light-client-requirements.md` §4.3):
/// who, what they published for the subnet their locator names, how they
/// came to be held, and what is known of reaching them.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct Contact {
    /// The party's 32-byte identity keyhash.
    pub keyhash: Keyhash,
    /// The alias they published, or none: the keyhash stands in, and a
    /// name that has not been received is never shown.
    pub alias: Option<String>,
    /// How this party entered the contact store.
    pub how: How,
    /// Whether a locator of theirs is held.
    pub located: bool,
    /// Whether an address of theirs is held, for the direct path.
    pub addressed: bool,
    /// How many times they have been met or heard from.
    pub count: u64,
    /// When last, seconds since the epoch.
    pub last_at: u64,
    /// **The picture their profile carries** (`wire-format.md` §7.11), where
    /// one has been received: its format tag (1 PNG, 2 JPEG, 3 WebP).
    pub image_format: Option<u64>,
    /// The picture's bytes, in that format.
    pub image: Option<Vec<u8>>,
    /// **The subnet they and this client are both in** [author,
    /// 2026-11-23], by the locator they handed: none where it names one
    /// this client holds no position in, or no locator is held.
    pub subnet: Option<Txid>,
    /// **Where they stand from here in that subnet**, in levels: above
    /// this client positive, below negative, a level across zero; none
    /// where the two positions are not stated from one anchor.
    pub offset: Option<i32>,
    /// **Whether they are in this client's direct line there**: an
    /// ancestor or a descendant, not a branch beside it.
    pub in_line: bool,
    /// **Whether this client holds a verified `EncryptionKey` for them**
    /// (`wire-format.md` §2.5), so a split-seal direct message can be
    /// addressed and sealed to them [author, 2026-11-30].
    pub sealable: bool,
}

/// **What this key is in a subnet** — its rank there, in the order the
/// crowns are drawn: root above operator above patron — each off a record
/// it holds [author, 2026-10-28]: the patron of the anchoring record, an
/// endpoint record on its line there, an adoption it granted there. *Rank*
/// and not *standing*, which the design uses for a party's score under a
/// policy [2026-10-29].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct Rank {
    /// Whether this key is the root of the subnet.
    pub root: bool,
    /// Whether this key operates an infrastructure node in the subnet.
    pub operator: bool,
    /// The direct lines this key issued here and no deeper figure
    /// [author, 2026-10-28].
    pub subordinates: u32,
}

/// **Where a key sits in a subnet** (`wire-format.md` §2.1): the anchor,
/// the path below it, and how many nibbles of it are its own.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct Position {
    /// Keyhash of the anchor node this path descends from.
    pub anchor: Keyhash,
    /// Packed slot nibbles from the anchor down to this position.
    pub path: Vec<u8>,
    /// Number of valid nibbles in `path`.
    pub nibbles: u64,
}

/// **A subnet this client holds a position in** (design §13.8): named by
/// its id, called by the name its root published, this client's own name
/// there, what this client is in it, and where it sits.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct Subnet {
    /// The subnet's identifier (txid of its anchoring adoption).
    pub id: Txid,
    /// The subnet's alias, where its profile is held.
    pub alias: Option<String>,
    /// This client's own alias there, where it published one.
    pub own_alias: Option<String>,
    /// This identity's rank within the subnet.
    pub rank: Rank,
    /// None for the root of a subnet whose own position is the self-anchor.
    pub position: Option<Position>,
    /// **Whose node serves this client here**: the patron of its line in
    /// this subnet, whose node a member's is. None for a root.
    pub patron: Option<Keyhash>,
    /// **A move of that node this client has been told of**, while it
    /// stands: the subnet is not used until the person settles it.
    pub relocation: Option<Relocation>,
}

/// **An invitation naming a node this client already serves from, at an
/// address it did not agree to** (`light-client-requirements.md` §4): the
/// node moved, or something claims it did.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct Relocation {
    /// The node, which is the patron's.
    pub node: Keyhash,
    /// Where the agreement says it answers.
    pub from: Vec<String>,
    /// Where the invitation says it answers now.
    pub to: String,
    /// Current verification and user-decision standing of the move.
    pub standing: Standing,
    /// What answered at `to` instead of the node, where something did.
    pub why: Option<String>,
    /// What the inviter called themselves, for the screen alone. A claim.
    pub label: Option<String>,
}

/// **Where a relocation stands.**
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", derive(uniffi::Enum))]
pub enum Standing {
    /// Nothing at the new address has answered as the node yet; the
    /// person is not told, and the agreement goes on being used.
    Unproved,
    /// The node answered there as itself, and the person is asked.
    Proved,
    /// The person would not connect there. The old address is not used
    /// either until another invitation replaces this one.
    Declined,
    /// Something answered there and did not prove itself the node. The
    /// person is not told and nothing changes for them; the operator is
    /// owed word of the failed invitation.
    Failed,
}

/// **Where another node sits**, as this client can resolve it
/// (`light-client-requirements.md` §4.2).
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct Placed {
    /// Keyhash of the placed party.
    pub node: Keyhash,
    /// Resolved position of that party.
    pub position: Position,
}

/// **A line of authority this key holds** (`light-client-requirements.md`
/// §6; an adoption on the wire): under whom, on which series, and where
/// that puts this key.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct Line {
    /// Keyhash of the patron who issued this line.
    pub patron: Keyhash,
    /// Sequence series number for this patron relationship.
    pub series: u32,
    /// Anchor keyhash of the subnet.
    pub anchor: Keyhash,
    /// Depth in nibbles below `anchor`.
    pub nibbles: u64,
    /// Unix seconds when this adoption took place (`chain.adoption.time`).
    pub adopted_at: u64,
}

/// **An infra node this client can reach** (`light-client-requirements.md`
/// §10, §4): a key and where it answers.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct Instance {
    /// Identity keyhash of the infrastructure node.
    pub keyhash: Keyhash,
    /// Socket addresses where this instance answers.
    pub addresses: Vec<String>,
}

/// **A resource as a catalog served it** (`wire-format.md` §6.4; design
/// §11): what it is, whose it is, which node served the entry, and
/// whether that node's portion was whole.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct Resource {
    /// The node that served the entry, which is the node asked for it.
    pub node: Keyhash,
    /// Keyhash identifying the resource.
    pub resource: Keyhash,
    /// Keyhash of the operator or owner whose horizon governs grants.
    pub owner: Keyhash,
    /// Declared service type identifier.
    pub service_type: String,
    /// Human-readable instance name or authority label.
    pub instance: String,
    /// Encoded endpoint bytes from the catalog entry.
    pub endpoint: Vec<u8>,
    /// Optional data-practice tag declared by the resource owner.
    pub data_practice: Option<u64>,
    /// The portion it came in was cut short.
    pub truncated: bool,
    /// The portion it came in is older than the node's hint.
    pub stale: bool,
    /// **What waits for the person there** [author, 2026-11-23]: what the
    /// resource counts, as its node's page carried it, and what it has
    /// asked of this client that is not yet answered (`light-client-
    /// requirements.md` §8.1). Its launcher's count, rolled up into its
    /// subnet's.
    pub waiting: u32,
    /// **The one line the resource gave with its count**, where it gave
    /// one: what a notification of it says.
    pub notice: Option<String>,
    /// **Its icon** [author, 2026-11-23: *"badged with a favicon image
    /// determined by the resource"*]: what it serves at `/favicon.ico`,
    /// where that is a PNG (1), JPEG (2) or WebP (3) of at most 64 KiB —
    /// the tags and bound of `wire-format.md` §7.11's profile image — and
    /// none until it has been asked or where it served none.
    pub icon_format: Option<u64>,
    /// The icon's bytes, in that format.
    pub icon: Option<Vec<u8>>,
}

/// **A profile** (`wire-format.md` §7.11): a subject's own for a subnet
/// (kind 0), or the subnet's (kind 1), as published.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct Profile {
    /// Keyhash of the identity (or subnet root) the profile describes.
    pub subject: Keyhash,
    /// Subnet txid the profile applies to.
    pub subnet: Txid,
    /// Profile kind (0 for member profile, 1 for subnet profile).
    pub kind: u64,
    /// Display alias published by `subject`.
    pub alias: String,
    /// Optional image format tag (1 PNG, 2 JPEG, 3 WebP).
    pub image_format: Option<u64>,
    /// Optional avatar image bytes in `image_format`.
    pub image: Option<Vec<u8>>,
    /// Publication timestamp in seconds since the Unix epoch.
    pub published_at: u64,
}

/// **A meeting this client took part in, as its outcome** (design §7.1,
/// §8.1): the presence record held, with whom, when, witnessed by whom,
/// and what rested on it. **The ceremony's own state is not here**: the
/// step, the optical exchange, the window and the nominees' answers are
/// the client's in-flight state, bound to a camera and a four-minute
/// window, and nothing of them survives the process or should
/// [author, 2026-10-29].
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct Meeting {
    /// The presence record.
    pub record: Txid,
    /// Keyhash of the other participant met in person.
    pub counterparty: Keyhash,
    /// When the record finalised, by the proposer's clock.
    pub finalized_at: u64,
    /// Every witness that signed it.
    pub witnesses: Vec<Keyhash>,
    /// The adoption that rested on it, where one did.
    pub adoption: Option<Txid>,
    /// The peering that rested on it, where one did.
    pub peering: Option<Txid>,
}

/// Why a resource goes with a departure (`light-client-requirements.md` §6).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", derive(uniffi::Enum))]
pub enum LossReason {
    /// The node serving it is on the line being ended.
    HostLeaves,
    /// Its owner is on the line being ended.
    OwnerLeaves,
}

/// A resource that goes with a departure.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct Loss {
    /// Keyhash of the resource that would be lost.
    pub resource: Keyhash,
    /// Keyhash of the node serving the resource.
    pub node: Keyhash,
    /// Keyhash of the resource's owner.
    pub owner: Keyhash,
    /// Declared service type identifier.
    pub service_type: String,
    /// Human-readable instance name.
    pub instance: String,
    /// Why this resource is lost on departure.
    pub reason: LossReason,
}

/// **Why a cost is a floor, not a total** (`light-client-requirements.md`
/// §6: a stale list identified as stale, never silently used).
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", derive(uniffi::Enum))]
pub enum Limit {
    /// A predicate no client holds, so a resource may be lost unseen.
    PredicateNotHeld,
    /// A node's portion is stale.
    Stale {
        /// Keyhash of the node with a stale catalog portion.
        node: Keyhash,
    },
    /// A node's portion was cut short.
    Truncated {
        /// Keyhash of the node with a truncated catalog portion.
        node: Keyhash,
    },
    /// A node in the horizon never swept.
    Unswept {
        /// Keyhash of the unswept node.
        node: Keyhash,
    },
    /// This key holds several lines; the cost is one of them.
    SeveralLines {
        /// Total number of authority lines held.
        lines: u32,
    },
    /// This key's own adoption has not propagated back to it.
    NotInTable,
}

/// **What leaving costs** (`light-client-requirements.md` §6): what goes,
/// what stays, who leaves the horizon, and every reason the list is a
/// floor.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct Cost {
    /// Resources that become unreachable upon departure.
    pub losing: Vec<Loss>,
    /// Number of resources that remain reachable through other lines.
    pub keeping: u32,
    /// Keyhashes of parties that fall outside the horizon.
    pub leaving: Vec<Keyhash>,
    /// Reasons why this cost computation is a lower bound.
    pub limits: Vec<Limit>,
}

impl Cost {
    /// Whether anything at all is lost, which is what decides whether
    /// there is a warning to show.
    #[must_use]
    pub fn is_free(&self) -> bool {
        self.losing.is_empty() && self.leaving.is_empty()
    }
}

/// **The connection to the serving node** (`light-client-requirements.md`
/// §4; UX-012): detached, attached and to whom, reconnecting, lost and why.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", derive(uniffi::Enum))]
pub enum Connection {
    /// No active session to any serving node.
    Detached,
    /// Attached to a serving node.
    Attached {
        /// Keyhash of the node currently serving this session.
        serving: Keyhash,
        /// `true` when attached to the primary serving node (mode 0), `false` on sibling failover.
        primary: bool,
    },
    /// Re-establishing a dropped session.
    Reconnecting {
        /// Keyhash of the node being reconnected to.
        from: Keyhash,
    },
    /// Session ended and could not be recovered automatically.
    Lost {
        /// Keyhash of the node whose session was lost.
        from: Keyhash,
        /// Human-readable cause of the loss.
        reason: String,
    },
}

/// **A thread on a subnet's board** (design §14.4;
/// `light-client-requirements.md` §4.5), as the client's pool holds it.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct BoardThread {
    /// The hash of the post that began it, which is its name.
    pub id: Hash32,
    /// Its title, where the post that began it is held.
    pub title: Option<String>,
    /// Who began it, where that post is held.
    pub began_by: Option<Keyhash>,
    /// How many of its posts are held.
    pub posts: u32,
    /// How many of those the person has not been shown: the client's own
    /// count, which no node is told.
    pub unread: u32,
    /// The date of the newest, in seconds.
    pub latest: u64,
}

/// **A post on a subnet's board**, as its writer signed it and this
/// client checked it.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct BoardPost {
    /// The hash it is known by.
    pub hash: Hash32,
    /// The thread it is in.
    pub thread: Hash32,
    /// Who wrote it, on the signature's word.
    pub writer: Keyhash,
    /// The alias the writer gave with it. Display only, never matched.
    pub alias: Option<String>,
    /// Whether this client wrote it.
    pub mine: bool,
    /// The words.
    pub text: String,
    /// Its date, read as no later than when it reached this client.
    pub written_at: u64,
    /// **Its reach, read from where this client stands** [author,
    /// 2026-10-27]: levels up.
    pub up: u32,
    /// And levels down.
    pub down: u32,
    /// Whether the person has been shown it.
    pub read: bool,
}

/// **What a resource answered a request with**, as the kernel read it
/// (`light-client-requirements.md` §8): whether anything was delivered,
/// and what, where it was.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct ResourceAnswer {
    /// 0 delivered, 1 refused, 2 unavailable, 3 malformed, 4 no subtree
    /// acknowledgement, 5 no matching role.
    pub status: u64,
    /// The application's answer, **read by the kernel and not above the
    /// boundary**, where one was delivered and could be read.
    pub page: Option<ResourcePage>,
    /// Why the delivered message could not be read, where it could not.
    /// A shell shows this and renders nothing.
    pub unreadable: Option<String>,
    /// **A typed ask of this client** (`light-client-requirements.md`
    /// §8.1), where the resource answered with one instead of a page: read
    /// by the kernel, held under its number, and put to the person by the
    /// shell as a question.
    pub ask: Option<UtilityAsk>,
}

/// **What a resource asked of this client**, read by the kernel and shown
/// whole: the utility, its purpose and retention in the resource's own
/// words, and what the utility needs. The resource and node are the ones
/// the answer goes back to; a shell shows them and cannot change them.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct UtilityAsk {
    /// The number the answer names.
    pub id: u64,
    /// The utility: `scan`, `capture`, `location`, `check-in`, `tag`,
    /// `sign`, `live`, `notify`, `export`, `import`.
    pub utility: String,
    /// What it is for, in the resource's words.
    pub purpose: String,
    /// How long the resource says it keeps the result.
    pub retention: String,
    /// The resource that asked.
    pub resource: Keyhash,
    /// The node that served it.
    pub node: Keyhash,
    /// `sign`: the exact bytes to be approved and signed.
    pub payload: Option<Vec<u8>>,
    /// `location`: the geohash length asked for.
    pub precision: Option<u8>,
    /// `scan`, `capture`, `import`: the media types the resource takes.
    pub media: Vec<String>,
    /// `check-in`, `tag`: the channel the resource minds.
    pub channel: Option<String>,
    /// `live`: the seconds asked for.
    pub seconds: Option<u64>,
}

/// **What a client may show of a resource's answer**
/// (`light-client-requirements.md` §8).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", derive(uniffi::Enum))]
pub enum PageShape {
    /// `text/html`: a page, for the frame.
    Page,
    /// `text/plain`: text, which is not a page and takes no frame.
    Text,
    /// Anything else, and anything undeclared: named to the person rather
    /// than rendered. **Nothing is sniffed** — a body inspected to find out
    /// what it is arrives as something nobody agreed to see.
    Other,
}

/// A resource's answer, parsed out of the one HTTP/1.1 message
/// `wire-format.md` §11 carries.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct ResourcePage {
    /// The application's own HTTP status — **not** the answer's, which
    /// says whether anything was delivered at all.
    pub http_status: u32,
    /// The declared media type, lower-cased and without parameters, or
    /// none where the resource declared none.
    pub media: Option<String>,
    /// The declared charset, lower-cased, where there was one.
    pub charset: Option<String>,
    /// What may be shown of it.
    pub shape: PageShape,
    /// The page's own `content-security-policy`, as the resource sent it:
    /// a frame hands it to the engine, so the page runs under the policy
    /// its author wrote.
    pub policy: Option<String>,
    /// **Whether the page declares that it runs script**: its policy names
    /// `script-src` (`light-client-requirements.md` §8) [author,
    /// 2026-11-15]. A shell runs none without this, and puts it to the
    /// person once per resource with it.
    pub runs_script: bool,
    /// The body as it arrived.
    pub body: Vec<u8>,
}

/// **One infrastructure instance this identity administers**
/// (`light-client-requirements.md` §10).
///
/// Every piece of per-droplet state — its address, subnet, label, cloud
/// provider and remote id, runner version, published endpoint, ASN/zone,
/// pinned SSH host key, pending enrolment token, and last upkeep timestamp —
/// lives in one row inside `ClientStore::operator_instances` so destroying
/// or forgetting a droplet removes every trace atomically and travels in
/// encrypted backups [bench, 2026-11-30].
#[derive(Clone, Default, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct OperatorInstance {
    /// Machine address (`host` or `host:port`) used to reach its SSH surface.
    pub at: String,
    /// Subnet hex (64 lower-case hex digits) it serves, or `None` for the
    /// operator's own rooted line or an unassigned instance.
    pub subnet: Option<String>,
    /// Human-readable label shown in the operator list.
    pub label: String,
    /// Cloud provider key (e.g. `"digitalocean"`, `"hetzner"`), or empty if
    /// manually enrolled.
    pub provider: String,
    /// Provider-assigned machine identifier, or empty if manually enrolled.
    pub remote_id: String,
    /// Package-runner version installed on the host, or `0` if unknown.
    pub runner: u32,
    /// Whether the instance serves no subnet yet.
    pub unassigned: bool,
    /// Published QUIC endpoint (`host:port`), or empty if unnamed.
    pub endpoint: String,
    /// Provider autonomous system number, where known.
    pub asn: Option<u64>,
    /// Provider region/zone slug, or empty if unknown.
    pub zone: String,
    /// Pinned OpenSSH host public key line (`ssh-ed25519 <base64>`).
    pub host_key: Option<String>,
    /// Pending enrolment token (64 hex chars), cleared once enrolment lands.
    pub token: Option<String>,
    /// Last upkeep visit timestamp in milliseconds since the Unix epoch.
    pub visited_ms: u64,
}

impl std::fmt::Debug for OperatorInstance {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OperatorInstance")
            .field("at", &self.at)
            .field("subnet", &self.subnet)
            .field("label", &self.label)
            .field("provider", &self.provider)
            .field("remote_id", &self.remote_id)
            .field("runner", &self.runner)
            .field("unassigned", &self.unassigned)
            .field("endpoint", &self.endpoint)
            .field("asn", &self.asn)
            .field("zone", &self.zone)
            .field("host_key", &self.host_key)
            .field("token", &self.token.as_ref().map(|_| "[redacted]"))
            .field("visited_ms", &self.visited_ms)
            .finish()
    }
}

/// **Which noun changed**, for a client keeping a copy in step with the
/// kernel [author, 2026-10-29: update logic that keeps them in sync].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "ffi", derive(uniffi::Enum))]
pub enum Noun {
    /// Contact list and per-contact metadata.
    Contacts,
    /// Subnets this identity participates in.
    Subnets,
    /// Authority lines held by this identity.
    Lines,
    /// Known infrastructure node instances.
    Instances,
    /// Catalog resources reachable by this identity.
    Resources,
    /// Published member and subnet profiles.
    Profiles,
    /// Serving-node connection state.
    Connection,
    /// Finalised Proof-of-Presence meetings.
    Meetings,
    /// Subnet board threads and posts.
    Board,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn how_round_trips_the_wires_numbers_and_refuses_the_rest() {
        for n in 0..8 {
            assert_eq!(How::of(n).map(|h| h as u64), Some(n));
        }
        assert_eq!(How::of(8), None);
    }
}
