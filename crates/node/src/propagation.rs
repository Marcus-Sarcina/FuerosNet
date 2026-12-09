//! The forwarding rule and the rootward memo (`wire-format.md` §10.1, §10.2;
//! design §15).
//!
//! Forward if and only if you stored it, to every adjacency except the one
//! it arrived from; store when the subject falls in your own `h_store`.
//! Nothing in a frame tells a node how far to forward, and nothing here
//! reads one.

use crate::resolution::Path;
use crate::store::{
    Decision, EndpointRecord, Horizon, KIND_DELEGATION, KIND_ENDPOINT_RECORD, KIND_SUBTREE_ACK,
    KIND_TRANSACTION, Known, Pending,
};
use crate::view::{NodeView, Slot};
use crate::{Adjacency, Keyhash, Txid};
use rhtn_archive::record::Record;
use rhtn_archive::topology::{AckIssuer, AckTaken};
use rhtn_archive::topology::{Evaluation, Restored, Snapshot, Table, unfolded};
use rhtn_archive::tx::{self, Locator, TYPE_ADOPTION, TYPE_DEPARTURE, TYPE_DISAVOWAL};
use rhtn_codec::cbor::*;
use rhtn_codec::encode::*;
use rhtn_crypto::verify::Lookup;
use std::collections::{BTreeMap, BTreeSet};

/// The horizon as it stood when an object arrived, so the borrow of the
/// table ends before the store is touched.  The storage rule asks at h = 2
/// and at h - 1, so both balls are taken.
struct HorizonSnapshot {
    me: Keyhash,
    balls: Vec<BTreeSet<Keyhash>>,
    attached: BTreeSet<Keyhash>,
}

impl Horizon for HorizonSnapshot {
    fn within(&self, x: &Keyhash, h: usize) -> bool {
        if x == &self.me || self.attached.contains(x) {
            return true;
        }
        self.balls.get(h).is_some_and(|b| b.contains(x))
    }
}

/// **The horizon used for a push from this node's own identity** [author,
/// 2026-11-03]: everything is within it.
///
/// **Not a relaxation of §10.1.1 but an application of whose state this
/// is.** An instance runs on a credential its operator's client signed and
/// holds no seed (design §23.3); it speaks as its operator, and the
/// network sees one identity — *"the operator's own node is not a
/// counterparty… the operator's node is identical to the operator from the
/// network's point of view"* [author, 2026-11-03]. So a push whose sender
/// bound as this node's own keyhash is **this identity's state arriving on
/// its other device**, and the operator's `h_store` is by definition what
/// this node's store should hold. Asking whether the operator's own
/// records are within the operator's own horizon is asking the wrong
/// question.
///
/// **What this does not touch.** Every signature, shape, supersession and
/// slot check in `TopologyStore::accept` and `Table::admits_slot` applies
/// unchanged; only the reach test is answered differently. A push from any
/// other sender meets [`HorizonSnapshot`] as before, so gossip is
/// unaffected and no peer can reach this path — the sender bound as this
/// keyhash, which the session proved.
///
/// **And it adds no exposure.** A compromised operator device already
/// holds the delegation this node runs on, so it could compel the node
/// directly; being able to fill its store is not a new power.
///
/// **The defect it answers** [2026-11-03]: a node launched into a subnet
/// older than itself refused its operator's whole replay. Two records were
/// `OutOfStore` because their subjects were not yet in a horizon the
/// replay had not yet built, and two were `Held` waiting for key material
/// carried by the two refused — so nothing stored, the node knew no
/// member, and it could bind none of them, which refused the attach that
/// would have taught it.
struct OwnState;

impl Horizon for OwnState {
    fn within(&self, _x: &Keyhash, _h: usize) -> bool {
        true
    }
}

pub use rhtn_archive::topology::FRAME_TOPOLOGY_PUSH;

/// **Node actual** in a memo's slot field (`wire-format.md` §10.2): the
/// patron speaks of its own position and says it runs a node, where 0 to 9
/// name one of its subordinate slots [author, 2026-11-23].
pub const MEMO_NODE_ACTUAL: u64 = 10;
/// Control frame 6: a rootward memo.
pub const FRAME_TOPOLOGY_MEMO: u64 = 6;

/// `TopologyPush` (`wire-format.md` §10.1): the body-kind tag and the object
/// byte-for-byte.  That is the only wrapper field permitted.
/// What a rebuild put back (`infra-client-requirements.md` §4.3): the
/// table, the routing slots and this node's own position, derived from
/// the records the store holds.
///
/// **This key's own archive is not among them** [author, 2026-09-13].
/// The store is a seen-set the horizon bounds; the archive is the key's
/// own signed history, which nothing prunes, so it is state of its own
/// and is kept and restored as such.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rebuilt {
    /// Transactions the store held.
    pub records: usize,
}

// **the push codec is the archive's** [2026-11-01]: both ends of the edge
// compose the frame -- a node replaying to a client or a patron, and a
// client replaying its own acts to the node serving it -- so it has one
// definition where both can see it.
pub use rhtn_archive::topology::{decode_push, encode_push};

/// `TopologyMemo` (`wire-format.md` §10.2).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Memo {
    /// The patron: the only party this object speaks for.
    pub patron: Keyhash,
    /// The patron's own position.
    pub position: Locator,
    /// Which of the patron's slots the memo is about.
    pub slot: u64,
    /// The underlying transaction's own timestamp, copied.
    pub timestamp: u64,
    /// Absent means the slot is empty: a departure or a disavowal.
    pub occupant: Option<Keyhash>,
}

impl Memo {
    /// The memo's bytes.
    pub fn encode(&self) -> Vec<u8> {
        let mut out = Vec::new();
        emit_map_head(&mut out, 4 + self.occupant.is_some() as usize);
        emit_uint(&mut out, 1);
        emit_bstr(&mut out, &self.patron);
        emit_uint(&mut out, 2);
        self.position.emit(&mut out);
        emit_uint(&mut out, 3);
        emit_uint(&mut out, self.slot);
        emit_uint(&mut out, 4);
        emit_uint(&mut out, self.timestamp);
        if let Some(o) = &self.occupant {
            emit_uint(&mut out, 5);
            emit_bstr(&mut out, o);
        }
        out
    }

    /// A memo from its bytes.
    pub fn decode(b: &[u8]) -> Result<Self, String> {
        parse_all(b).map_err(|e| e.0)?;
        rhtn_codec::schema::check_unsigned(rhtn_codec::schema::Family::TopologyMemo, b, 0)
            .map_err(|e| e.0)?;
        let item = parse_all(b).map_err(|e| e.0)?;
        let Item::Map(m) = &item else {
            return Err("memo not a map".into());
        };
        let kh = |k: u64| match map_get(m, k) {
            Some(Item::Bytes(r)) if r.len() == 32 => <[u8; 32]>::try_from(&b[r.clone()]).ok(),
            _ => None,
        };
        let r2 = value_slice(b, 2).ok_or("field 2")?;
        let position = Locator::decode(&b[r2]).map_err(|e| format!("locator: {e}"))?;
        Ok(Memo {
            patron: kh(1).ok_or("field 1")?,
            position,
            slot: map_get(m, 3).and_then(as_uint).ok_or("field 3")?,
            timestamp: map_get(m, 4).and_then(as_uint).ok_or("field 4")?,
            occupant: kh(5),
        })
    }
}

/// What a node did with an arriving memo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MemoOutcome {
    /// Not this subnet's: neither applied to a table nor passed on (§10.2).
    ForeignSubnet,
    /// Applied where a table is kept, and forwarded rootward.
    Forwarded {
        /// Where it was forwarded.
        to: Keyhash,
    },
    /// Forwarded rootward, and sent down the branch holding the other slot
    /// this node's table shows the occupant in (§10.2.4).
    ForwardedAndDescended {
        /// Where it was forwarded rootward.
        to: Keyhash,
        /// The branch it also went down.
        down: Keyhash,
    },
    /// Applied where a table is kept; this node is the root.
    StoppedAtRoot,
    /// This node is the root, and the memo went down the other branch.
    StoppedAtRootAndDescended {
        /// The branch it went down.
        down: Keyhash,
    },
    /// This node holds that slot at or after the memo's timestamp.
    AlreadyPassed,
    /// Field 1 is this node and its own row confirms the memo: a cycle.
    /// The subordinate that forwarded it is removed from its slot, and a
    /// vacancy memo goes rootward; no transaction is minted [author,
    /// 2026-09-21].
    CycleConfirmed {
        /// The subordinate emptied from its slot; none where the forwarder
        /// held no slot any more, as with a memo about a slot already
        /// emptied, when the row confirms and nothing changes.
        removed: Option<Keyhash>,
    },
    /// Field 1 is this node and its own row does not confirm the memo.
    Unconfirmed,
    /// Field 1 is an attached client and the memo came from below that
    /// client: the hit is handed to the client at contact, and the records
    /// that answer it are theirs (§10.2).
    ForAttachedClient {
        /// The attached client the hit is for.
        client: Keyhash,
    },
    /// The occupant sits in one of this node's own slots and the memo
    /// places it under another patron: this node is the patron who has not
    /// just spoken, its own records decide, and nothing compels it to act
    /// (§10.2.4).  `forwarded` says where the memo went on rootward.
    HeldElsewhere {
        /// The patron the memo places the occupant under.
        patron: Keyhash,
        /// The slot the memo names.
        slot: u64,
        /// The memo's own timestamp.
        timestamp: u64,
        /// When this node's own record took the slot, which is what decides.
        mine: u64,
        /// Where the memo went on rootward, if anywhere.
        forwarded: Option<Keyhash>,
    },
    /// A downward memo, passed on toward the patron whose slot it did not
    /// name; this node's table was updated on the way past.
    Descended {
        /// The patron it was passed to.
        to: Keyhash,
    },
    /// A downward memo this node can take no further: no table, no other
    /// slot, or no session down that branch.
    DescentEnded,
    /// This node has a patron but no session toward it and no serving node
    /// to stand in: nowhere to send.
    Unroutable,
    /// The memo does not read.
    Malformed(String),
}

impl NodeView {
    /// Originate a push for an object this node is a party to: it enters
    /// this node's own store first, so an echo of it is a duplicate and dies,
    /// and goes to every adjacency (`wire-format.md` §10.1).
    pub fn originate_push<L: Lookup + ?Sized>(
        &mut self,
        adj: &dyn Adjacency,
        kind: u64,
        object: &[u8],
        ids: &L,
    ) -> Decision {
        let me = self.me();
        self.take_object(adj, &me, kind, object, ids)
    }

    /// Push this node's own credential as it comes into force
    /// (`wire-format.md` §8.2, §10.1): once per credential, to every
    /// adjacency, entering this node's own store first.  Nothing where the
    /// node holds no credential or the current one is already pushed.
    pub fn push_credential<L: Lookup + ?Sized>(
        &mut self,
        adj: &dyn Adjacency,
        ids: &L,
    ) -> Option<Decision> {
        let current = self.credential.as_ref()?.current()?;
        if self.pushed_credential == Some(current.not_before) {
            return None;
        }
        self.pushed_credential = Some(current.not_before);
        Some(self.originate_push(adj, KIND_DELEGATION, &current.raw, ids))
    }

    /// The sessions this node holds by virtue of a topology relationship,
    /// minus the one an object arrived from (`wire-format.md` §10.1.1).
    pub fn adjacent(&self, adj: &dyn Adjacency, except: Option<&Keyhash>) -> Vec<Keyhash> {
        let me = self.me();
        let mut want: BTreeSet<Keyhash> = BTreeSet::new();
        want.extend(self.table.patrons(&me));
        want.extend(self.table.subordinates(&me));
        want.extend(self.peers.iter().copied());
        want.extend(self.attached.iter().copied());
        want.extend(self.serving_node);
        if let Some(e) = except {
            want.remove(e);
        }
        // Only remove `me` when no operator client session is attached under
        // `me`; an operator's phone attached to its own delegated node is a
        // separate session (`self.attached.contains(&me)`) and must receive
        // live TopologyPush frames from other peers (`except != Some(&me)`).
        if !self.attached.contains(&me) {
            want.remove(&me);
        }
        // adjacency is the sessions the node has anyway
        adj.peers()
            .into_iter()
            .filter(|p| want.contains(p))
            .collect()
    }

    /// **Whether a topology transaction belongs in a client's 2-hop trust
    /// horizon** (`wire-format.md` §10.1.1, §10.1.3; `infra-client-requirements.md`
    /// §4.3; TOP-050). A peering joins a horizon member to a peer in another
    /// subnet, so it is in range when either endpoint sits within two hops
    /// (matching [`crate::store::stores`]); other topology transactions require
    /// their named parties to sit within two hops.
    fn record_in_horizon(peer_horizon: &BTreeSet<Keyhash>, rec: &Record) -> bool {
        let p1 = rec.field_hash(1);
        let p2 = rec.field_hash(2);
        if rec.tx_type == rhtn_archive::tx::TYPE_PEERING {
            return p1.is_some_and(|a| peer_horizon.contains(&a))
                || p2.is_some_and(|b| peer_horizon.contains(&b));
        }
        match (p1, p2) {
            (Some(a), Some(b)) => peer_horizon.contains(&a) && peer_horizon.contains(&b),
            (Some(a), None) => peer_horizon.contains(&a),
            _ => false,
        }
    }

    /// **Whether a topology object belongs in an attached light client's 2-hop
    /// trust horizon** (`wire-format.md` §10.1.3; `infra-client-requirements.md`
    /// §4.3; TOP-050). Used on both initial replay and live push forwarding so
    /// a light client never receives records beyond its own horizon.
    fn object_in_horizon(
        me: &Keyhash,
        peer_horizon: &BTreeSet<Keyhash>,
        kind: u64,
        object: &[u8],
    ) -> bool {
        match kind {
            KIND_TRANSACTION => {
                Record::parse(object).is_ok_and(|rec| Self::record_in_horizon(peer_horizon, &rec))
            }
            KIND_ENDPOINT_RECORD => EndpointRecord::parse(object)
                .is_ok_and(|er| er.node == *me || peer_horizon.contains(&er.node)),
            KIND_DELEGATION => rhtn_crypto::verify::delegation_fields(object)
                .is_ok_and(|d| d.keyhash == *me || peer_horizon.contains(&d.keyhash)),
            KIND_SUBTREE_ACK => ack_parties(object).is_some_and(|(gp, node)| {
                peer_horizon.contains(&gp) && peer_horizon.contains(&node)
            }),
            _ => false,
        }
    }

    /// Forward a `TopologyPush` to every eligible adjacency except `except`,
    /// applying the per-recipient 2-hop horizon filter to attached light
    /// clients (`self.attached` excluding the node's own identity).
    /// `pre_horizons` optionally carries each attached client's 2-hop horizon
    /// prior to folding a trust-reducing transaction (departure/disavowal), so
    /// a client still receives the record that removed a node from its horizon.
    fn forward_push(
        &self,
        adj: &dyn Adjacency,
        except: Option<&Keyhash>,
        kind: u64,
        object: &[u8],
        pre_horizons: Option<&BTreeMap<Keyhash, BTreeSet<Keyhash>>>,
    ) {
        let me = self.me();
        let push = encode_push(kind, object);
        for p in self.adjacent(adj, except) {
            if self.attached.contains(&p) && p != me {
                let post_ok =
                    Self::object_in_horizon(&me, &self.table.horizon(&p, 2), kind, object);
                let pre_ok = pre_horizons
                    .and_then(|m| m.get(&p))
                    .is_some_and(|h| Self::object_in_horizon(&me, h, kind, object));
                if !post_ok && !pre_ok {
                    continue;
                }
            }
            adj.send(&p, FRAME_TOPOLOGY_PUSH, &push);
        }
    }

    /// Receive a `TopologyPush` on the session from `from`, decide against
    /// this node's own view, and forward what it stored.
    pub fn receive_push<L: Lookup + ?Sized>(
        &mut self,
        adj: &dyn Adjacency,
        from: &Keyhash,
        body: &[u8],
        ids: &L,
    ) -> Decision {
        let (kind, object) = match decode_push(body) {
            Ok(v) => v,
            Err(e) => return Decision::Malformed(e),
        };
        self.take_object(adj, from, kind, &object, ids)
    }

    /// The same decision for an object already unwrapped.
    pub fn take_object<L: Lookup + ?Sized>(
        &mut self,
        adj: &dyn Adjacency,
        from: &Keyhash,
        kind: u64,
        object: &[u8],
        ids: &L,
    ) -> Decision {
        let decision = self.decide_object(adj, from, kind, object, ids);
        tracing::debug!(
            target: "node",
            kind = crate::diag::kind_name(kind),
            from8 = %crate::diag::id8(from),
            bytes = object.len(),
            decision = %crate::diag::decision(&decision),
            // **what the reach test had to answer with** [bench,
            // 2026-11-10]: an `OutOfStore` is a statement about this
            // node's horizon at that instant, and on run
            // `18521b9-new-universe-1` three refusals could not be told
            // from a node that had forgotten its clients, because nothing
            // said how many it held ([`HorizonSnapshot::within`] counts an
            // attached client as within at any distance).
            attached = self.attached.len(),
            "node.object"
        );
        decision
    }

    fn decide_object<L: Lookup + ?Sized>(
        &mut self,
        adj: &dyn Adjacency,
        from: &Keyhash,
        kind: u64,
        object: &[u8],
        ids: &L,
    ) -> Decision {
        // the storage question is answered against this node's own view,
        // taken now rather than when the object was sent (§10.1.1)
        let me = self.me();
        // **whose horizon answers the storage question** [author,
        // 2026-11-03]: this node's own, except for a push from this node's
        // own identity, which is this identity's state arriving on its
        // other device ([`OwnState`]).
        let snapshot = HorizonSnapshot {
            me,
            balls: (0..=2).map(|h| self.table.horizon(&me, h)).collect(),
            attached: self.attached.clone(),
        };
        let own = OwnState;
        let hz: &dyn Horizon = if *from == me { &own } else { &snapshot };
        // **a forwarding node vouches with its storage decision**
        // (`wire-format.md` §10.1.2), so what this node's own table will
        // not hold is not stored and not forwarded either.  Asked before
        // the store sees it: retaining the bytes and flooding them, then
        // discovering the fold refuses them, is the node disagreeing with
        // itself in front of its neighbours.
        //
        // The same predicate the fold applies (`Table::admits_slot`), so
        // the two cannot drift, and it admits a record already held —
        // §10.1.3's reconciliation replays the same frames.
        if kind == KIND_TRANSACTION
            && let Ok(rec) = Record::parse(object)
            && let Err(e) = self.table.admits_slot(&rec)
        {
            return Decision::Refused(format!("{e:?}"));
        }
        // an acknowledgement is the table's to take (`wire-format.md`
        // §7.5): verified under the grandpatron's held delegation, against
        // an open binding, deferred where the delegation is not yet held
        if kind == KIND_SUBTREE_ACK {
            return self.take_ack_object(adj, from, object, ids);
        }
        let decision = self.store.accept(kind, object, from, ids, hz);
        match &decision {
            Decision::Stored => {
                if kind == KIND_TRANSACTION {
                    // Snapshot attached clients' pre-fold horizons so a
                    // departure or disavowal that removes someone from a
                    // client's 2-hop horizon is still delivered to them, while
                    // an adoption bringing someone into their horizon matches
                    // the post-fold table.
                    let pre_horizons: BTreeMap<Keyhash, BTreeSet<Keyhash>> = self
                        .attached
                        .iter()
                        .filter(|p| **p != me)
                        .map(|p| (*p, self.table.horizon(p, 2)))
                        .collect();
                    // **a party to it files its own copy** [author, 2026-09-23]:
                    // must run before `apply_stored` so own acts are filed in
                    // `own` and not duplicated into `kept` relationship records.
                    if let Ok(rec) = Record::parse(object)
                        && rec.signers.contains(&me)
                    {
                        self.store.keep_own(rec.txid, object.to_vec());
                        // and in the chain too where it fits: the archive
                        // refuses a record whose predecessors it lacks, which
                        // is a fetch (§7.9) rather than a reason to refuse the
                        // storage decision
                        let _ = self.archive.append(rec);
                    }
                    // Fold into this node's table before forwarding so
                    // per-client post-fold horizon checks see the new edge.
                    let (slot, acks) = self.apply_stored(object, ids);
                    self.forward_push(adj, Some(from), kind, object, Some(&pre_horizons));
                    // a change to one of this node's own slots travels rootward
                    // as a memo (§10.2); an adoption under one of them may be
                    // acknowledged under standing policy, and the
                    // acknowledgement goes to every eligible adjacency (§7.5)
                    if let Some(slot) = slot {
                        self.originate_memo(adj, slot);
                    } else if let Some(memo) = self.memo_for_served(object) {
                        // a light member's slot: this node serves them,
                        // so the memo their change is owed goes rootward
                        // from here (§10.2)
                        self.note_memo(&memo);
                        self.send_memo(adj, &memo);
                    }
                    for ack in acks {
                        self.forward_push(adj, None, KIND_SUBTREE_ACK, &ack, None);
                    }
                    // **membership moved, so the role table moves with
                    // it** (`infra-client-requirements.md` §10.2): a node
                    // entering the horizon is scored against the standing
                    // grants and given rows, one leaving has theirs
                    // removed. None of the four moments is a request,
                    // which is why this is here and not in `serve`.
                    self.expand_grants();
                    // and the downline's shape with it (design §15.2.2)
                    self.sync_downline();
                } else {
                    // forward byte-for-byte, on every eligible adjacency but the arrival one
                    self.forward_push(adj, Some(from), kind, object, None);
                }
                // **an endpoint record is what says its subject is
                // infrastructure** (`wire-format.md` §7.6: published by
                // infra nodes only) [author, 2026-09-14].  Nothing else
                // carries the fact: a light client's endpoints arrive when
                // it attaches, so a node that did not read this from a
                // record would hold no infrastructure but itself and could
                // never refer (design §12.6.1).
                if kind == KIND_ENDPOINT_RECORD
                    && let Ok(er) = EndpointRecord::parse(object)
                {
                    self.table.mark_infra(er.node);
                    self.sync_downline();
                    self.notify_profiles_sync_if_needed();
                }
                // a delegation that just entered is what an acknowledgement
                // held aside for it was waiting on (`wire-format.md` §7.5)
                if kind == KIND_DELEGATION {
                    let known = Known {
                        ids,
                        store: &self.store,
                    };
                    let released = self.table.release_deferred_acks(&known);
                    tracing::debug!(
                        target: "node",
                        released = released.len(),
                        deferred = self.table.deferred_acks(),
                        "node.ack.released"
                    );
                    for (taken, bytes) in released {
                        if taken == AckTaken::Taken
                            && let Some((a, g)) = ack_pair(&bytes)
                            && self.store.keep_ack(a, g, bytes.clone())
                        {
                            self.forward_push(adj, None, KIND_SUBTREE_ACK, &bytes, None);
                        }
                    }
                }
            }
            Decision::Conflict { subject, .. } => {
                // repair by re-resolving (§10.1.2, §7.7)
                self.re_resolve(adj, subject);
            }
            _ => {}
        }
        decision
    }

    /// Fold a stored transaction into this node's own table.  A relay's
    /// table binds on structural verification and records the evidence as
    /// unevaluated where it cannot dereference it, so its horizon follows
    /// the flood (`wire-format.md` §3.4's *valid versus effective*).  Where
    /// the transaction changes one of this node's own subordinate slots, the
    /// slot is written and returned.
    /// Take a received acknowledgement (`wire-format.md` §7.5, §10.1):
    /// stored and forwarded when the table takes it, held aside when its
    /// signer's delegation is not yet held, refused otherwise.
    fn take_ack_object<L: Lookup + ?Sized>(
        &mut self,
        adj: &dyn Adjacency,
        from: &Keyhash,
        object: &[u8],
        ids: &L,
    ) -> Decision {
        let Some((adoption, grandpatron)) = ack_pair(object) else {
            return Decision::Malformed("not a subtree acknowledgement".into());
        };
        if self.store.holds_ack(&adoption, &grandpatron) {
            return Decision::Duplicate;
        }
        let known = Known {
            ids,
            store: &self.store,
        };
        let taken = self.table.take_ack(&known, object);
        // the deferred list is capped (`rhtn_archive::topology`); a
        // deferral that did not grow it was dropped at the cap
        tracing::debug!(
            target: "node",
            from8 = %crate::diag::id8(from),
            taken = %match &taken {
                Ok(t) => crate::diag::ack_taken(t),
                Err(e) => format!("Malformed({e})"),
            },
            deferred = self.table.deferred_acks(),
            "node.ack"
        );
        match taken {
            Ok(AckTaken::Taken) => {
                self.store.keep_ack(adoption, grandpatron, object.to_vec());
                self.forward_push(adj, Some(from), KIND_SUBTREE_ACK, object, None);
                Decision::Stored
            }
            Ok(AckTaken::Deferred(_)) => Decision::Held(Pending {
                kind: KIND_SUBTREE_ACK,
                bytes: object.to_vec(),
                from: *from,
                missing_key: None,
                unproved_series: None,
                trust_reducing: false,
            }),
            Ok(AckTaken::NoOpenBinding) => {
                Decision::Refused("no open binding for the adoption it acknowledges".into())
            }
            Err(e) => Decision::Malformed(e),
        }
    }

    /// Fold a stored transaction into the table: the slot it changed, if
    /// one of this node's own, and the acknowledgements issued for it
    /// under the standing policy.  Acknowledgements that lapsed with it
    /// leave the store.
    fn apply_stored<L: Lookup + ?Sized>(
        &mut self,
        object: &[u8],
        ids: &L,
    ) -> (Option<u64>, Vec<Vec<u8>>) {
        let Ok(rec) = Record::parse(object) else {
            return (None, Vec::new());
        };
        let me = self.me();
        let issuer = match (&self.ack_policy, self.ack_signer()) {
            (Some(policy), Some(signer)) => Some(AckIssuer {
                signer,
                policy: policy.clone(),
                now: self.now(),
            }),
            _ => None,
        };
        let Ok(outcome) = self.table.apply_with(
            &rec,
            ids,
            &self.store,
            issuer.as_ref(),
            Evaluation::Deferred,
        ) else {
            return (None, Vec::new());
        };
        for ack in &outcome.acks {
            if let Some((a, g)) = ack_pair(ack) {
                self.store.keep_ack(a, g, ack.clone());
            }
        }
        // what lapsed with this record leaves the store with the table
        self.table.lapse_acks();
        let held: Vec<(Txid, Keyhash)> = self
            .table
            .acks()
            .iter()
            .map(|a| (a.adoption, a.grandpatron))
            .collect();
        self.store.retain_acks(|a, g| held.contains(&(*a, *g)));
        // and the record in force for whoever this one is about follows
        // what the table settled on, the key a recovery superseded among
        // them, since its relationships are the ones that ended
        if let Some((member, _)) = crate::store::relationship(&rec) {
            self.keep_in_force(&member);
        }
        if let rhtn_archive::topology::Applied::Replaced { prior, .. } = &outcome.applied {
            let prior = *prior;
            self.keep_in_force(&prior);
        }
        // and the most recent peering of the pair this one joins
        if let Some(pair) = crate::store::peered(&rec) {
            self.store.keep_peering(&pair);
        }
        let issued = outcome.acks.clone();
        (self.fold_slot(&rec, me, &outcome), issued)
    }

    /// **Bring what is kept of `member`'s relationships to what the table
    /// says of them now** (`infra-client-requirements.md` §4.3) [author,
    /// 2026-11-25]: for each patron the table has bound them under, the
    /// record in force for the newest of those bindings and no other.  An
    /// open one keeps its adoption and an ended one what ended it, in that
    /// adoption's place.  **A series reissue is not kept**: the series a
    /// relationship stands in is the table's to say.
    ///
    /// **The table decides and the records follow**, never the reverse: a
    /// relationship the table holds nothing of is left as it was kept.
    fn keep_in_force(&mut self, member: &Keyhash) {
        let mut newest: BTreeMap<Keyhash, &rhtn_archive::topology::Binding> = BTreeMap::new();
        for b in self.table.bindings().iter().filter(|b| b.node == *member) {
            let at = newest.entry(b.patron).or_insert(b);
            if (b.open(), b.from) > (at.open(), at.from) {
                *at = b;
            }
        }
        let settled: Vec<(Keyhash, Vec<Txid>)> = newest
            .into_iter()
            .map(|(patron, b)| {
                let in_force = match &b.end {
                    Some((ending, _, _)) => *ending,
                    None => b.adoption,
                };
                (patron, vec![in_force])
            })
            .collect();
        for (patron, in_force) in settled {
            self.store.keep_in_force(member, &patron, &in_force);
        }
    }

    /// **The same for every identity a kept record is about, and then
    /// whatever has left the horizon goes** [author, 2026-11-25]: a kept
    /// record neither of whose parties is within two hops any longer is
    /// dropped, so what is kept of an ending lasts as long as someone it
    /// concerns is still in view and no longer.  What a restart owes once
    /// its table is in hand, and what a write-back owes before it writes,
    /// which is each interval of the daemon's own clock and the way out.
    ///
    /// **Only where the table speaks of the relationship**: one it holds
    /// nothing of is left as kept, since a table lost and not yet repaired
    /// has no horizon to judge by.
    pub fn settle_kept(&mut self) {
        let pairs: BTreeSet<(Keyhash, Keyhash)> = self
            .store
            .kept()
            .filter_map(crate::store::relationship)
            .collect();
        let me = self.me();
        let near = self.table.horizon(&me, 2);
        let attached = self.attached.clone();
        let within = |x: &Keyhash| *x == me || attached.contains(x) || near.contains(x);
        // **and whoever the table binds within the horizon**, so a record
        // dropped while its parties were not yet in view is taken again
        // once they are, where this run still holds its body: a write-back
        // may fall in the middle of a replay that builds the horizon
        let members: BTreeSet<Keyhash> = pairs
            .iter()
            .map(|(m, _)| *m)
            .chain(
                self.table
                    .bindings()
                    .iter()
                    .filter(|b| within(&b.node) || within(&b.patron))
                    .map(|b| b.node),
            )
            .collect();
        for m in members {
            self.keep_in_force(&m);
        }
        let gone: Vec<(Keyhash, Keyhash)> = pairs
            .into_iter()
            .filter(|(m, p)| {
                !within(m)
                    && !within(p)
                    && self
                        .table
                        .bindings()
                        .iter()
                        .any(|b| b.node == *m && b.patron == *p)
            })
            .collect();
        for (m, p) in gone {
            self.store.keep_in_force(&m, &p, &[]);
        }
        // **a peering likewise** [author, 2026-11-25]: the most recent of
        // each pair, for as long as either of the two is within the
        // horizon.  The table holds no peering, so what it must speak of
        // before one is dropped is either of the parties: a table lost and
        // not yet repaired knows neither and drops nothing
        let joined: BTreeSet<(Keyhash, Keyhash)> =
            self.store.kept().filter_map(crate::store::peered).collect();
        for pair in joined {
            let (a, b) = pair;
            let spoken = self
                .table
                .bindings()
                .iter()
                .any(|x| [x.node, x.patron].iter().any(|k| *k == a || *k == b));
            if !within(&a) && !within(&b) && spoken {
                self.store.drop_peering(&pair);
            } else {
                self.store.keep_peering(&pair);
            }
        }
    }

    /// The slot of this node's own a folded transaction changed, if any.
    fn fold_slot(
        &mut self,
        rec: &Record,
        me: Keyhash,
        outcome: &rhtn_archive::topology::Outcome,
    ) -> Option<u64> {
        // **a recognised recovery ends the superseded key's relationship**
        // (design §9.0.2; `infra-client-requirements.md` §6.1): the old key
        // is not a party this node serves any more, so what it registered
        // to be woken at is not this node's to keep.  The fold is what
        // knows a supersession happened — the adoption names the new key,
        // and only the table can say whose bindings it closed.
        if let rhtn_archive::topology::Applied::Replaced { prior, .. } = outcome.applied.clone()
            && !self.still_bound(&prior)
        {
            self.ended(&prior, rec.time);
        }
        match rec.tx_type {
            TYPE_ADOPTION if rec.field_hash(2) == Some(me) => {
                let node = rec.field_hash(1)?;
                let slot = rec.locator().and_then(|l| NodeView::slot_from(&l))?;
                // the row follows the settled binding, not the transaction:
                // an adoption whose binding a held departure has already
                // ended leaves the row empty, dated by that ending
                let binding = self
                    .table
                    .bindings()
                    .iter()
                    .find(|b| b.adoption == rec.txid)
                    .cloned();
                match binding.as_ref().and_then(|b| b.end.as_ref()) {
                    None => self.set_slot(slot, Some(node), rec.time),
                    // This adoption's own binding has ended, and a later
                    // one may hold the slot: an ended binding cannot empty
                    // a row a live one supports, whichever record arrives
                    // last (`wire-format.md` §4.2, §2.3).
                    Some((_, ended_at, _)) => {
                        let free = self
                            .slots
                            .get(&slot)
                            .is_none_or(|s| s.occupant.is_none() || s.occupant == Some(node));
                        if free && !self.still_bound(&node) {
                            self.relationship_ended(slot, &node, *ended_at);
                        }
                    }
                }
                Some(slot)
            }
            TYPE_DEPARTURE if rec.field_hash(2) == Some(me) => {
                let node = rec.field_hash(1)?;
                let slot = self.slot_of(&node)?;
                self.clear_if_unbound(slot, node, rec);
                Some(slot)
            }
            TYPE_DISAVOWAL if rec.field_hash(1) == Some(me) => {
                let node = rec.field_hash(2)?;
                let slot = self.slot_of(&node)?;
                self.clear_if_unbound(slot, node, rec);
                Some(slot)
            }
            _ => None,
        }
    }

    /// Empty the slot `node` occupies, but only where this node holds no
    /// open binding to it.  The adoption branch already reads the settled
    /// binding rather than the transaction; an ending must do the same, or
    /// a departure or disavowal from a series the node has already left
    /// clears a slot a later adoption filled.  Which relationship ended is
    /// the table's answer, not the record's (`wire-format.md` §4.2, §2.3).
    ///
    /// The slot is dated by the binding this record ended, so a delayed
    /// record does not stamp the row with its own late arrival.
    fn clear_if_unbound(&mut self, slot: u64, node: Keyhash, rec: &Record) {
        let me = self.me();
        let ended_at = self
            .table
            .bindings()
            .iter()
            .find(|b| {
                b.node == node
                    && b.patron == me
                    && b.end.as_ref().is_some_and(|(t, _, _)| *t == rec.txid)
            })
            .and_then(|b| b.end.as_ref().map(|(_, a, _)| *a))
            .unwrap_or(rec.time);
        if !self.still_bound(&node) {
            self.relationship_ended(slot, &node, ended_at);
        }
    }

    /// The relationship with `node` has ended: its routing slot is emptied,
    /// and what this node held only because that relationship existed goes
    /// with it.
    ///
    /// **A wake endpoint is a routable identifier for a person**
    /// (`infra-client-requirements.md` §6.1, design §19.4), so keeping one
    /// past the reason it was given is a retention decision made by
    /// omission.  Withdrawal was already implemented and this half was
    /// not; both ends of the obligation are the same act.
    ///
    /// Every transition that ends a relationship arrives here: a departure
    /// and a disavowal through the caller above, and a recovery that
    /// supersedes a key through the adoption branch, which reads the
    /// settled binding rather than the transaction.
    fn relationship_ended(&mut self, slot: u64, node: &Keyhash, at: u64) {
        self.set_slot(slot, None, at);
        self.wake.forget(node);
    }

    /// The same, for a party whose slot this node may not hold: a client
    /// it served without being its patron has no row here, and a
    /// superseded key's row is found by looking rather than by being
    /// named in the record.
    fn ended(&mut self, node: &Keyhash, at: u64) {
        match self.slot_of(node) {
            Some(slot) => self.relationship_ended(slot, node, at),
            None => self.wake.forget(node),
        }
    }

    /// Whether this node holds an open binding to `node`.
    ///
    /// **The one question every slot update asks.** Which relationship a
    /// record changes is the table's answer and not the record's, so a
    /// row is emptied only where the table says nothing holds it: a
    /// departure from a series already left, and an adoption already
    /// ended, are both history arriving late.
    fn still_bound(&self, node: &Keyhash) -> bool {
        let me = self.me();
        self.table
            .bindings()
            .iter()
            .any(|b| b.node == *node && b.patron == me && b.open())
    }

    /// Rebuild the derived view from the topology store, forwarding
    /// nothing (`infra-client-requirements.md` §4.3).
    ///
    /// **The store is the seen-set, not the view.** It holds the records a
    /// node accepted; the table, the routing slots and this node's own
    /// position are derived from them, and a restart that loads one
    /// without the others holds a relationship it cannot route on.
    /// Resubmitting those records cannot repair it either, since the store
    /// answers `Duplicate` and never reaches the derivation.
    ///
    /// Records are applied oldest first, by the effective time §3.3 orders
    /// them by, so a binding and the ending that closes it land in the
    /// order they were made rather than the order a map iterates.  Nothing
    /// is sent: this is the same fold `take_object` does after it has
    /// decided to store, without the forward that follows storing.
    pub fn rebuild_from_store<L: Lookup + ?Sized>(&mut self, ids: &L) -> Rebuilt {
        let mut records: Vec<Vec<u8>> =
            self.store.transactions().map(|r| r.bytes.clone()).collect();
        records.sort_by_key(|b| {
            Record::parse(b)
                .map(|r| (r.effective, r.txid))
                .unwrap_or_default()
        });
        for bytes in &records {
            self.apply_stored(bytes, ids);
        }
        self.mark_infrastructure();
        self.adopt_own_position();
        self.sync_downline();
        Rebuilt {
            records: records.len(),
        }
    }

    /// Mark this node, and every node this store holds an endpoint record
    /// for, as infrastructure.
    ///
    /// The derivation is a fold over the store rather than a thing kept
    /// beside it, so a restart that replays reaches the same set and one
    /// that folds a snapshot reaches it too.  This node's own mark is
    /// restated here because a rebuild replaces the table, and the mark
    /// `NodeView::new` made would otherwise be lost by the one operation
    /// that is supposed to reconstruct it.  There is no unmarking: §7.6
    /// gives a record a successor and no retraction, and a node that
    /// stopped being infrastructure would leave the records it published
    /// standing in every horizon that stored them.
    fn mark_infrastructure(&mut self) {
        let me = self.me();
        self.table.mark_infra(me);
        for n in self.store.publishers() {
            self.table.mark_infra(n);
        }
    }

    /// Take this node's own position from the binding the table settled on,
    /// where one exists.
    ///
    /// A node with no adoption is its own anchor, which is what a fresh
    /// view assumes.  One that has been adopted holds the locator its
    /// patron countersigned (`wire-format.md` §2.3), and a restart that
    /// kept the assumption instead would serve as a root it is not.
    fn adopt_own_position(&mut self) {
        let me = self.me();
        // the series is the binding's, not the adoption's: a reissue moved
        // the relationship on, and publishing an endpoint record under the
        // series it left would name a line the patron has retired
        // (`wire-format.md` §2.3, §4.6.1)
        let mine: Vec<Locator> = self
            .table
            .bindings()
            .iter()
            .filter(|b| b.node == me && b.open())
            .filter_map(|b| {
                // **its own adoption is its own act**, and a party to a
                // transaction keeps a copy in its archive
                // [author, 2026-09-23]; the archive answers where the
                // store does not (`infra-client-requirements.md` §4.3)
                let mut loc = self
                    .store
                    .transaction(&b.adoption)
                    .or_else(|| self.archive.get(&b.adoption))?
                    .locator()?;
                loc.seqno = rhtn_archive::tx::Seqno {
                    series: b.series,
                    counter: loc.seqno.counter,
                };
                // a root's first adoption names its subnet by its own
                // txid (design §13.8), and this node's position says so
                loc.subnet = loc.subnet.or(Some(b.adoption));
                Some(loc)
            })
            .collect();
        // **rebuilt, not accumulated.** An ending closes a binding, and a
        // map that only ever grew would keep this node introducing itself
        // at an address in a tree it has left.
        let rooted = self.position.anchor == me;
        self.positions = mine.iter().map(|l| (l.anchor, l.clone())).collect();
        for loc in mine {
            if rooted {
                self.position = loc.clone();
            }
        }
        // **with no open binding a node is a root, and says so**
        // (design §12.1, `wire-format.md` §2.1's self-anchor): the counter
        // advances because the position changed and a holder's cached copy
        // of the old one is now stale (§2.3).
        if self.positions.is_empty() && self.position.anchor != me {
            let seqno = rhtn_archive::tx::Seqno {
                series: self.position.seqno.series,
                counter: self.position.seqno.counter.saturating_add(1),
            };
            // **a departure roots the scope this node carried** (design
            // §13.8): the subnet it now heads is named by its scope id in
            // the one it left
            let scope = self.scope_in(self.position.subnet);
            self.position = Locator::root_in(me, seqno, scope);
        }
        // **a lone root's subnet is named by its first adoption** (design
        // §13.8), by that record's own txid, so the archive answers after
        // a restart as it does for the position
        if self.position.anchor == me && self.position.subnet.is_none() {
            self.position.subnet = self.scope_in(None);
        }
    }

    /// This node's scope id in `subnet` (design §13.8): the txid of its
    /// first adoption as patron there, by the record's own time and then
    /// its txid; `None` names the scope under its own key as a lone root.
    fn scope_in(&self, subnet: Option<Txid>) -> Option<Txid> {
        let me = self.me();
        self.archive
            .records()
            .filter(|r| r.tx_type == rhtn_archive::tx::TYPE_ADOPTION)
            .filter(|r| r.field_hash(2) == Some(me))
            .filter(|r| r.locator().is_some_and(|l| l.subnet == subnet))
            .map(|r| (r.effective, r.txid))
            .min()
            .map(|(_, t)| t)
    }

    /// Take the reply to a repair, back on its request stream: the
    /// resolution it names steps, a referral is followed where a session
    /// with the next hop exists, and an arrival or a failure ends it.
    pub fn take_resolve_reply(
        &mut self,
        adj: &dyn Adjacency,
        bytes: &[u8],
    ) -> Option<crate::resolution::Step> {
        let reply = crate::resolution::ResolveReply::decode(bytes).ok()?;
        let mut r = self.repairs.remove(&reply.nonce())?;
        let step = r.take(&reply);
        tracing::debug!(
            target: "node",
            subject8 = %crate::diag::id8(&r.request.subject),
            step = %crate::diag::step(&step),
            hops = r.hops.len(),
            "node.resolve"
        );
        if let crate::resolution::Step::Continue(referral) = &step
            && adj.has_session(&referral.next)
            && adj.request(
                &referral.next,
                crate::resolution::REQUEST_RESOLVE,
                &r.request.encode(),
            )
        {
            self.repairs.insert(r.request.nonce, r);
        }
        Some(step)
    }

    /// Re-offer everything whose prerequisite has since arrived
    /// (`wire-format.md` §10.1.1's *hold it, fetch the key*).
    pub fn release_pending<L: Lookup + ?Sized>(
        &mut self,
        adj: &dyn Adjacency,
        ids: &L,
    ) -> Vec<Decision> {
        let ready = self.store.release_pending(ids);
        tracing::debug!(
            target: "node",
            released = ready.len(),
            still_held = self.store.pending().len(),
            "node.release"
        );
        ready
            .iter()
            .map(|p| self.take_object(adj, &p.from.clone(), p.kind, &p.bytes.clone(), ids))
            .collect()
    }

    /// **Settle the held set: release, re-offer, and go round again while
    /// anything stored** [2026-11-03].
    ///
    /// **The defect this answers.** `release_pending` existed and nothing
    /// in a running node ever called it — only tests did — so an object
    /// held for a prerequisite stayed held for the life of the process
    /// even after the prerequisite arrived. §10.1.1's *hold it, fetch the
    /// key* had the holding and not the releasing.
    ///
    /// **Why a loop and not one pass.** A replay arrives in whatever order
    /// an archive holds it, and one record's arrival can make several
    /// others ready, each of which can make more: the bench's case was a
    /// record waiting on key material that a later record carried. One
    /// pass releases a layer; the layers have to come off until none does.
    ///
    /// **It terminates.** A pass goes round again only if it *stored*
    /// something, and a stored object leaves the held set, which is
    /// bounded — so the number of passes is bounded by the set's size.
    /// Something merely released and re-held makes no pass.
    ///
    /// Returns how many objects stored, which is what a caller reports.
    pub fn settle<L: Lookup + ?Sized>(&mut self, adj: &dyn Adjacency, ids: &L) -> usize {
        let mut stored = 0usize;
        loop {
            let outcomes = self.release_pending(adj, ids);
            let took = outcomes.iter().filter(|d| **d == Decision::Stored).count();
            stored += took;
            if took == 0 {
                tracing::debug!(
                    target: "node",
                    stored,
                    still_held = self.store.pending().len(),
                    "node.settled"
                );
                return stored;
            }
        }
    }

    /// Replay to `to` as `TopologyPush` frames: that is the whole of
    /// reconciliation (`wire-format.md` §10.1.3).
    ///
    /// **What is replayed is the current state this node holds and the acts
    /// it is itself a party to** [author, 2026-09-23].  A record of other
    /// parties that it keeps is kept and not replayed
    /// (`infra-client-requirements.md` §4.3), and a peer that missed the
    /// act fetches it from a participant's archive (§7.9), where every
    /// party to it keeps a copy and none is authoritative.
    pub fn replay_to(&self, adj: &dyn Adjacency, to: &Keyhash) {
        for frame in self.replay_frames() {
            adj.send(to, FRAME_TOPOLOGY_PUSH, &frame);
        }
    }

    /// The same frames, built and handed back rather than sent: a caller
    /// holding a lock over this view takes them, drops the lock, and sends
    /// outside it, so a store-sized replay does not hold the view for its
    /// whole length.
    pub fn replay_frames(&self) -> Vec<Vec<u8>> {
        self.store
            .objects()
            .into_iter()
            .map(|(kind, object)| encode_push(kind, &object))
            .collect()
    }

    /// **Answer a `ProfileRequest` from authenticated `requester`**
    /// (`wire-format.md` §7.11; `network-design.md` §14.2.3): public display
    /// profiles (`KIND_OWN`, `KIND_SUBNET`) are served to anyone who asks so
    /// contacts outside two hops still learn aliases and avatars, while the
    /// separate `KIND_ENCRYPTION_KEY` object (field 8 `EncryptionKey`) is
    /// served only when `requester` is the subject or within the subject's
    /// 2-hop trust horizon, preserving "cold calls require holding a card"
    /// for strangers.
    pub fn answer_profile(&self, requester: &Keyhash, body: &[u8]) -> Option<Vec<u8>> {
        use rhtn_archive::profile::{
            FAIL_UNKNOWN, KIND_ENCRYPTION_KEY, Profile, ProfileReply, ProfileRequest,
        };
        let r = ProfileRequest::decode(body).ok()?;
        let held = self.profiles.get(&r.subject, &r.subnet, r.kind).cloned();
        let allowed = match held {
            Some(bytes) => {
                let restricted = r.kind == KIND_ENCRYPTION_KEY
                    || Profile::parse(&bytes).is_ok_and(|p| p.encryption_key.is_some());
                if restricted
                    && *requester != r.subject
                    && self.table.distance(&r.subject, requester, 2).is_none()
                {
                    None
                } else {
                    Some(bytes)
                }
            }
            None => None,
        };
        Some(
            ProfileReply {
                nonce: r.nonce,
                code: allowed.is_none().then_some(FAIL_UNKNOWN),
                profile: allowed,
            }
            .encode(),
        )
    }

    /// **What this node replays to an attaching light client `peer`**
    /// (`wire-format.md` §10.1.3): only transactions and current-state
    /// objects inside `peer`'s own 2-hop trust horizon (`table.horizon(peer, 2)`),
    /// combining this node's own acts and current relationship records in
    /// force (`TopologyStore::kept`). Adoptions are ordered parent-before-child
    /// by path depth so a client pins each patron before verifying subordinates.
    pub fn client_replay_frames(&self, peer: &Keyhash) -> Vec<Vec<u8>> {
        use rhtn_archive::record::Record;
        use rhtn_archive::tx::TYPE_ADOPTION;
        let me = self.me();
        let peer_horizon = self.table.horizon(peer, 2);
        let in_peer_horizon =
            |rec: &Record| -> bool { Self::record_in_horizon(&peer_horizon, rec) };
        let mut seen = std::collections::BTreeSet::new();
        let mut txs: Vec<(u8, u64, u64, Vec<u8>)> = Vec::new();
        let mut other: Vec<Vec<u8>> = Vec::new();
        for (kind, object) in self.store.objects() {
            if kind == KIND_TRANSACTION {
                if let Ok(rec) = Record::parse(&object)
                    && in_peer_horizon(&rec)
                    && seen.insert(rec.txid)
                {
                    let phase = u8::from(rec.tx_type != TYPE_ADOPTION);
                    let depth = rec.locator().map_or(u64::MAX, |l| l.nibbles);
                    txs.push((phase, depth, rec.effective, object));
                }
            } else if Self::object_in_horizon(&me, &peer_horizon, kind, &object) {
                other.push(encode_push(kind, &object));
            }
        }
        for rec in self.store.kept() {
            if in_peer_horizon(rec) && seen.insert(rec.txid) {
                let phase = u8::from(rec.tx_type != TYPE_ADOPTION);
                let depth = rec.locator().map_or(u64::MAX, |l| l.nibbles);
                txs.push((phase, depth, rec.effective, rec.bytes.clone()));
            }
        }
        txs.sort_by_key(|(phase, depth, effective, _)| (*phase, *depth, *effective));
        let mut out: Vec<Vec<u8>> = txs
            .into_iter()
            .map(|(_, _, _, bytes)| encode_push(KIND_TRANSACTION, &bytes))
            .collect();
        out.extend(other);
        out
    }

    /// Where a resolution goes when a conflict retires a record: the node
    /// re-resolves the subject from the locator it holds for that subject,
    /// with a fresh random nonce (`wire-format.md` §7.7.3).  Holding no
    /// locator, it has nothing to resolve from and sends nothing.
    fn re_resolve(
        &mut self,
        adj: &dyn Adjacency,
        subject: &Keyhash,
    ) -> Option<crate::resolution::ResolveRequest> {
        let held = self.locators.all(subject);
        let loc = held.first()?.locator.clone();
        let req = crate::resolution::ResolveRequest {
            subject: *subject,
            anchor: loc.anchor,
            path: loc.path.clone(),
            nibbles: loc.nibbles,
            nonce: rhtn_transport::tls::random_bytes(),
        };
        // a light client asks its serving node; an infra node asks the
        // anchor, where a session that can carry a request exists; the
        // request goes on a bidirectional stream (§9.2) and is held for
        // its reply
        let target = self
            .serving_node
            .or(Some(loc.anchor))
            .filter(|t| adj.has_session(t))?;
        if !adj.request(&target, crate::resolution::REQUEST_RESOLVE, &req.encode()) {
            return None;
        }
        self.repairs.insert(
            req.nonce,
            crate::resolution::Resolution {
                request: req.clone(),
                consumed: 0,
                hops: vec![target],
                endpoints: Vec::new(),
                arrived: None,
            },
        );
        Some(req)
    }

    // ------------------------------------------------------------ the memo

    /// The memo this node originates for a change to one of its own slots.
    pub fn memo_for_slot(&self, slot: u64) -> Option<Memo> {
        let s = self.slots.get(&slot)?;
        Some(Memo {
            patron: self.me(),
            position: self.position.clone(),
            slot,
            timestamp: s.timestamp,
            occupant: s.occupant,
        })
    }

    /// Send a memo rootward in its own subnet: to this node's patron there
    /// where a session exists, and otherwise to the nearest infrastructure
    /// node on the patron chain (`wire-format.md` §10.2).  `None` means this
    /// node is the root of that subnet, or has nowhere to send.
    pub fn send_memo(&self, adj: &dyn Adjacency, memo: &Memo) -> Option<Keyhash> {
        // **this is where rootward forwarding stops** (`wire-format.md`
        // §10.2): a root has no patron in the subnet, so there is nobody
        // to send to and nothing to decide.  No separate root check, and
        // none to keep in step with this one.
        let patron = self.patron_in(&memo.position.anchor)?;
        let to = if adj.has_session(&patron) {
            patron
        } else {
            self.serving_node?
        };
        adj.send(&to, FRAME_TOPOLOGY_MEMO, &memo.encode());
        Some(to)
    }

    /// Originate the memo for a slot and send it rootward.
    pub fn originate_memo(&self, adj: &dyn Adjacency, slot: u64) -> Option<Keyhash> {
        let memo = self.memo_for_slot(slot)?;
        self.send_memo(adj, &memo)
    }

    /// Receive a memo.  From below it travels rootward, checked for a
    /// cycle and, where a table is kept, for re-parenting; from above it is
    /// a downward memo on its way to the patron who has not just spoken
    /// (`wire-format.md` §10.2, §10.2.1, §10.2.4).  Direction is implied by
    /// where it came from, never by a field.
    pub fn receive_memo(
        &mut self,
        adj: &dyn Adjacency,
        from: &Keyhash,
        body: &[u8],
    ) -> MemoOutcome {
        let outcome = self.route_memo(adj, from, body);
        tracing::debug!(
            target: "node",
            from8 = %crate::diag::id8(from),
            outcome = %crate::diag::memo(&outcome),
            "node.memo"
        );
        outcome
    }

    fn route_memo(&mut self, adj: &dyn Adjacency, from: &Keyhash, body: &[u8]) -> MemoOutcome {
        let memo = match Memo::decode(body) {
            Ok(m) => m,
            Err(e) => return MemoOutcome::Malformed(e),
        };
        // a memo whose anchor is not your subnet's is dropped, not forwarded:
        // neither applied to a table nor passed on (§10.2)
        if memo.position.anchor != self.anchor() {
            return MemoOutcome::ForeignSubnet;
        }
        // a memo passing through, in either direction, that names a slot
        // beneath this node is applied to the downline table (§10.2.5)
        self.note_downline(from, &memo);
        let me = self.me();
        // "is this me?" — the cycle check, on the memo alone, at any depth
        if memo.patron == me {
            return self.cycle_check(adj, from, &memo);
        }
        // a node saying of itself that it runs: nothing to check it
        // against and nobody to look for elsewhere, so it is noted and
        // travels on (§10.2)
        if memo.slot == MEMO_NODE_ACTUAL {
            return self.pass_node_actual(adj, &memo);
        }
        // a serving node runs the check for its attached clients as well
        // (§10.2): a memo naming an attached client that arrives from below
        // that client is the client's own memo come back, and the records
        // that answer it are the client's, not this node's.  The client's
        // own memo on its way up arrives from the client itself, or from a
        // party outside its subtree, and travels on.
        if self.attached.contains(&memo.patron)
            && *from != memo.patron
            && self.table.downline_contains(&memo.patron, from)
        {
            return MemoOutcome::ForAttachedClient {
                client: memo.patron,
            };
        }
        // from the patron, or the serving node standing in for it, the memo
        // is descending
        let from_above = self.patron_in(&memo.position.anchor) == Some(*from)
            || (self.serving_node == Some(*from) && !self.table.downline_contains(&me, from));
        if from_above {
            return self.receive_downward(adj, &memo, body);
        }
        // a node holding that slot at or after the memo's timestamp does not
        // forward it (§10.2)
        let key = (memo.patron, memo.slot);
        if let Some(held) = self.memo_table.get(&key)
            && held.timestamp >= memo.timestamp
        {
            return MemoOutcome::AlreadyPassed;
        }
        // the re-parenting check needs a table (§10.2.1): the same occupant
        // already held in another slot of this subtree
        let other = if self.keeps_memo_table {
            self.other_slot_of(&memo)
        } else {
            None
        };
        self.note_memo(&memo);
        let down = other
            .and_then(|(p, _)| self.hop_toward(&p))
            .filter(|c| adj.has_session(c));
        if let Some(c) = &down {
            adj.send(c, FRAME_TOPOLOGY_MEMO, body);
        }
        let up = self.send_memo(adj, &memo);
        // the occupant in one of this node's own slots, placed under another
        // patron: this node's own records decide, and the memo travels on
        if let Some(mine) = memo.occupant.and_then(|o| self.slot_of(&o)) {
            return MemoOutcome::HeldElsewhere {
                patron: memo.patron,
                slot: memo.slot,
                timestamp: memo.timestamp,
                mine,
                forwarded: up,
            };
        }
        match (up, down) {
            (Some(to), Some(down)) => MemoOutcome::ForwardedAndDescended { to, down },
            (Some(to), None) => MemoOutcome::Forwarded { to },
            (None, Some(down)) if self.patron_in(&memo.position.anchor).is_none() => {
                MemoOutcome::StoppedAtRootAndDescended { down }
            }
            (None, None) if self.patron_in(&memo.position.anchor).is_none() => {
                MemoOutcome::StoppedAtRoot
            }
            (None, _) => MemoOutcome::Unroutable,
        }
    }

    /// Where `pos` stands beneath this node: the slot indices from this
    /// node's own position down to it.  Nothing for a position that is not
    /// at or beneath this one in its subnet.
    fn beneath_me(&self, pos: &Locator) -> Option<Vec<u8>> {
        if pos.anchor != self.position.anchor {
            return None;
        }
        let mine = Path {
            bytes: self.position.path.clone(),
            nibbles: self.position.nibbles,
        }
        .indices();
        let theirs = Path {
            bytes: pos.path.clone(),
            nibbles: pos.nibbles,
        }
        .indices();
        theirs.strip_prefix(mine.as_slice()).map(<[u8]>::to_vec)
    }

    /// Where `k` stands beneath this node, by this node's own records: its
    /// own slots, and beneath them the open bindings its table holds.
    /// Nothing for a party those records do not place beneath it.
    pub(crate) fn path_to(&self, k: &Keyhash) -> Option<Vec<u8>> {
        let mut at = *k;
        let mut path = Vec::new();
        for _ in 0..crate::downline::MAX_REACH {
            if let Some(slot) = self.slot_of(&at) {
                path.push(u8::try_from(slot).ok()?);
                path.reverse();
                return Some(path);
            }
            let b = self
                .table
                .bindings()
                .iter()
                .find(|b| b.node == at && b.open())?;
            path.push(b.slot?);
            at = b.patron;
        }
        None
    }

    /// **Apply a memo passing through to the downline table**
    /// (`wire-format.md` §10.2.5; design §15.2.2).  A hint, read as one:
    /// a slot this node's own records settle is left to them, and a memo
    /// from below is believed only about the branch it came up.
    fn note_downline(&mut self, from: &Keyhash, memo: &Memo) {
        let Some(at) = self.beneath_me(&memo.position) else {
            return;
        };
        let Ok(slot) = u8::try_from(memo.slot) else {
            return;
        };
        // this node's own slots are its own rows, and a slot it holds a
        // binding for is settled from that signed record
        // ([`NodeView::sync_downline`]), never from a memo.  Who runs a
        // node is not a binding's to say, so that row is the memo's
        let settled = at.is_empty()
            || (memo.slot != MEMO_NODE_ACTUAL
                && self
                    .table
                    .bindings()
                    .iter()
                    .any(|b| b.patron == memo.patron && b.slot == Some(slot)));
        if settled {
            return;
        }
        // a memo travels up the patron chain, so one arriving from below
        // names a slot beneath whoever sent it: a node below cannot empty
        // another branch's positions
        if let Some(sender) = self.path_to(from)
            && !at.starts_with(&sender)
        {
            return;
        }
        self.downline
            .set(&at, slot, memo.occupant.is_some(), memo.timestamp);
    }

    /// A node-actual memo passing through (`wire-format.md` §10.2): held
    /// against a repeat where a table is kept, and sent on rootward.
    fn pass_node_actual(&mut self, adj: &dyn Adjacency, memo: &Memo) -> MemoOutcome {
        let key = (memo.patron, memo.slot);
        if let Some(held) = self.memo_table.get(&key)
            && held.timestamp >= memo.timestamp
        {
            return MemoOutcome::AlreadyPassed;
        }
        self.note_memo(memo);
        match self.send_memo(adj, memo) {
            Some(to) => MemoOutcome::Forwarded { to },
            None if self.patron_in(&memo.position.anchor).is_none() => MemoOutcome::StoppedAtRoot,
            None => MemoOutcome::Unroutable,
        }
    }

    /// **This node saying of itself that it runs** (`wire-format.md`
    /// §10.2; design §15.2.2) [author, 2026-11-23]: the memo that marks its
    /// position node actual in every downline table above it, sent
    /// rootward as its slots' memos are.  Dated once a run, so a repeat is
    /// one a table already holds.  Nothing at a root, which has nobody
    /// above it to tell.
    pub fn announce_node(&mut self, adj: &dyn Adjacency) -> Option<Keyhash> {
        let since = *self.node_since.get_or_insert_with(|| (self.clock)());
        let me = self.me();
        let memo = Memo {
            patron: me,
            position: self.position.clone(),
            slot: MEMO_NODE_ACTUAL,
            timestamp: since,
            occupant: Some(me),
        };
        self.send_memo(adj, &memo)
    }

    /// Each slot of `patron` as this node's table settles it: by the open
    /// binding where one holds it, and otherwise by the latest ending.
    pub(crate) fn slot_states(&self, patron: &Keyhash) -> BTreeMap<u8, (Option<Keyhash>, u64)> {
        let mut held: BTreeMap<u8, (Option<Keyhash>, u64)> = BTreeMap::new();
        for b in self.table.bindings() {
            if b.patron != *patron {
                continue;
            }
            let Some(slot) = b.slot else { continue };
            let this = match &b.end {
                None => (Some(b.node), b.from),
                Some((_, ended, _)) => (None, *ended),
            };
            let wins = held.get(&slot).is_none_or(|h| {
                (this.0.is_some() && h.0.is_none())
                    || (this.0.is_some() == h.0.is_some() && this.1 > h.1)
            });
            if wins {
                held.insert(slot, this);
            }
        }
        held
    }

    /// **The memo a light member's change is owed** (`wire-format.md`
    /// §10.2): a stored adoption, departure or disavowal that changed a
    /// slot of a member this node serves, as that member's own statement
    /// about the slot.  A light client holds no session to send one on,
    /// and this node holds every record of its light subtree.  Nothing
    /// for a patron that runs a node, which says so itself, and nothing
    /// for a record that is not a membership change beneath this node.
    fn memo_for_served(&self, object: &[u8]) -> Option<Memo> {
        let rec = Record::parse(object).ok()?;
        let (patron, node) = match rec.tx_type {
            TYPE_ADOPTION | TYPE_DEPARTURE => (rec.field_hash(2)?, rec.field_hash(1)?),
            TYPE_DISAVOWAL => (rec.field_hash(1)?, rec.field_hash(2)?),
            _ => return None,
        };
        let me = self.me();
        if patron == me
            || self.table.is_infra(&patron)
            || !self.table.nearest_infra_is(&me, &patron)
        {
            return None;
        }
        let at = self.path_to(&patron)?;
        // the slot is the one the member's binding names, and what the
        // memo says of it is what the table settled, not the record
        let slot = self
            .table
            .bindings()
            .iter()
            .filter(|b| b.patron == patron && b.node == node)
            .max_by_key(|b| b.from)
            .and_then(|b| b.slot)?;
        let (occupant, timestamp) = *self.slot_states(&patron).get(&slot)?;
        let series = self
            .table
            .bindings()
            .iter()
            .find(|b| b.node == patron && b.open())
            .map_or(1, |b| b.series);
        let mut full = Path {
            bytes: self.position.path.clone(),
            nibbles: self.position.nibbles,
        }
        .indices();
        full.extend(at);
        let p = Path::from_indices(&full);
        Some(Memo {
            patron,
            position: Locator {
                anchor: self.position.anchor,
                path: p.bytes,
                nibbles: p.nibbles,
                seqno: tx::Seqno { series, counter: 0 },
                subnet: self.position.subnet,
            },
            slot: u64::from(slot),
            timestamp,
            occupant,
        })
    }

    /// **Settle the downline table against this node's own records**
    /// (design §15.2.2): its own slots, beneath them the bindings its
    /// table holds, which are signed where a memo is not, and who among
    /// them is marked as running a node.  What the table holds deeper,
    /// from memos, is left as it stands.  A node serves one subnet (design
    /// §3.3), so the bindings beneath its own slots are that subnet's.
    pub fn sync_downline(&mut self) {
        let mut next: Vec<(Keyhash, Vec<u8>)> = Vec::new();
        for (slot, s) in &self.slots {
            let Ok(slot) = u8::try_from(*slot) else {
                continue;
            };
            self.downline
                .settle(&[], slot, s.occupant.is_some(), s.timestamp);
            if let Some(k) = s.occupant {
                // an endpoint record held marks a node; nothing held
                // unmarks one a memo marked
                if self.table.is_infra(&k) {
                    self.downline.mark_node(&[slot], true);
                }
                next.push((k, vec![slot]));
            }
        }
        let mut seen: BTreeSet<Keyhash> = BTreeSet::new();
        while let Some((patron, at)) = next.pop() {
            if !seen.insert(patron) || at.len() >= crate::downline::MAX_REACH {
                continue;
            }
            let held = self.slot_states(&patron);
            for (slot, (occupant, stamp)) in held {
                self.downline.settle(&at, slot, occupant.is_some(), stamp);
                if let Some(k) = occupant {
                    let mut child = at.clone();
                    child.push(slot);
                    if self.table.is_infra(&k) {
                        self.downline.mark_node(&child, true);
                    }
                    next.push((k, child));
                }
            }
        }
    }

    /// Write the memo's row and the patron's position, where a table is
    /// kept: the table, not the update history (§10.2.2).
    fn note_memo(&mut self, memo: &Memo) {
        if self.keeps_memo_table {
            self.memo_table.insert(
                (memo.patron, memo.slot),
                Slot {
                    occupant: memo.occupant,
                    timestamp: memo.timestamp,
                },
            );
            self.memo_positions
                .insert(memo.patron, memo.position.clone());
        }
    }

    /// The other slot this node's table holds the memo's occupant in, if
    /// any: read the other way, by occupant, the table answers the
    /// re-parenting question (§10.2.2).
    fn other_slot_of(&self, memo: &Memo) -> Option<(Keyhash, u64)> {
        let o = memo.occupant?;
        self.memo_table
            .iter()
            .find(|((p, s), row)| {
                // a node-actual row names its own patron, which is no
                // second place that patron is held
                *s != MEMO_NODE_ACTUAL
                    && row.occupant == Some(o)
                    && (*p, *s) != (memo.patron, memo.slot)
            })
            .map(|((p, s), _)| (*p, *s))
    }

    /// This node's subordinate on the way down to `patron`, by anchor and
    /// path as resolution descends (§7.7.2): the child at the next index of
    /// that patron's position after this node's own.
    fn hop_toward(&self, patron: &Keyhash) -> Option<Keyhash> {
        let pos = self.memo_positions.get(patron)?;
        let mine = Path {
            bytes: self.position.path.clone(),
            nibbles: self.position.nibbles,
        }
        .indices();
        let theirs = Path {
            bytes: pos.path.clone(),
            nibbles: pos.nibbles,
        }
        .indices();
        if theirs.len() <= mine.len() || theirs[..mine.len()] != mine[..] {
            return None;
        }
        self.child_at(theirs[mine.len()])
    }

    /// A downward memo (§10.2.4): the intervening nodes are updated on the
    /// way past, and it walks the tree toward the patron whose slot the
    /// memo did not name.  At that patron it stops: its own records say
    /// whether it still holds the subordinate, and nothing compels it.
    fn receive_downward(&mut self, adj: &dyn Adjacency, memo: &Memo, body: &[u8]) -> MemoOutcome {
        let other = if self.keeps_memo_table {
            self.other_slot_of(memo)
        } else {
            None
        };
        self.note_memo(memo);
        if let Some(mine) = memo.occupant.and_then(|o| self.slot_of(&o)) {
            return MemoOutcome::HeldElsewhere {
                patron: memo.patron,
                slot: memo.slot,
                timestamp: memo.timestamp,
                mine,
                forwarded: None,
            };
        }
        match other.and_then(|(p, _)| self.hop_toward(&p)) {
            Some(c) if adj.has_session(&c) => {
                adj.send(&c, FRAME_TOPOLOGY_MEMO, body);
                MemoOutcome::Descended { to: c }
            }
            _ => MemoOutcome::DescentEnded,
        }
    }

    /// A memo naming this node has come back from below.  Confirm it against
    /// this node's own row before acting; a fabricated memo fails here at no
    /// traffic cost (`wire-format.md` §10.2.3).
    fn cycle_check(&mut self, adj: &dyn Adjacency, from: &Keyhash, memo: &Memo) -> MemoOutcome {
        // an empty slot is a row, not a deletion (§10.2.2): a memo about a
        // slot this node emptied is confirmed by the empty row it kept
        let row = self.slots.get(&memo.slot).copied();
        let confirmed = row.is_some_and(|r| r.occupant == memo.occupant);
        if !confirmed {
            // no disavowal, no fetch, no forward, rows unchanged
            return MemoOutcome::Unconfirmed;
        }
        // a cycle repair is a removal, not a disavowal (§10.2.4) [author,
        // 2026-09-21]: the subordinate that forwarded the memo leaves its
        // slot, the vacancy memo goes rootward, and no transaction is
        // minted, stored or pushed; topology is state, not history
        let removed = self.slot_of(from).map(|slot| {
            self.set_slot(slot, None, self.now());
            self.originate_memo(adj, slot);
            *from
        });
        MemoOutcome::CycleConfirmed { removed }
    }

    /// Sign a disavowal of `node` by this node, advancing its own chain: the
    /// operator's act, so only a node holding its seed can.
    pub fn disavow(&mut self, node: &Keyhash, code: Option<u64>) -> Option<Record> {
        let signer = self.signer.clone()?;
        let back = self.archive.next_back_pointers();
        let body = tx::disavowal_body(&back, &self.me(), node, self.now(), code);
        let env = tx::envelope(tx::TYPE_DISAVOWAL, &body, &[signer.as_ref()]);
        let rec = Record::parse(&env).ok()?;
        self.archive.append(rec.clone()).ok()?;
        Some(rec)
    }
}

// ------------------------------------------ the derived view, materialised

/// The derived view written out, so a node that wakes does not replay its
/// whole store to find out where it stands.
///
/// **The store remains the system of record** (`infra-client-requirements.md`
/// §4.3): everything here is a function of it, and everything here is
/// discarded the moment it cannot be shown to still be that function's
/// value.  What a wake saves is the fold, not the truth.
impl NodeView {
    /// The derived state as it goes to disk: the table, the routing slots
    /// this node's own subordinates occupy, and the watermark that says
    /// which store this was derived from.
    pub fn materialise(&self) -> Snapshot {
        let at: Vec<(u64, Txid)> = self.store.seen();
        let folded = rhtn_archive::topology::fold_digest(at.iter().map(|(_, t)| t));
        let mut table = self.table.materialise();
        // the slots ride with the table: they are derived by the same fold,
        // and a restore that took one without the other would hold
        // relationships it could not route on
        let mut slots = Vec::new();
        emit_map_head(&mut slots, self.slots.len());
        for (n, s) in &self.slots {
            emit_uint(&mut slots, *n);
            emit_array_head(&mut slots, 2);
            match &s.occupant {
                Some(k) => emit_bstr(&mut slots, k),
                None => emit_bstr(&mut slots, &[]),
            }
            emit_uint(&mut slots, s.timestamp);
        }
        let mut out = Vec::new();
        emit_array_head(&mut out, 2);
        emit_bstr(&mut out, &table);
        emit_bstr(&mut out, &slots);
        table = out;
        Snapshot {
            folded,
            high: at.last().copied(),
            table,
        }
    }

    /// Bring the derived view up to the store, replaying only what the
    /// snapshot cannot account for.
    ///
    /// A snapshot is used when it parses **and** the store's records above
    /// its watermark are exactly the ones it does not claim to have folded
    /// in.  Anything else — a record that arrived late and sorts below the
    /// watermark, a store that lost records, a snapshot from another
    /// node — fails that count, and the view is discarded and repaired by
    /// reconciliation (design §15.1.1).  **The failure is slow, never
    /// wrong.**
    pub fn restore_materialised<L: Lookup + ?Sized>(
        &mut self,
        snap: Option<&Snapshot>,
        ids: &L,
    ) -> Restored {
        // a store read from the preceding format took every body it found;
        // the ones this node did not sign go now that the identity is known
        let me = self.me();
        self.store.prune_own(&me);
        // **the watermark is taken over the seen-set**, which survives a
        // restart where the acts do not (`infra-client-requirements.md`
        // §4.3 [author, 2026-09-23]).  What a snapshot cannot account for
        // it cannot be caught up with either: the bodies are gone, so the
        // view is discarded and the node repairs by reconciliation rather
        // than by a replay it has no input for.  **The records in force
        // are no such input** [author, 2026-11-25]: they are proof of
        // where an identity stands, and the table is the reference.
        let all: Vec<(u64, Txid)> = self.store.seen();
        let usable = snap.and_then(|s| {
            let later = unfolded(s, &all, |k| *k)?;
            // **every later fact must have its body in hand.**  One that
            // does not is one this copy cannot be caught up with — the
            // ordinary case where the store was written and the snapshot
            // was not — and a copy that cannot account for the facts is
            // discarded whole, never certified current with the gap
            // dropped on the floor.  The rebuild below is the repair by
            // reconciliation §15.1.1 names.
            let mut held = Vec::with_capacity(later.len());
            for i in later {
                held.push(self.store.transaction(&all[i].1)?.bytes.clone());
            }
            self.take_snapshot(s)?;
            Some(held)
        });
        let restored = self.restored_from(usable, ids);
        // what is kept follows the table that came back, whichever way it
        // came
        self.settle_kept();
        restored
    }

    /// The table from a usable snapshot and what arrived after it, or
    /// from nothing where there is none.
    fn restored_from<L: Lookup + ?Sized>(
        &mut self,
        usable: Option<Vec<Vec<u8>>>,
        ids: &L,
    ) -> Restored {
        match usable {
            Some(later) => {
                for bytes in &later {
                    self.apply_stored(bytes, ids);
                }
                // the snapshot's own table carries the marks it folded in,
                // and this covers the records that arrived after it: a
                // watermark over transactions says nothing about them
                self.mark_infrastructure();
                self.adopt_own_position();
                self.sync_downline();
                if later.is_empty() {
                    Restored::Current
                } else {
                    Restored::Extended {
                        folded: later.len(),
                    }
                }
            }
            None => {
                let n = self.rebuild_from_store(ids).records;
                Restored::Replayed { replayed: n }
            }
        }
    }

    /// Install a snapshot's table and slots, keeping what is this run's
    /// rather than last run's: the recovery preference is a standing
    /// choice the operator sets, and reading it back out of a cache would
    /// take a decision that was not made now.
    fn take_snapshot(&mut self, snap: &Snapshot) -> Option<()> {
        let item = parse_all(&snap.table).ok()?;
        let Item::Array(parts) = &item else {
            return None;
        };
        let [Item::Bytes(t), Item::Bytes(s)] = parts.as_slice() else {
            return None;
        };
        let mut table = Table::from_materialised(&snap.table[t.clone()])?;
        let slots = read_slots(&snap.table[s.clone()])?;
        // **whose derived view this is, is this node's own answer and never
        // a snapshot's.**  A copy naming another identity carries that
        // node's subordinate slots, and installing it would lose this
        // node's own; the client's loader already refused one and this did
        // not.
        if table.me.is_some_and(|m| Some(m) != self.table.me) {
            return None;
        }
        table.prefer = self.table.prefer.take();
        if table.me.is_none() {
            table.me = self.table.me;
        }
        self.table = table;
        self.slots = slots;
        Some(())
    }
}

fn read_slots(b: &[u8]) -> Option<BTreeMap<u64, Slot>> {
    let item = parse_all(b).ok()?;
    let Item::Map(m) = &item else { return None };
    let mut out = BTreeMap::new();
    for (k, v) in m {
        let Item::Uint(n) = k else { return None };
        let Item::Array(f) = v else { return None };
        let [Item::Bytes(o), Item::Uint(t)] = f.as_slice() else {
            return None;
        };
        let occ = &b[o.clone()];
        out.insert(
            *n,
            Slot {
                occupant: (!occ.is_empty()).then(|| occ.try_into().ok()).flatten(),
                timestamp: *t,
            },
        );
    }
    Some(out)
}

/// The identity of an acknowledgement: (adoption txid, grandpatron) from
/// fields 1 and 2 (`wire-format.md` §7.5, §10.1).
pub fn ack_pair(bytes: &[u8]) -> Option<(Txid, Keyhash)> {
    let item = rhtn_codec::cbor::parse_all(bytes).ok()?;
    let rhtn_codec::cbor::Item::Map(m) = &item else {
        return None;
    };
    let kh = |k: u64| -> Option<[u8; 32]> {
        match rhtn_codec::cbor::map_get(m, k) {
            Some(rhtn_codec::cbor::Item::Bytes(r)) if r.len() == 32 => {
                bytes[r.clone()].try_into().ok()
            }
            _ => None,
        }
    };
    Some((kh(1)?, kh(2)?))
}

/// The `(grandpatron, node)` parties named by a `SubtreeAck` (`wire-format.md` §7.5).
fn ack_parties(bytes: &[u8]) -> Option<(Keyhash, Keyhash)> {
    let item = rhtn_codec::cbor::parse_all(bytes).ok()?;
    let rhtn_codec::cbor::Item::Map(m) = &item else {
        return None;
    };
    let kh = |k: u64| -> Option<[u8; 32]> {
        match rhtn_codec::cbor::map_get(m, k) {
            Some(rhtn_codec::cbor::Item::Bytes(r)) if r.len() == 32 => {
                bytes[r.clone()].try_into().ok()
            }
            _ => None,
        }
    };
    Some((kh(2)?, kh(3)?))
}
