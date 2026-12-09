//! What a node holds and decides from: its own identity and position, the
//! topology table, the topology store, the memo table, and the sessions it
//! has.  Every field is this node's own view; nothing here is shared
//! (design §15.1).

use crate::Keyhash;
use rhtn_archive::chain::Archive;
use rhtn_archive::topology::Table;
use rhtn_archive::tx::Locator;
use rhtn_crypto::{Identity, SigningIdentity};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use crate::resolution::LocatorStore;
use crate::store::{Horizon, TopologyStore};
use rhtn_policy::{Policy, ReferenceMetric};

/// One subordinate slot under this node's own position: the child index a
/// memo names, with the occupant and the timestamp that put them there
/// (`wire-format.md` §10.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Slot {
    /// Who holds the slot, where anyone does.
    pub occupant: Option<Keyhash>,
    /// When they took it.
    pub timestamp: u64,
}

/// A node's own state above the session.
/// A source of the time, in seconds since the epoch.
pub type Clock = Arc<dyn Fn() -> u64 + Send + Sync>;

/// A node's own view of where it sits and what it holds. **Its own and
/// nobody else's**: nothing here is shared state.
pub struct NodeView {
    /// This node's own identity, the public half: what it is named by and
    /// what its `KeyMaterial` is.
    pub public: Identity,
    /// The seed, where this node holds it.  An instance holds none (design
    /// §23.3): what advances its operator's archive, a countersignature or
    /// a disavowal, is signed on the operator's device and never here, and
    /// its endpoint record and anchor entry arrive operator-signed as
    /// configuration.
    pub signer: Option<Arc<SigningIdentity>>,
    /// The delegated credential this node runs under, where it is an
    /// instance (design §23.3): what signs its acknowledgements and
    /// attestations, and what it pushes as each credential comes into
    /// force (`wire-format.md` §8.2, §10.1).
    pub credential: Option<Arc<rhtn_transport::tls::Credential>>,
    /// The `not_before` of the credential last pushed, so each is pushed once.
    pub pushed_credential: Option<u64>,
    /// The standing acknowledgement policy (design §11.2.1,
    /// `infra-client-requirements.md` §10.1): whether to acknowledge an
    /// adoption of `node` under `patron`, one of this node's subordinates.
    /// None issues nothing.
    pub ack_policy: Option<rhtn_archive::topology::AckPolicy>,
    /// This node's own position in its primary subnet; its anchor names
    /// the subnet a memo may travel in (`wire-format.md` §10.2).
    pub position: Locator,
    /// This node's position in every other subnet it is bound in, by
    /// anchor (design §3.1.1: one node, several bindings, each its own).
    pub positions: BTreeMap<Keyhash, Locator>,
    /// The verified bindings.
    pub table: Table,
    /// What it holds of the topology.
    pub store: TopologyStore,
    /// **Where rows asserted about this horizon are kept**
    /// ([`crate::horizon`]), so a row an attached client asserts survives
    /// a restart. `None` keeps nothing, and the assertion is refused
    /// rather than taken into a table that would forget it [2026-11-04].
    pub horizon_dir: Option<std::path::PathBuf>,
    /// Locators this node holds for other parties (`wire-format.md` §2.3).
    pub locators: LocatorStore,
    /// Staples handed over with introductions, by subject (design §12.6.5).
    pub staples: BTreeMap<Keyhash, Vec<u8>>,
    /// The node keys this node holds for the identities it serves
    /// (`wire-format.md` §7.8).
    pub node_keys: crate::node_keys::NodeKeyService,
    /// The profiles this node holds and serves (`wire-format.md` §7.11).
    pub profiles: crate::profiles::ProfileStore,
    /// Node-hosted custom WebP emoji and stickers (Request Type 18).
    pub emoji: crate::emoji::EmojiStore,
    /// The wake endpoints this node holds for the clients it serves
    /// (design §14.1.5).
    pub wake: crate::wake::WakeRegister,
    /// **Doorbells owed** (design §14.1.5; `infra-client-requirements.md`
    /// §6.1): the endpoint of each client a relay was taken for while the
    /// client held no session here, one entry per arrival, drained by
    /// whoever posts ([`NodeView::take_rings`]).  Behind its own lock so
    /// the relay path, which reads the view, can add to it; rung by
    /// [`NodeView::bell`].  Nothing of a ring is logged or stored.
    pub rings: std::sync::Mutex<Vec<crate::wake::Endpoint>>,
    /// Rung once per doorbell owed, for a poster that waits on it.
    pub bell: Arc<tokio::sync::Notify>,
    /// Rung when a `rhtn/1:members` resource gains a granted member lacking
    /// a `KIND_OWN` profile alias or when a new infrastructure endpoint arrives,
    /// prompting a background profile fetch pass.
    pub profiles_sync: Arc<tokio::sync::Notify>,
    /// The catalog this node answers from (`wire-format.md` §6).
    pub catalog: crate::catalog::CatalogService,
    /// The resources this node hosts or brokers, their role tables and
    /// hosted sessions (`wire-format.md` §11).
    pub resources: crate::resources::Gateway,
    /// The directive plane of the resources this node hosts: their
    /// relationships, what each has been handed and what each emitted
    /// ([`crate::federation`]).
    pub federation: crate::federation::Federation,
    /// This node's own archive, which its disavowals advance.
    pub archive: Archive,
    /// `slot -> occupant`, this node's own subordinate slots.
    pub slots: BTreeMap<u64, Slot>,
    /// `(patron, slot) -> occupant`: the memo table, optional by
    /// `wire-format.md` §10.2.2 and kept here.
    pub memo_table: BTreeMap<(Keyhash, u64), Slot>,
    /// Whether this node keeps a memo table at all (`wire-format.md`
    /// §10.2.2: optional, and detection degrades gracefully without one).
    pub keeps_memo_table: bool,
    /// The position each patron in the memo table last gave for itself:
    /// what a downward memo descends by (`wire-format.md` §10.2.4).
    pub memo_positions: BTreeMap<Keyhash, Locator>,
    /// **The shape of this node's downline, by position** (design §15.2.2;
    /// `wire-format.md` §10.2.5): required where the memo table is
    /// optional, and holding nobody's identity.
    pub downline: crate::downline::Downline,
    /// **What this node's lookups show of the rest of its subnet** (design
    /// §15.2.3): passive, assumed stale and incomplete, and read by no
    /// resolution.
    pub local_map: crate::local_map::LocalMap,
    /// When this node first said of itself that it runs, this run: what
    /// dates the memo that says so (`wire-format.md` §10.2), the same each
    /// time it is sent so that a repeat is one a table already holds.
    pub node_since: Option<u64>,
    /// **The subnet's board as this node carries it** (design §14.4): the
    /// posts it holds, numbered, with who each was for here.
    pub board: crate::board::Queue,
    /// Where the board's queue is kept across a restart, a file a post;
    /// `None` keeps it in memory alone.
    pub board_dir: Option<std::path::PathBuf>,
    /// Light clients attached to this node (design §14.1.2).
    pub attached: BTreeSet<Keyhash>,
    /// Peering edges (design §6.3): adjacency for the flood, and no part of
    /// the horizon (design §15.1).
    pub peers: BTreeSet<Keyhash>,
    /// The nearest infrastructure node on this node's patron chain, where
    /// this node is not itself infrastructure.
    pub serving_node: Option<Keyhash>,
    /// The node's own clock, read at every decision that needs the time.
    /// A view built for a test holds a fixed clock; a running node installs
    /// its configuration's clock at start, so issuance, outage stamps and
    /// the ladder's intervals all read time that moves.
    pub clock: Clock,
    /// Currency asks this node has sent and not yet had answered, by nonce
    /// (`wire-format.md` §7.1): the reply comes back on the request stream
    /// and settles the ask it names.
    pub asks: BTreeMap<[u8; 16], crate::currency::CurrencyAsk>,
    /// Re-resolutions this node has sent after a conflict and not yet had
    /// answered, by nonce (`wire-format.md` §7.7.3).
    pub repairs: BTreeMap<[u8; 16], crate::resolution::Resolution>,
    /// The trust policy this node computes standing with: the reference
    /// metric unless its operator substitutes one (design §16.1).  Nothing
    /// the node stores or forwards consults it (design §16.4).
    pub policy: Arc<dyn Policy<Keyhash>>,
}

impl NodeView {
    /// A view for `identity` at `position`.
    pub fn new(identity: Arc<SigningIdentity>, position: Locator) -> Self {
        let public = identity.public.clone();
        Self::build(public, Some(identity), None, position)
    }

    /// A node running under a delegated credential and no seed (design
    /// §23.3).
    pub fn delegated(
        public: Identity,
        credential: Arc<rhtn_transport::tls::Credential>,
        position: Locator,
    ) -> Self {
        Self::build(public, None, Some(credential), position)
    }

    fn build(
        public: Identity,
        signer: Option<Arc<SigningIdentity>>,
        credential: Option<Arc<rhtn_transport::tls::Credential>>,
        position: Locator,
    ) -> Self {
        let me = public.keyhash;
        let mut table = Table::with_me(me);
        table.mark_infra(me);
        NodeView {
            public,
            signer,
            credential,
            pushed_credential: None,
            ack_policy: None,
            position,
            positions: BTreeMap::new(),
            table,
            store: TopologyStore::new(),
            horizon_dir: None,
            locators: LocatorStore::new(),
            staples: BTreeMap::new(),
            node_keys: crate::node_keys::NodeKeyService::default(),
            profiles: crate::profiles::ProfileStore::default(),
            emoji: crate::emoji::EmojiStore::default(),
            wake: crate::wake::WakeRegister::new(),
            rings: std::sync::Mutex::new(Vec::new()),
            bell: Arc::new(tokio::sync::Notify::new()),
            profiles_sync: Arc::new(tokio::sync::Notify::new()),
            catalog: crate::catalog::CatalogService::default(),
            resources: crate::resources::Gateway::default(),
            federation: crate::federation::Federation::default(),
            archive: Archive::new(me),
            slots: BTreeMap::new(),
            memo_table: BTreeMap::new(),
            keeps_memo_table: true,
            memo_positions: BTreeMap::new(),
            downline: crate::downline::Downline::new(),
            local_map: crate::local_map::LocalMap::new(),
            node_since: None,
            board: crate::board::Queue::new(crate::board::QUEUE_BYTES),
            board_dir: None,
            attached: BTreeSet::new(),
            peers: BTreeSet::new(),
            serving_node: None,
            clock: Arc::new(|| 1_800_000_000),
            asks: BTreeMap::new(),
            repairs: BTreeMap::new(),
            policy: Arc::new(ReferenceMetric::default()),
        }
    }

    /// What signs this node's acknowledgements: the delegated key where it
    /// runs as an instance, its identity's classical member otherwise
    /// (`wire-format.md` §7.5); nothing where it holds neither.
    pub fn ack_signer(&self) -> Option<Arc<dyn rhtn_crypto::signer::Sign1 + Send + Sync>> {
        if let Some(c) = &self.credential {
            return Some(Arc::new(c.signer()));
        }
        self.signer
            .clone()
            .map(|s| s as Arc<dyn rhtn_crypto::signer::Sign1 + Send + Sync>)
    }

    /// **A relay was taken for `client`'s `device`**: where the client is
    /// away and holds a live endpoint, one doorbell is owed, the device's
    /// own endpoint first and any of the client's otherwise.  A client
    /// with a session here gets the message on it and no ring.  Whether a
    /// ring was owed.
    pub fn ring_for(&self, client: &Keyhash, device: &[u8; 32], away: bool) -> bool {
        if !away {
            return false;
        }
        let now = self.now();
        let Some(e) = self
            .wake
            .doorbell_for(client, device, now)
            .or_else(|| self.wake.doorbell(client, now))
        else {
            return false;
        };
        if let Ok(mut r) = self.rings.lock() {
            r.push(e.clone());
        }
        self.bell.notify_one();
        true
    }

    /// The doorbells owed since the last drain, in arrival order.
    pub fn take_rings(&self) -> Vec<crate::wake::Endpoint> {
        self.rings
            .lock()
            .map(|mut r| std::mem::take(&mut *r))
            .unwrap_or_default()
    }

    /// The time now, by this node's clock.
    pub fn now(&self) -> u64 {
        (self.clock)()
    }

    /// Fix the clock at `t`: what a test or a simulation does to move time.
    /// A running node's clock is its configuration's, installed at start.
    pub fn set_now(&mut self, t: u64) {
        self.clock = Arc::new(move || t);
    }

    /// This node's own identity.
    pub fn me(&self) -> Keyhash {
        self.public.keyhash
    }

    /// **The subtree beneath this node, as far as this node can see it**
    /// [author, 2026-10-26]: the nodes at or below it over open bindings,
    /// the light clients attached to it, and every occupant the memo
    /// table has accumulated, counted once each and without this node
    /// itself.  It is what an anchor entry claims, and what a changed
    /// count obliges the operator's client to re-sign
    /// (`infra-client-requirements.md` §4.4).
    ///
    /// **It is a floor rather than a census, and deliberately.** A node
    /// stores topology for its two-edge ball (design §15.1), and the
    /// memo table that would cover the whole subtree is optional —
    /// §15.2.1: "the table is optional and detection degrades
    /// gracefully" — so what this counts is what passed through or was
    /// stored, which is at most the subtree and never more.  Design
    /// §12.2 wants the number for anchor status, where S "estimates
    /// which ancestors are likely to be *widely cached*" and hysteresis
    /// absorbs the error, so an entry carrying a floor understates a
    /// node's reach rather than overstating it.
    pub fn subtree_seen(&self) -> u64 {
        let me = self.me();
        let mut below: BTreeSet<Keyhash> = BTreeSet::new();
        let mut walked: BTreeSet<Keyhash> = BTreeSet::new();
        let mut stack = vec![me];
        while let Some(n) = stack.pop() {
            if !walked.insert(n) {
                continue;
            }
            for s in self.table.subordinates(&n) {
                below.insert(s);
                stack.push(s);
            }
        }
        below.extend(self.attached.iter().copied());
        below.extend(self.memo_table.values().filter_map(|s| s.occupant));
        below.remove(&me);
        below.len() as u64
    }

    /// The subnet this node sits in: its own locator's anchor.
    pub fn anchor(&self) -> Keyhash {
        self.position.anchor
    }

    /// This node's patron, where it has one.  A node bound under several
    /// patrons has one per subnet; this is the primary subnet's, and
    /// `patron_in` picks by anchor.
    pub fn patron(&self) -> Option<Keyhash> {
        self.patron_in(&self.anchor())
    }

    /// The patron of this node's binding in the subnet `anchor` names,
    /// falling back to any patron where no binding records its anchor.
    pub fn patron_in(&self, anchor: &Keyhash) -> Option<Keyhash> {
        let me = self.me();
        let open: Vec<_> = self
            .table
            .bindings()
            .iter()
            .filter(|b| b.node == me && b.open())
            .collect();
        open.iter()
            .find(|b| b.anchor.as_ref() == Some(anchor))
            .or_else(|| open.first())
            .map(|b| b.patron)
    }

    /// This node's own position in the subnet `anchor` names.
    pub fn position_in(&self, anchor: &Keyhash) -> Option<&Locator> {
        if self.position.anchor == *anchor {
            Some(&self.position)
        } else {
            self.positions.get(anchor)
        }
    }

    /// Every anchor this node has a position under.
    pub fn anchors(&self) -> Vec<Keyhash> {
        let mut out = vec![self.position.anchor];
        out.extend(self.positions.keys().copied());
        out
    }

    /// Whether this node has no patron in the subnet it acts in.
    ///
    /// **A question, not the rule.** Rootward forwarding does stop at a
    /// root (`wire-format.md` §10.2), and what stops it is
    /// [`NodeView::send_memo`] finding no patron to send to — not a caller
    /// consulting this first. Reading the comment the other way would have
    /// somebody add the check that is already there.
    pub fn is_root(&self) -> bool {
        self.patron().is_none()
    }

    /// design §15.1's `h_store`: the storage rule's question, answered from
    /// this node's own table (`wire-format.md` §10.1.1).
    pub fn in_h_store(&self, subject: &Keyhash) -> bool {
        self.within(subject, 2)
    }

    /// Record a subordinate in a slot, as this node's own row.
    pub fn set_slot(&mut self, slot: u64, occupant: Option<Keyhash>, timestamp: u64) {
        self.slots.insert(
            slot,
            Slot {
                occupant,
                timestamp,
            },
        );
        // the downline table's first level is this row (design §15.2.2)
        if let Ok(slot) = u8::try_from(slot) {
            self.downline
                .settle(&[], slot, occupant.is_some(), timestamp);
        }
    }

    /// Which slot `occupant` holds, where it holds one.
    pub fn slot_of(&self, occupant: &Keyhash) -> Option<u64> {
        self.slots
            .iter()
            .find(|(_, s)| s.occupant.as_ref() == Some(occupant))
            .map(|(k, _)| *k)
    }

    /// **What an attach by `occupant` is answered with** (`wire-format.md`
    /// §8.2 field 7): the newest adoption that placed it under this node,
    /// while it holds a slot here. A departure empties the slot, and a
    /// party that left is not told it is still here.
    ///
    /// **And a member this node serves from above is handed theirs**
    /// [author, 2026-11-25]: one whose patron holds a slot here and runs
    /// no node, so that nobody else is there to say it. The record is that
    /// patron's and the member's own, kept here as the record in force
    /// for their relationship. Nothing where two such patrons are open in
    /// the table: one position is what this says, and it does not choose.
    pub fn placement_of(&self, occupant: &Keyhash) -> Option<Vec<u8>> {
        let me = self.me();
        if self.slot_of(occupant).is_some() {
            return self.store.placement_of(&me, occupant);
        }
        if *occupant == me {
            return None;
        }
        let mut above = self
            .table
            .patrons(occupant)
            .into_iter()
            .filter(|p| self.slot_of(p).is_some() && !self.table.is_infra(p));
        let (Some(patron), None) = (above.next(), above.next()) else {
            return None;
        };
        self.store.placement_of(&patron, occupant)
    }

    /// The child index an adoption under this node assigns: the last nibble
    /// of the subordinate's locator path, under this node's own path
    /// (`wire-format.md` §2.1, §10.2).
    pub fn slot_from(loc: &Locator) -> Option<u64> {
        if loc.nibbles == 0 {
            return None;
        }
        let i = (loc.nibbles - 1) as usize;
        let byte = *loc.path.get(i / 2)?;
        Some(if i.is_multiple_of(2) {
            (byte >> 4) as u64
        } else {
            (byte & 0x0f) as u64
        })
    }

    /// Wake the background profile-population task if any member holding
    /// `connect` on a hosted resource importing `rhtn/1:members` still lacks
    /// a cached `KIND_OWN` display alias.
    pub fn notify_profiles_sync_if_needed(&self) {
        if self
            .resources
            .granted_member_identities()
            .iter()
            .any(|m| self.profiles.alias_for(m, None).is_none())
        {
            self.profiles_sync.notify_one();
        }
    }

    /// This node's primary subnet `Txid` (never the root's `Keyhash`), derived
    /// from its own position, its stored adoption records, or any secondary
    /// position held.
    pub fn primary_subnet(&self) -> Option<crate::Txid> {
        self.position
            .subnet
            .or_else(|| {
                self.store
                    .adoption_subnets_for(&self.me())
                    .into_iter()
                    .next()
            })
            .or_else(|| self.positions.values().find_map(|l| l.subnet))
    }

    /// Candidate subnet `Txid`s to query for `member`'s `KIND_OWN` profile,
    /// ordered most-specific first and capped at 6.
    pub fn known_subnets_for(&self, member: &Keyhash) -> Vec<crate::Txid> {
        let mut out: Vec<crate::Txid> = Vec::new();
        let mut push = |s: crate::Txid| {
            if out.len() < 6 && !out.contains(&s) {
                out.push(s);
            }
        };
        for s in self.store.adoption_subnets_for(member) {
            push(s);
        }
        for s in self.locators.subnets_of(member) {
            push(s);
        }
        if let Some(s) = self.primary_subnet() {
            push(s);
        }
        for l in self.positions.values() {
            if let Some(s) = l.subnet {
                push(s);
            }
        }
        for s in self.profiles.subnets() {
            push(s);
        }
        out
    }

    /// Candidate infrastructure nodes to ask for `member`'s `KIND_OWN` profile
    /// (`wire-format.md` §7.11), ordered closest to `member` first, excluding
    /// this node itself and capped at 8.
    pub fn profile_sources_for(&self, member: &Keyhash) -> Vec<Keyhash> {
        let me = self.me();
        let mut out: Vec<Keyhash> = Vec::new();
        let mut push = |k: Keyhash| {
            if k != me && out.len() < 8 && !out.contains(&k) {
                out.push(k);
            }
        };
        // 1. The member itself if it runs an infrastructure node.
        if self.store.endpoint(member).is_some() {
            push(*member);
        }
        // 2. Infrastructure nodes on the member's patron chain (serving node
        //    first, then ancestors up to 4 hops).
        let mut visited: BTreeSet<Keyhash> = BTreeSet::from([*member]);
        let mut frontier: Vec<Keyhash> = vec![*member];
        for _ in 0..4 {
            let mut next = Vec::new();
            for cur in frontier {
                for patron in self.table.patrons(&cur) {
                    if !visited.insert(patron) {
                        continue;
                    }
                    if self.store.endpoint(&patron).is_some() || self.serving_node == Some(patron) {
                        push(patron);
                    }
                    next.push(patron);
                }
            }
            if next.is_empty() {
                break;
            }
            frontier = next;
        }
        // 3. This node's own serving node, siblings, and peers.
        if let Some(s) = self.serving_node {
            push(s);
        }
        for s in self.table.siblings(&me) {
            if self.store.endpoint(&s).is_some() {
                push(s);
            }
        }
        for &p in &self.peers {
            if self.store.endpoint(&p).is_some() {
                push(p);
            }
        }
        // 4. Any other known infrastructure node in our horizon.
        for pub_node in self.store.publishers() {
            push(pub_node);
        }
        out
    }
}

/// A node's own distance, over adoption and sibling edges (design §15.1).
/// A serving node also holds its whole light-client subtree
/// (design §12.6.1), so an attached client is inside it whatever the walk
/// says.
impl Horizon for NodeView {
    fn within(&self, x: &Keyhash, h: usize) -> bool {
        let me = self.me();
        x == &me || self.attached.contains(x) || self.table.horizon(&me, h).contains(x)
    }
}
