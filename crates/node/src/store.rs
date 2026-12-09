//! The topology store: what a node holds, and the identities by which it
//! decides an object is a duplicate (`wire-format.md` §10.1.1, §10.1.2).
//!
//! The store is the seen-set.  There is no suppression cache beside it, and
//! §10.1.2 says there should not be.

pub use rhtn_archive::endpoint::{EndpointRecord, Line};
use rhtn_archive::record::{Record, SigStatus};
use rhtn_archive::tx::*;
use rhtn_archive::{Keyhash, Txid};
use rhtn_crypto::Identity;
use rhtn_crypto::verify::{self, Delegation, Failure, Lookup};
use std::collections::{BTreeMap, BTreeSet};

/// `TopologyPush` field 1 (`wire-format.md` §10.1): the one wrapper field.
pub const KIND_TRANSACTION: u64 = 0;
/// A held endpoint record (`wire-format.md` §7.6).
pub const KIND_ENDPOINT_RECORD: u64 = 1;
/// A `Delegation` (`wire-format.md` §8.2): current state, one per
/// delegating keyhash, the newest by `not_before` [author, 2026-09-21].
pub const KIND_DELEGATION: u64 = 2;
/// A `SubtreeAck` (`wire-format.md` §7.5): state that lapses with the
/// relationship it acknowledges, one per (adoption, grandpatron)
/// [author, 2026-09-22].
pub const KIND_SUBTREE_ACK: u64 = 3;

/// The identities a holder pins, and the delegations its store keeps: the
/// lookup a record signed under a delegated key is verified against
/// (`wire-format.md` §7.5, §7.1).
pub struct Known<'a, L: Lookup + ?Sized> {
    /// The identities this node has pinned.
    pub ids: &'a L,
    /// What it holds of the topology.
    pub store: &'a TopologyStore,
}

impl<L: Lookup + ?Sized> Lookup for Known<'_, L> {
    fn identity(&self, keyhash: &[u8]) -> Option<&Identity> {
        self.ids.identity(keyhash)
    }
    fn delegated_key(&self, keyhash: &[u8]) -> Option<[u8; 32]> {
        let kh: [u8; 32] = keyhash.try_into().ok()?;
        self.store.delegation(&kh).map(|d| d.key)
    }
}

/// The receiver's own view of distance, which is the only thing the
/// storage rule consults (`wire-format.md` §10.1.1, design §15.1).
pub trait Horizon {
    /// Whether `x` lies within `h` adoption-or-sibling edges of this node.
    fn within(&self, x: &Keyhash, h: usize) -> bool;
}

/// Whether the storage rule takes this transaction: its subject's position,
/// as the transaction establishes it, falls within the receiver's `h_store`
/// (`wire-format.md` §10.1.1).
///
/// An adoption's subject sits one edge below the patron it names, so a
/// patron within h-1 puts the subject within h — which is what makes a new
/// member's arrival flood at all.  Reading the *issuer* as the subject would
/// put a patron's adoption of a distant node in range of everyone near the
/// patron, which is not whose neighbourhood changed.
pub fn stores(rec: &Record, hz: &dyn Horizon) -> bool {
    const H: usize = 2;
    match rec.tx_type {
        TYPE_PEERING => subjects(rec).iter().any(|s| hz.within(s, H)),
        TYPE_ADOPTION | TYPE_DEPARTURE | TYPE_DISAVOWAL | TYPE_REISSUE => {
            let subject_here = subjects(rec).iter().any(|s| hz.within(s, H));
            let counterparty = match rec.tx_type {
                TYPE_DISAVOWAL => rec.field_hash(1),
                _ => rec.field_hash(2),
            };
            subject_here || counterparty.is_some_and(|p| hz.within(&p, H - 1))
        }
        _ => false,
    }
}

/// The node whose position a topology transaction changes (`wire-format.md`
/// §10.1.1).  A peering has two, so the object is in range if either is.
pub fn subjects(rec: &Record) -> Vec<Keyhash> {
    match rec.tx_type {
        TYPE_ADOPTION | TYPE_DEPARTURE | TYPE_REISSUE => rec.field_hash(1).into_iter().collect(),
        TYPE_DISAVOWAL => rec.field_hash(2).into_iter().collect(),
        TYPE_PEERING => [rec.field_hash(1), rec.field_hash(2)]
            .into_iter()
            .flatten()
            .collect(),
        _ => Vec::new(),
    }
}

/// **The relationship a record states something of**, as `(member,
/// patron)`: an adoption's, a departure's, a disavowal's, a series
/// reissue's.  Of the first three a node keeps one current record per
/// relationship, as proof of where that identity stands
/// (`infra-client-requirements.md` §4.3) [author, 2026-11-25]; a series
/// reissue is never one, and is named here so that whatever is about a
/// relationship and not in force is told apart from what is about none.
pub fn relationship(rec: &Record) -> Option<(Keyhash, Keyhash)> {
    match rec.tx_type {
        TYPE_ADOPTION | TYPE_DEPARTURE | TYPE_REISSUE => {
            Some((rec.field_hash(1)?, rec.field_hash(2)?))
        }
        TYPE_DISAVOWAL => Some((rec.field_hash(2)?, rec.field_hash(1)?)),
        _ => None,
    }
}

/// **The two identities a peering joins**, in keyhash order so the pair is
/// one whichever way the record names them.  A node keeps the most recent
/// peering of a pair in its horizon as it keeps an adoption in force
/// (`infra-client-requirements.md` §4.3) [author, 2026-11-25].
pub fn peered(rec: &Record) -> Option<(Keyhash, Keyhash)> {
    if rec.tx_type != TYPE_PEERING {
        return None;
    }
    let (a, b) = (rec.field_hash(1)?, rec.field_hash(2)?);
    Some(if a <= b { (a, b) } else { (b, a) })
}

/// Whether a transaction type travels in the topology class at all.
pub fn is_topology_class(tx_type: u64) -> bool {
    matches!(
        tx_type,
        TYPE_ADOPTION | TYPE_DEPARTURE | TYPE_DISAVOWAL | TYPE_PEERING | TYPE_REISSUE
    )
}

/// An object held for a prerequisite: a signer's key material, or a chain
/// proving the series current (`wire-format.md` §10.1.1, §10.1.2).  It
/// enters storage and propagation when the prerequisite arrives.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pending {
    /// Which kind of object is waiting.
    pub kind: u64,
    /// Its bytes.
    pub bytes: Vec<u8>,
    /// Who it came from.
    pub from: Keyhash,
    /// The identity whose key material is missing, where that is the want.
    pub missing_key: Option<Keyhash>,
    /// The series the receiver cannot prove current, where that is the want.
    pub unproved_series: Option<(Keyhash, u32)>,
    /// Whether what is held ends or reduces a relationship, a departure or
    /// a disavowal: what outlasts the reconstructible at the ceiling
    /// (`wire-format.md` §10).
    pub trust_reducing: bool,
}

/// How many objects a node holds for a prerequisite at once.  A DoS
/// ceiling, not a capacity figure (`wire-format.md` §1.3's posture).  The
/// order at the ceiling is ruled (`wire-format.md` §10): an endpoint
/// record, a delegation or a reissue, which gossip or a later locator
/// distribution reconstructs, goes before a departure or a disavowal, and
/// among those the oldest goes first.
pub const PENDING_HELD: usize = 256;

/// What the store decided about an arriving object.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Decision {
    /// Stored, and to be forwarded on every adjacency but the arrival one.
    Stored,
    /// Already held, or superseded by what is held: neither stored nor
    /// forwarded (§10.1.2).
    Duplicate,
    /// The subject lies outside this node's own `h_store` (§10.1.1).
    OutOfStore,
    /// Held for a prerequisite; nothing is forwarded meanwhile (§10.1.1).
    Held(Pending),
    /// Equal `seqno`, different signed contents: the pair is malformed,
    /// neither is current, and the holder re-resolves (§10.1.2).
    Conflict {
        /// Whose records conflict.
        subject: Keyhash,
        /// The sequence number both claim.
        seqno: Seqno,
    },
    /// Well formed, correctly signed, and this node's own table will not
    /// hold it: neither stored nor forwarded.
    ///
    /// **Distinct from `Malformed`**, which says the bytes are wrong.
    /// Nothing is wrong with these bytes; another holder may take them
    /// and be right to. What this says is that *this* node cannot vouch
    /// for the record by storing it (§10.1.2), and so does not pass it on.
    Refused(String),
    /// The bytes do not parse, or the signatures fail.
    Malformed(String),
}

/// An endpoint record this node holds, with what it was taken under.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeldEndpoint {
    /// The record itself.
    pub record: EndpointRecord,
}

/// A delegation held from the topology class, with the bytes it
/// arrived in, forwarded byte-for-byte.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeldDelegation {
    /// The delegation itself.
    pub delegation: Delegation,
    /// Its bytes, which the signature covers.
    pub bytes: Vec<u8>,
}

/// What a node holds of the topology, by the storage rule
/// `wire-format.md` §10.1.1 states. **Its own view and nobody else's**:
/// nothing here is shared, and two nodes of one network hold different
/// stores.
#[derive(Default)]
pub struct TopologyStore {
    /// **The seen-set: what this node stored, by identifier.**  This is
    /// what the forwarding rule consults (`wire-format.md` §10.1.1), and
    /// of a stored transaction that is not the record in force for its
    /// relationship it is all that survives a restart: that it was stored,
    /// and the table it produced (`infra-client-requirements.md` §4.3)
    /// [author, 2026-09-23].
    seen: BTreeMap<Txid, u64>,
    /// **This node's own acts**: the transactions it signed, kept and
    /// replayed because they are its own to keep — a copy of a transaction
    /// sits in the archive of every node party to it
    /// [author, 2026-09-23].  Held apart from the archive, which is a
    /// chain and refuses a record whose predecessors it lacks; what is
    /// wanted here is the act, not the chain.
    own: BTreeMap<Txid, Vec<u8>>,
    /// The bodies of what this node stored, held while the process runs so
    /// the fold can dereference an adoption's evidence and read a peering
    /// or a disavowal's band.  **Never written**: a restart leaves the
    /// seen-set, the topology it produced and the records in force.
    transactions: BTreeMap<Txid, Record>,
    /// **The record in force for each relationship the table holds, and
    /// nothing behind it** [author, 2026-11-25]: the adoption that opened
    /// it or, once it has ended, the departure or disavowal that ended it
    /// in that adoption's place, for as long as either party to it is
    /// within this node's horizon.  Kept across a restart as proof of where an identity
    /// stands, whoever signed it.  **Not what the table is made from**:
    /// the table is the reference and this is never folded
    /// (`infra-client-requirements.md` §4.3).  A record this node signed
    /// is among its own acts and not repeated here.
    kept: BTreeMap<Txid, Record>,
    /// One endpoint record per subject per series (`wire-format.md` §7.6:
    /// one record per patron relationship).
    endpoints: BTreeMap<(Keyhash, u32), HeldEndpoint>,
    /// `(subject, series, counter)` pairs retired by a conflict: neither
    /// content is current and nothing further is forwarded for the pair.
    conflicts: BTreeSet<(Keyhash, u32, u32)>,
    pending: Vec<Pending>,
    /// Series this node has been shown a chain for, by subject.
    proved_series: BTreeSet<(Keyhash, u32)>,
    /// Presence records, which the topology class does not carry.
    presence: BTreeMap<Txid, Vec<u8>>,
    /// One delegation per delegating keyhash, the newest by `not_before`
    /// (`wire-format.md` §10.1.1): current state, never a history of keys.
    delegations: BTreeMap<Keyhash, HeldDelegation>,
    /// The acknowledgements held, by (adoption, grandpatron): what is
    /// forwarded and replayed, kept while the table holds them.
    acks: BTreeMap<(Txid, Keyhash), Vec<u8>>,
    /// A ceiling in place of `PENDING_HELD`, set only by
    /// `with_pending_ceiling_for_tests`; `None` is the production
    /// ceiling.  Not persisted: a loaded store holds the constant.
    pending_ceiling: Option<usize>,
}

impl TopologyStore {
    /// An empty store.
    pub fn new() -> Self {
        Self::default()
    }

    /// A store whose pending ceiling is `n` in place of `PENDING_HELD`.
    /// **For the gate's tests only**: the order at the ceiling is the
    /// same at eight as at 256, and a test that fills the production
    /// ceiling signs and verifies hundreds of records to reach it.  Never
    /// for a deployment, whose ceiling is the constant; the
    /// production-size tests stay in the suite as ignored load tests.
    pub fn with_pending_ceiling_for_tests(n: usize) -> Self {
        assert!(n > 0, "a pending ceiling of zero holds nothing");
        TopologyStore {
            pending_ceiling: Some(n),
            ..Default::default()
        }
    }

    /// The ceiling on what is held for a prerequisite: `PENDING_HELD`,
    /// unless the store was built by `with_pending_ceiling_for_tests`.
    pub fn pending_ceiling(&self) -> usize {
        self.pending_ceiling.unwrap_or(PENDING_HELD)
    }

    /// Whether the store already holds `t`.
    pub fn holds_txid(&self, t: &Txid) -> bool {
        self.seen.contains_key(t)
    }

    /// The transaction at `t`, where the store holds it.
    pub fn transaction(&self, t: &Txid) -> Option<&Record> {
        self.transactions.get(t)
    }

    /// Every transaction held.
    pub fn transactions(&self) -> impl Iterator<Item = &Record> {
        self.transactions.values()
    }

    /// The seen-set in fold order: what this node stored, by effective
    /// time and identifier (`infra-client-requirements.md` §4.3).  This is
    /// what the derived view's watermark is taken over, so the view can
    /// still say whether it accounts for the store when the acts
    /// themselves are gone.
    /// Drop from this node's own acts anything it did not sign: what a
    /// load takes in bulk, before the identity is known, and keeps there
    /// only where it is this node's own (`infra-client-requirements.md`
    /// §4.3).  Returns how many were dropped.
    pub fn prune_own(&mut self, me: &Keyhash) -> usize {
        let before = self.own.len();
        self.own
            .retain(|_, b| Record::parse(b).is_ok_and(|r| r.signers.contains(me)));
        before - self.own.len()
    }

    /// Keep a transaction this node signed, as a party to it.
    pub fn keep_own(&mut self, txid: Txid, bytes: Vec<u8>) {
        self.own.insert(txid, bytes);
    }

    /// **Hold, for the relationship of `member` under `patron`, the
    /// records `in_force` and no other**: whatever else was kept of that
    /// relationship goes, and each one named is taken from what this run
    /// stored where it is not already kept or this node's own act.  One
    /// whose body is not in hand is not kept, which is what a record taken
    /// in an earlier run and superseded since comes to.
    pub fn keep_in_force(&mut self, member: &Keyhash, patron: &Keyhash, in_force: &[Txid]) {
        let pair = Some((*member, *patron));
        self.kept
            .retain(|t, r| relationship(r) != pair || in_force.contains(t));
        for t in in_force {
            if !self.kept.contains_key(t)
                && !self.own.contains_key(t)
                && let Some(r) = self.transactions.get(t)
            {
                self.kept.insert(*t, r.clone());
            }
        }
    }

    /// The records in force this node keeps of other parties.
    pub fn kept(&self) -> impl Iterator<Item = &Record> {
        self.kept.values()
    }

    /// Subnet identifiers named by any adoption record held for `member`
    /// (as subordinate or patron) across this run's transactions, kept
    /// records in force, and this node's own acts. For a root's first
    /// adoption, where field 6 carries no subnet, the adoption's own txid
    /// names the subnet (design §13.8).
    pub fn adoption_subnets_for(&self, member: &Keyhash) -> Vec<Txid> {
        let mut out: Vec<Txid> = Vec::new();
        let mut push_from = |r: &Record| {
            if r.tx_type != TYPE_ADOPTION {
                return;
            }
            if r.field_hash(1) != Some(*member) && r.field_hash(2) != Some(*member) {
                return;
            }
            if let Some(loc) = r.locator() {
                let subnet = loc.subnet.unwrap_or(r.txid);
                if !out.contains(&subnet) {
                    out.push(subnet);
                }
            }
        };
        for r in self.transactions.values().chain(self.kept.values()) {
            push_from(r);
        }
        for b in self.own.values() {
            if let Ok(r) = Record::parse(b) {
                push_from(&r);
            }
        }
        out
    }

    /// **Hold, of the peerings between `pair`, the most recent and no
    /// other** [author, 2026-11-25]: by effective time and then
    /// identifier, among what is kept and what this run stored.  One this
    /// node signed is among its own acts and not repeated here.
    pub fn keep_peering(&mut self, pair: &(Keyhash, Keyhash)) {
        let newest = self
            .kept
            .values()
            .chain(self.transactions.values())
            .filter(|r| peered(r).as_ref() == Some(pair))
            .max_by_key(|r| (r.effective, r.txid))
            .cloned();
        self.kept.retain(|_, r| peered(r).as_ref() != Some(pair));
        if let Some(r) = newest
            && !self.own.contains_key(&r.txid)
        {
            self.kept.insert(r.txid, r);
        }
    }

    /// Drop what is kept of the peerings between `pair`.
    pub fn drop_peering(&mut self, pair: &(Keyhash, Keyhash)) {
        self.kept.retain(|_, r| peered(r).as_ref() != Some(pair));
    }

    /// **Every peering this node holds**: what this run stored, what it
    /// keeps of other parties across a restart, and its own.  One record
    /// each, however many of the three hold it.
    pub fn peerings(&self) -> Vec<Record> {
        let mut out: BTreeMap<Txid, Record> = BTreeMap::new();
        for r in self.transactions.values().chain(self.kept.values()) {
            if r.tx_type == TYPE_PEERING {
                out.insert(r.txid, r.clone());
            }
        }
        for b in self.own.values() {
            if let Ok(r) = Record::parse(b)
                && r.tx_type == TYPE_PEERING
            {
                out.insert(r.txid, r);
            }
        }
        out.into_values().collect()
    }

    /// **The adoption that placed `subordinate` under `patron`**, the
    /// newest in the relationship, from this node's own acts and the
    /// records in force it keeps: what an attach by that identity is
    /// answered with (`wire-format.md` §8.2 field 7). The two of them
    /// signed it, so it tells the identity nothing about anyone else.
    pub fn placement_of(&self, patron: &Keyhash, subordinate: &Keyhash) -> Option<Vec<u8>> {
        self.own
            .values()
            .filter_map(|b| Record::parse(b).ok())
            .chain(self.kept.values().cloned())
            .filter(|r| {
                r.tx_type == TYPE_ADOPTION
                    && r.field_hash(1) == Some(*subordinate)
                    && r.field_hash(2) == Some(*patron)
            })
            .max_by_key(|r| r.seqno().map(|s| (s.series, s.counter)))
            .map(|r| r.bytes)
    }

    /// The seen-set, as `(effective, txid)` pairs.
    pub fn seen(&self) -> Vec<(u64, Txid)> {
        let mut out: Vec<(u64, Txid)> = self.seen.iter().map(|(t, e)| (*e, *t)).collect();
        out.sort();
        out
    }

    /// How many transactions the store holds.
    pub fn len(&self) -> usize {
        self.seen.len() + self.endpoints.len()
    }

    /// Whether it holds none.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The current endpoint record this node holds for `subject`.  Holding
    /// one line, that line; holding several, the one whose series this
    /// node has been shown a chain for — and none where it has been shown
    /// none, since records in different series do not rank and a reader
    /// MUST NOT invent an order (`wire-format.md` §2.3).
    pub fn endpoint(&self, subject: &Keyhash) -> Option<&EndpointRecord> {
        let mine: Vec<_> = self
            .endpoints
            .iter()
            .filter(|((s, _), _)| s == subject)
            .collect();
        match mine.len() {
            0 => None,
            1 => Some(&mine[0].1.record),
            _ => mine
                .iter()
                .find(|((s, ser), _)| self.proved_series.contains(&(*s, *ser)))
                .map(|(_, h)| &h.record),
        }
    }

    /// Every endpoint record held for `subject`, one per series.
    pub fn endpoints_of(&self, subject: &Keyhash) -> Vec<&EndpointRecord> {
        self.endpoints
            .iter()
            .filter(|((s, _), _)| s == subject)
            .map(|(_, h)| &h.record)
            .collect()
    }

    /// The nodes this store holds an endpoint record for.
    ///
    /// **`wire-format.md` §7.6 has only infra nodes publish**, so holding
    /// a record is what tells a node that another node is infrastructure
    /// [author, 2026-09-14].  The record is the only carrier of that fact
    /// there is: a light client's endpoints arrive when it attaches and it
    /// holds no static address, so nothing else distinguishes the two from
    /// outside.  Storage already bounds this to the horizon, since
    /// `accept_endpoint` refuses a record for a node further than two
    /// edges away.
    pub fn publishers(&self) -> BTreeSet<Keyhash> {
        self.endpoints.keys().map(|(n, _)| *n).collect()
    }

    /// The endpoint record held for `subject` in `series`, where one is.
    pub fn endpoint_in(&self, subject: &Keyhash, series: u32) -> Option<&EndpointRecord> {
        self.endpoints.get(&(*subject, series)).map(|h| &h.record)
    }

    /// Record that `series` is proved for `subject`.
    pub fn prove_series(&mut self, subject: Keyhash, series: u32) {
        self.proved_series.insert((subject, series));
    }

    /// Whether `series` is proved for `subject`.
    pub fn series_proved(&self, subject: &Keyhash, series: u32) -> bool {
        self.proved_series.contains(&(*subject, series))
    }

    /// Whether an equal sequence number with different contents has been seen,
    /// which retires the pair (`wire-format.md` §10.1.2).
    pub fn conflicted(&self, subject: &Keyhash, seqno: Seqno) -> bool {
        self.conflicts
            .contains(&(*subject, seqno.series, seqno.counter))
    }

    /// What waits on evidence that has not arrived.
    pub fn pending(&self) -> &[Pending] {
        &self.pending
    }

    /// Presence records the node holds beside the topology class: evidence,
    /// not topology, and kept because an adoption's evaluation needs it
    /// (`wire-format.md` §3.4, design §10.0).
    pub fn keep_presence(&mut self, txid: Txid, bytes: Vec<u8>) {
        self.presence.insert(txid, bytes);
    }

    /// The presence record at `txid`, where the store holds it.
    pub fn presence(&self, txid: &Txid) -> Option<&Vec<u8>> {
        self.presence.get(txid)
    }

    /// Every presence record held, with its txid.
    pub fn presence_records(&self) -> Vec<(Txid, Vec<u8>)> {
        self.presence.iter().map(|(t, b)| (*t, b.clone())).collect()
    }

    /// Every object the store holds, as `(kind, bytes)`: what a
    /// reconciliation replays (`wire-format.md` §10.1.3).
    /// What this node replays to a new adjacency (`wire-format.md`
    /// §10.1.3): **the current-state objects it holds, and nothing of a
    /// third party's history** [author, 2026-09-23].  A node that missed a
    /// transaction fetches the subject's archive from a participant
    /// (§7.9); the records of other parties this node keeps are kept and
    /// not replayed.  Its own acts ride
    /// with these, from its own archive, which `NodeView::replay_to` adds.
    pub fn objects(&self) -> Vec<(u64, Vec<u8>)> {
        let mut out: Vec<(u64, Vec<u8>)> = self
            .own
            .values()
            .map(|b| (KIND_TRANSACTION, b.clone()))
            .collect();
        out.extend(
            self.endpoints
                .values()
                .map(|h| (KIND_ENDPOINT_RECORD, h.record.bytes.clone())),
        );
        out.extend(
            self.delegations
                .values()
                .map(|h| (KIND_DELEGATION, h.bytes.clone())),
        );
        out.extend(self.acks.values().map(|b| (KIND_SUBTREE_ACK, b.clone())));
        out
    }

    /// Everything this node holds while it runs, bodies included: what a
    /// sibling takes to stand in for it (design §3.4).  Distinct from
    /// [`TopologyStore::objects`], which is what reconciliation replays.
    pub fn held_objects(&self) -> Vec<(u64, Vec<u8>)> {
        let mut out: Vec<(u64, Vec<u8>)> = self
            .transactions
            .values()
            .map(|r| (KIND_TRANSACTION, r.bytes.clone()))
            .collect();
        out.extend(self.objects());
        out
    }

    /// **Every identity a held record introduces** — carried in the record
    /// under the keyhash it names (`Record::carried_identity`) — over the
    /// transactions folded in and the records this node's own party made,
    /// which is what a fresh load holds before any fold. A node pins these
    /// again at start (`infra-client-requirements.md` §1).
    pub fn introduced(&self) -> Vec<rhtn_crypto::Identity> {
        let mut out: Vec<rhtn_crypto::Identity> = Vec::new();
        let folded = self.transactions.values().map(|r| r.carried_identity());
        let own = self
            .own
            .values()
            .filter_map(|b| Record::parse(b).ok())
            .map(|r| r.carried_identity());
        for id in folded.chain(own).flatten() {
            if !out.iter().any(|k| k.keyhash == id.keyhash) {
                out.push(id);
            }
        }
        out
    }

    /// Whether an acknowledgement for this pair is held.
    pub fn holds_ack(&self, adoption: &Txid, grandpatron: &Keyhash) -> bool {
        self.acks.contains_key(&(*adoption, *grandpatron))
    }

    /// Keep an acknowledgement the table took; whether it was new here.
    pub fn keep_ack(&mut self, adoption: Txid, grandpatron: Keyhash, bytes: Vec<u8>) -> bool {
        self.acks.insert((adoption, grandpatron), bytes).is_none()
    }

    /// Drop the acknowledgements the table no longer holds
    /// (`wire-format.md` §7.5: discarded when they lapse).
    pub fn retain_acks(&mut self, keep: impl Fn(&Txid, &Keyhash) -> bool) {
        self.acks.retain(|(a, g), _| keep(a, g));
    }

    /// How many acknowledgements the store holds.
    pub fn acks_held(&self) -> usize {
        self.acks.len()
    }

    /// The delegation held for a keyhash: what its acknowledgements and
    /// attestations are verified under, and what binds its instance's
    /// presented key with no frame (`wire-format.md` §9.1).
    pub fn delegation(&self, keyhash: &Keyhash) -> Option<&Delegation> {
        self.delegations.get(keyhash).map(|h| &h.delegation)
    }

    /// The held delegation naming transport key `key`.
    pub fn delegation_by_key(&self, key: &[u8; 32]) -> Option<&Delegation> {
        self.delegations
            .values()
            .map(|h| &h.delegation)
            .find(|d| d.key == *key)
    }

    /// Every delegation held, one per delegating keyhash.
    pub fn delegations(&self) -> Vec<&Delegation> {
        self.delegations.values().map(|h| &h.delegation).collect()
    }

    /// Decide an arriving object against this node's own view.  `in_store`
    /// answers §10.1.1's storage question for a subject; the caller owns the
    /// topology the answer comes from.
    pub fn accept<L: Lookup + ?Sized>(
        &mut self,
        kind: u64,
        bytes: &[u8],
        from: &Keyhash,
        ids: &L,
        hz: &dyn Horizon,
    ) -> Decision {
        match kind {
            KIND_TRANSACTION => self.accept_transaction(bytes, from, ids, hz),
            KIND_ENDPOINT_RECORD => self.accept_endpoint(bytes, from, ids, hz),
            KIND_DELEGATION => self.accept_delegation(bytes, from, ids, hz),
            _ => Decision::Malformed("unknown body kind".into()),
        }
    }

    /// A delegation (`wire-format.md` §10.1.1): stored when its hybrid
    /// signature verifies under the delegating keyhash's material, which
    /// must lie within this node's `h_store`; a duplicate when one at
    /// least as new is held; held for the key where the delegating
    /// identity's material is not yet known.
    fn accept_delegation<L: Lookup + ?Sized>(
        &mut self,
        bytes: &[u8],
        from: &Keyhash,
        ids: &L,
        hz: &dyn Horizon,
    ) -> Decision {
        let fields = match verify::delegation_fields(bytes) {
            Ok(d) => d,
            Err(e) => return Decision::Malformed(e.to_string()),
        };
        if !hz.within(&fields.keyhash, 2) {
            return Decision::OutOfStore;
        }
        if self
            .delegations
            .get(&fields.keyhash)
            .is_some_and(|h| h.delegation.not_before >= fields.not_before)
        {
            return Decision::Duplicate;
        }
        let d = match verify::delegation(ids, bytes) {
            Ok(d) => d,
            Err(Failure::MissingKey(k)) => {
                let p = Pending {
                    kind: KIND_DELEGATION,
                    bytes: bytes.to_vec(),
                    from: *from,
                    missing_key: k.try_into().ok(),
                    unproved_series: None,
                    trust_reducing: false,
                };
                if !self.pending.contains(&p) {
                    self.hold(p.clone());
                }
                return Decision::Held(p);
            }
            Err(e) => return Decision::Malformed(e.to_string()),
        };
        self.delegations.insert(
            d.keyhash,
            HeldDelegation {
                delegation: d,
                bytes: bytes.to_vec(),
            },
        );
        Decision::Stored
    }

    fn accept_transaction<L: Lookup + ?Sized>(
        &mut self,
        bytes: &[u8],
        from: &Keyhash,
        ids: &L,
        hz: &dyn Horizon,
    ) -> Decision {
        let rec = match Record::parse(bytes) {
            Ok(r) => r,
            Err(e) => return Decision::Malformed(e),
        };
        if !is_topology_class(rec.tx_type) {
            return Decision::OutOfStore;
        }
        // the store is the seen-set, and it is consulted before anything else
        // that costs work (§10.1.2)
        if self.seen.contains_key(&rec.txid) {
            return Decision::Duplicate;
        }
        if !stores(&rec, hz) {
            return Decision::OutOfStore;
        }
        match rec.check_signatures(ids) {
            SigStatus::Verified => {}
            SigStatus::Unverifiable { missing } => {
                let p = Pending {
                    kind: KIND_TRANSACTION,
                    bytes: bytes.to_vec(),
                    from: *from,
                    missing_key: Some(missing),
                    unproved_series: None,
                    trust_reducing: matches!(rec.tx_type, TYPE_DEPARTURE | TYPE_DISAVOWAL),
                };
                if !self.pending.contains(&p) {
                    self.hold(p.clone());
                }
                return Decision::Held(p);
            }
            SigStatus::Invalid(e) => return Decision::Malformed(e),
        }
        // the effective time rides with the identifier: it is what orders
        // the fold and what the derived view's watermark is taken over,
        // and it is a property of the fact rather than the act
        self.seen.insert(rec.txid, rec.effective);
        self.transactions.insert(rec.txid, rec);
        Decision::Stored
    }

    /// Hold `p` for a prerequisite, bounded.  Past the ceiling the oldest
    /// reconstructible item goes: an endpoint record, a delegation or a
    /// reissue held for something that never arrived is what gossip or a
    /// later locator distribution rebuilds.  Only with none left does the
    /// oldest departure or disavowal go (`wire-format.md` §10), so a flood
    /// of the reconstructible kind never displaces what ends a
    /// relationship.  A peer's unverifiable traffic otherwise grew this
    /// list for the node's life.
    fn hold(&mut self, p: Pending) {
        if self.pending.len() >= self.pending_ceiling() {
            let gone = self
                .pending
                .iter()
                .position(|q| !q.trust_reducing)
                .unwrap_or(0);
            let trust_reducing = self.pending[gone].trust_reducing;
            self.pending.remove(gone);
            // a silent drop until 2026-10-02: the one diagnostic event the
            // node raises before milestone M2, compiled out of a releasable
            // build with the client's (Robot/field-test-diagnostics.md)
            tracing::debug!(target: "node", trust_reducing, held = self.pending.len(), "node.hold.evicted");
        }
        self.pending.push(p);
    }

    fn accept_endpoint<L: Lookup + ?Sized>(
        &mut self,
        bytes: &[u8],
        from: &Keyhash,
        ids: &L,
        hz: &dyn Horizon,
    ) -> Decision {
        let er = match EndpointRecord::parse(bytes) {
            Ok(r) => r,
            Err(e) => return Decision::Malformed(e),
        };
        if !hz.within(&er.node, 2) {
            return Decision::OutOfStore;
        }
        // accepted as gossip: a receiver holding the key checks it, and one
        // that does not learns on contact (§7.6)
        if er.signature_checks(ids) == Some(false) {
            return Decision::Malformed("endpoint record signature fails".into());
        }
        // §10.1.2's rule lives in `rhtn-archive` and this store does the
        // storing: the participant's own copy asks the same question.
        let key = (er.node, er.seqno.series);
        let line = rhtn_archive::endpoint::decide(
            self.endpoints.get(&key).map(|h| &h.record),
            &er,
            self.conflicted(&er.node, er.seqno),
            self.endpoints
                .keys()
                .any(|(s, ser)| *s == er.node && *ser != er.seqno.series),
            self.series_proved(&er.node, er.seqno.series),
        );
        match line {
            Line::Duplicate => return Decision::Duplicate,
            Line::Conflict => {
                self.endpoints.remove(&key);
                self.conflicts
                    .insert((er.node, er.seqno.series, er.seqno.counter));
                return Decision::Conflict {
                    subject: er.node,
                    seqno: er.seqno,
                };
            }
            Line::Unproved => {
                // held, and it enters when a §4.6 chain proves the series
                let p = Pending {
                    kind: KIND_ENDPOINT_RECORD,
                    bytes: bytes.to_vec(),
                    from: *from,
                    missing_key: None,
                    unproved_series: Some((er.node, er.seqno.series)),
                    trust_reducing: false,
                };
                if !self.pending.contains(&p) {
                    self.hold(p.clone());
                }
                return Decision::Held(p);
            }
            Line::Current => {}
        }
        self.endpoints.insert(key, HeldEndpoint { record: er });
        Decision::Stored
    }

    /// Objects whose prerequisite is now satisfied, removed from the pending
    /// list for the caller to re-offer.
    pub fn release_pending<L: Lookup + ?Sized>(&mut self, ids: &L) -> Vec<Pending> {
        let (ready, still): (Vec<Pending>, Vec<Pending>) = std::mem::take(&mut self.pending)
            .into_iter()
            .partition(|p| match (&p.missing_key, &p.unproved_series) {
                (Some(k), _) => ids.identity(k).is_some(),
                (_, Some((s, ser))) => self.proved_series.contains(&(*s, *ser)),
                _ => true,
            });
        self.pending = still;
        ready
    }
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn unhex(s: &str) -> Option<Vec<u8>> {
    if !s.len().is_multiple_of(2) {
        return None;
    }
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).ok())
        .collect()
}

impl TopologyStore {
    /// **What [`TopologyStore::save`] writes, and nothing else**: a copy
    /// to save from once the lock on the view that holds this store is
    /// released, without the bodies held only while the process runs and
    /// without what is pending.
    #[must_use]
    pub fn persisted(&self) -> TopologyStore {
        TopologyStore {
            seen: self.seen.clone(),
            own: self.own.clone(),
            transactions: BTreeMap::new(),
            kept: self.kept.clone(),
            endpoints: self.endpoints.clone(),
            conflicts: self.conflicts.clone(),
            pending: Vec::new(),
            proved_series: self.proved_series.clone(),
            presence: BTreeMap::new(),
            delegations: self.delegations.clone(),
            acks: self.acks.clone(),
            pending_ceiling: None,
        }
    }

    /// Write the store to a directory: one file per object, and the series
    /// proved and pairs retired beside them.  A node keeps its topology
    /// store across a restart because it is the seen-set: forgetting it
    /// replays a forwarding wave into every cycle in the horizon
    /// (`infra-client-requirements.md` §4.3).
    pub fn save(&self, dir: &std::path::Path) -> std::io::Result<()> {
        for sub in ["ep", "deleg", "ack", "own", "tx"] {
            std::fs::create_dir_all(dir.join(sub))?;
        }
        // **the records in force, and nothing behind them** [author,
        // 2026-11-25]: one superseded since the last save must not outlive
        // it on disk, and a body is fixed by its identifier, so one
        // already written is not written again
        if let Ok(rd) = std::fs::read_dir(dir.join("tx")) {
            for e in rd.flatten() {
                let held = e
                    .file_name()
                    .to_str()
                    .and_then(unhex)
                    .and_then(|v| <[u8; 32]>::try_from(v).ok())
                    .is_some_and(|t| self.kept.contains_key(&t));
                if !held {
                    std::fs::remove_file(e.path())?;
                }
            }
        }
        for (t, r) in &self.kept {
            let at = dir.join("tx").join(hex(t));
            if !at.exists() {
                std::fs::write(at, &r.bytes)?;
            }
        }
        // the evidence an adoption cited is not such a record: an earlier
        // version wrote it under `presence/`, and an upgrade removes what
        // the current rules forbid rather than merely stopping the write
        if dir.join("presence").is_dir() {
            std::fs::remove_dir_all(dir.join("presence"))?;
        }
        for (t, b) in &self.own {
            std::fs::write(dir.join("own").join(hex(t)), b)?;
        }
        let seen: Vec<String> = self
            .seen
            .iter()
            .map(|(t, e)| format!("{} {e}", hex(t)))
            .collect();
        std::fs::write(dir.join("seen"), seen.join("\n"))?;
        // the endpoint records are rewritten whole: a record retired since
        // the last save, by a newer counter or a conflict, must not outlive
        // it on disk
        if let Ok(rd) = std::fs::read_dir(dir.join("ep")) {
            for e in rd.flatten() {
                std::fs::remove_file(e.path())?;
            }
        }
        for ((subject, series), h) in &self.endpoints {
            std::fs::write(
                dir.join("ep").join(format!("{}-{series}", hex(subject))),
                &h.record.bytes,
            )?;
        }
        // rewritten whole, like the endpoint records: a delegation
        // replaced by a newer one must not outlive it on disk
        if let Ok(rd) = std::fs::read_dir(dir.join("deleg")) {
            for e in rd.flatten() {
                std::fs::remove_file(e.path())?;
            }
        }
        for (kh, h) in &self.delegations {
            std::fs::write(dir.join("deleg").join(hex(kh)), &h.bytes)?;
        }
        // rewritten whole: a lapsed acknowledgement must not outlive the
        // relationship on disk
        if let Ok(rd) = std::fs::read_dir(dir.join("ack")) {
            for e in rd.flatten() {
                std::fs::remove_file(e.path())?;
            }
        }
        for ((a, g), b) in &self.acks {
            std::fs::write(dir.join("ack").join(format!("{}-{}", hex(a), hex(g))), b)?;
        }
        let proved: Vec<String> = self
            .proved_series
            .iter()
            .map(|(s, ser)| format!("{} {ser}", hex(s)))
            .collect();
        std::fs::write(dir.join("proved"), proved.join("\n"))?;
        let conflicts: Vec<String> = self
            .conflicts
            .iter()
            .map(|(s, ser, c)| format!("{} {ser} {c}", hex(s)))
            .collect();
        std::fs::write(dir.join("conflicts"), conflicts.join("\n"))?;
        Ok(())
    }

    /// Read a store back.  Objects that no longer parse are skipped rather
    /// than failing the load; the pending list is not kept, since what it
    /// held was waiting on a prerequisite the restart may have lost too.
    pub fn load(dir: &std::path::Path) -> std::io::Result<TopologyStore> {
        let mut st = TopologyStore::new();
        // **the records in force**, each with its seen fact.  **And the
        // preceding format, migrated** (OPS-016's shape: an upgrade moves
        // what the current rules allow and removes only what they
        // forbid): an earlier version wrote every stored body under `tx/`
        // and had no `own/`, so in a directory without one a body here is
        // a history and may be this node's own act.  Whose they are is
        // not known here, so there all are taken as that and the foreign
        // ones are dropped by `prune_own` as soon as the node's identity
        // is at hand.
        let preceding = !dir.join("own").is_dir();
        if let Ok(rd) = std::fs::read_dir(dir.join("tx")) {
            for e in rd.flatten() {
                if let Ok(bytes) = std::fs::read(e.path())
                    && let Ok(rec) = Record::parse(&bytes)
                {
                    st.seen.insert(rec.txid, rec.effective);
                    if preceding {
                        st.own.insert(rec.txid, bytes);
                    } else if relationship(&rec).is_some() || peered(&rec).is_some() {
                        st.kept.insert(rec.txid, rec);
                    }
                }
            }
        }
        if let Ok(rd) = std::fs::read_dir(dir.join("own")) {
            for e in rd.flatten() {
                if let Ok(bytes) = std::fs::read(e.path())
                    && let Ok(rec) = Record::parse(&bytes)
                {
                    st.own.insert(rec.txid, bytes);
                }
            }
        }
        if let Ok(seen) = std::fs::read_to_string(dir.join("seen")) {
            for line in seen.lines().filter(|l| !l.is_empty()) {
                let mut f = line.split(' ');
                if let Some(t) = f
                    .next()
                    .and_then(unhex)
                    .and_then(|v| <[u8; 32]>::try_from(v).ok())
                    && let Some(e) = f.next().and_then(|e| e.parse::<u64>().ok())
                {
                    st.seen.insert(t, e);
                }
            }
        }
        if let Ok(rd) = std::fs::read_dir(dir.join("ep")) {
            for e in rd.flatten() {
                if let Ok(er) = EndpointRecord::parse(&std::fs::read(e.path())?) {
                    st.endpoints
                        .insert((er.node, er.seqno.series), HeldEndpoint { record: er });
                }
            }
        }

        if let Ok(rd) = std::fs::read_dir(dir.join("deleg")) {
            for e in rd.flatten() {
                let bytes = std::fs::read(e.path())?;
                // verified when it was stored; read back by its fields
                if let Ok(d) = verify::delegation_fields(&bytes) {
                    st.delegations.insert(
                        d.keyhash,
                        HeldDelegation {
                            delegation: d,
                            bytes,
                        },
                    );
                }
            }
        }
        if let Ok(rd) = std::fs::read_dir(dir.join("ack")) {
            for e in rd.flatten() {
                let name = e.file_name().to_string_lossy().to_string();
                let Some((a, g)) = name.split_once('-') else {
                    continue;
                };
                let (Some(a), Some(g)) = (
                    unhex(a).and_then(|v| <[u8; 32]>::try_from(v).ok()),
                    unhex(g).and_then(|v| <[u8; 32]>::try_from(v).ok()),
                ) else {
                    continue;
                };
                st.acks.insert((a, g), std::fs::read(e.path())?);
            }
        }
        if let Ok(text) = std::fs::read_to_string(dir.join("proved")) {
            for line in text.lines() {
                let mut it = line.split(' ');
                if let (Some(s), Some(ser)) = (
                    it.next()
                        .and_then(unhex)
                        .and_then(|v| <[u8; 32]>::try_from(v).ok()),
                    it.next().and_then(|x| x.parse().ok()),
                ) {
                    st.proved_series.insert((s, ser));
                }
            }
        }
        if let Ok(text) = std::fs::read_to_string(dir.join("conflicts")) {
            for line in text.lines() {
                let mut it = line.split(' ');
                let s = it
                    .next()
                    .and_then(unhex)
                    .and_then(|v| <[u8; 32]>::try_from(v).ok());
                let ser = it.next().and_then(|x| x.parse().ok());
                let c = it.next().and_then(|x| x.parse().ok());
                if let (Some(s), Some(ser), Some(c)) = (s, ser, c) {
                    st.conflicts.insert((s, ser, c));
                }
            }
        }
        // a record whose number the conflict markers retire is not current,
        // whatever the directory held (`wire-format.md` §10.1.2)
        let conflicts = st.conflicts.clone();
        st.endpoints.retain(|_, h| {
            !conflicts.contains(&(h.record.node, h.record.seqno.series, h.record.seqno.counter))
        });
        Ok(st)
    }
}

/// The store answers a txid with the transaction or presence record it
/// holds, which is what an adoption's evaluation dereferences.
impl rhtn_archive::walk::Fetch for TopologyStore {
    fn fetch(&self, txid: &Txid) -> Option<Vec<u8>> {
        self.transactions
            .get(txid)
            .map(|r| r.bytes.clone())
            .or_else(|| self.presence.get(txid).cloned())
    }
}
