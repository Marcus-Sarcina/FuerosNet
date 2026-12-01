//! What a client keeps of its own horizon (design §15.1.1;
//! `light-client-requirements.md` §4.2).
//!
//! Enough to resolve every node in the horizon directly, so a patron that
//! is not answering is something to route around rather than something to
//! wait for, and enough to say how far away a party is.
//!
//! **The patron's propagation is the system of record.**  Everything here
//! is a copy of what a serving node pushed; where the two differ, what was
//! pushed wins and this is rewritten.  A client never presents it as
//! authority, to a user or to a counterparty.
//!
//! **The derived shape is stored as derived.**  A wake folds in what
//! arrived since the snapshot was written, and replays the records held
//! only when the snapshot cannot account for them.

use crate::{Keyhash, Txid};
use rhtn_archive::endpoint::{self, EndpointRecord};
use rhtn_archive::record::Record;
use rhtn_archive::topology::{End, Evaluation, Snapshot, Table, unfolded};
use rhtn_archive::tx::Locator;
use rhtn_crypto::verify::Lookup;
use rhtn_crypto::verify::{self, Delegation};
use std::collections::{BTreeMap, BTreeSet};

/// What a wake did with the snapshot it found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Woke {
    /// The snapshot was the record set's value: nothing was folded.
    Current,
    /// The snapshot was behind: this many records were folded onto it.
    Extended {
        /// How many records were folded.
        folded: usize,
    },
    /// No snapshot this copy could be caught up with: none was held, or
    /// the one held could not account for every later fact, so the record
    /// set was replayed whole (TOP-036).
    Replayed {
        /// How many records were replayed.
        replayed: usize,
    },
}

/// Where a node sits, which is what a resolution needs to reach it: the
/// anchor the path is relative to, and the path (`wire-format.md` §7.7.3).
///
/// **Not a locator.** A locator also carries the series and counter of the
/// binding that made it, and those belong to the record that carried them.
/// A place derived from a subordinate's record — the anchor's own, at the
/// empty path — has no series to claim, and claiming one would be
/// inventing what nobody propagated.
pub type Place = rhtn_model::Position;

/// A party, and the subnet a place of theirs is in.
pub type Placement = (Keyhash, Keyhash);

/// Where a party sits, as much of it as addressing that party needs
/// (`wire-format.md` §7.7.2).
///
/// **What a light client can answer for itself** [author, 2026-10-05]: a
/// client holding a peer's position and an address for the node above it
/// needs neither its patron nor its serving node to reach that peer, and
/// the three cases below are the three answers its own copy of its
/// neighbourhood can give.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Upstream {
    /// The node that serves the party, and where it answers: held
    /// already, so nobody is asked anything.
    Known {
        /// The serving node.
        node: Keyhash,
        /// Where it answers, as the `NetworkPoint`s were encoded.
        endpoints: Vec<Vec<u8>>,
        /// What binds it on a dial, where this client holds the identity
        /// (`wire-format.md` §9.1); filled in by [`crate::ceremony::Client`],
        /// which holds the identities, and never by the horizon.
        key_material: Option<Vec<u8>>,
    },
    /// A position and no address, which is what a resolution request is
    /// made of (`wire-format.md` §7.7.3).
    Position {
        /// The anchor the path is relative to.
        anchor: Keyhash,
        /// The path under it, packed two nibbles to a byte.
        path: Vec<u8>,
        /// How many of the packed nibbles are the path's.
        nibbles: u64,
    },
    /// Nothing held: this client cannot place the party at all, so it has
    /// nothing to resolve from and nothing to dial.
    Unknown,
}

/// A node a resolution could be asked of: where it answers, and what
/// binds it on a dial (`wire-format.md` §9.1).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Askable {
    /// The node.
    pub node: Keyhash,
    /// Where it answers, as the `NetworkPoint`s were encoded.
    pub endpoints: Vec<Vec<u8>>,
    /// What binds it, where this client holds the identity.
    pub key_material: Option<Vec<u8>>,
}

/// Everything addressing a party needs that a client can answer from its
/// own state: who serves the party, and — only where that is not held —
/// the infrastructure a resolution could be asked of.
///
/// **The asking set is empty unless a resolution is actually needed.**
/// A resolution request discloses the intent to reach somebody to
/// whoever serves it, so none is prepared speculatively
/// (`light-client-requirements.md` §4.2).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reach {
    /// Who serves the party, as far as this client can say.
    pub upstream: Upstream,
    /// Who could be asked, where the answer above is a bare position.
    pub ask: Vec<Askable>,
}

/// A packed path's nibbles, one per hop (`wire-format.md` §2.1).
fn nibbles_of(path: &[u8], n: u64) -> Vec<u8> {
    (0..usize::try_from(n).unwrap_or(usize::MAX))
        .map_while(|i| {
            path.get(i / 2).map(|b| {
                if i.is_multiple_of(2) {
                    b >> 4
                } else {
                    b & 0x0f
                }
            })
        })
        .collect()
}

/// The packing §2.1 defines: high nibble first, and the unused low nibble
/// of a final odd byte zero.
fn pack(nibbles: &[u8]) -> (Vec<u8>, u64) {
    let mut out = vec![0u8; nibbles.len().div_ceil(2)];
    for (i, v) in nibbles.iter().enumerate() {
        if i.is_multiple_of(2) {
            out[i / 2] |= v << 4;
        } else {
            out[i / 2] |= v & 0x0f;
        }
    }
    (out, nibbles.len() as u64)
}

/// What ingesting a propagated record did here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Took {
    /// Held, and the table moved.
    Applied,
    /// Already held: propagation repeats, and a repeat is not news.
    Duplicate,
    /// Not well-formed, not signed by whom it names, or refused by the
    /// table.  Nothing here changed.
    Refused,
    /// Signed by a party whose material this client does not hold yet:
    /// held until it does, as a node holds an object for a signer's key
    /// (`wire-format.md` §10.1.1), and applied then.  What a client
    /// restored from its phrase sees of the serving node's whole replay.
    Pending,
    /// Equal `seqno`, different signed contents (`wire-format.md`
    /// §10.1.2): the pair is malformed, **neither** is current now, and
    /// what was held is dropped.  Repaired by re-resolving (§7.7).
    Conflict,
    /// A second endpoint line for a subject already placed, in a series
    /// nothing this client holds proves current.  Not taken; a client
    /// floods nothing, so §10.1.2 leaves dropping it and letting the
    /// patron re-propagate a local choice.
    Unproved,
}

/// The topology a client holds, and the fold over it.
///
/// The record set is bounded by what a patron floods, which is bounded by
/// the horizon (design §15.1); [`Horizon::prune`] drops what has left it.
#[derive(Default)]
pub struct Horizon {
    me: Keyhash,
    /// What the serving node propagated, by txid: this client's own
    /// seen-set.  Kept because the table is a fold over it and a fold
    /// needs its input to be re-runnable.
    /// **The seen-set**: what this client took, by identifier and effective
    /// time.  All it keeps of a transaction it was no party to — that it
    /// took it, and the shape it produced (`infra-client-requirements.md`
    /// §4.3, design §15.1.1 [author, 2026-09-23]) — and what the derived
    /// copy's watermark is taken over.
    seen: BTreeMap<Txid, u64>,
    /// The seen facts applied to the **current** table generation, kept in
    /// memory only.  Seen and applied part company when a derived copy is
    /// discarded: the seen-set survives, the table starts again, and a
    /// record the serving node repropagates must be applied although it is
    /// not news — which is TOP-036's *earned again by propagation and
    /// fetch* made mechanical.  Forwarding suppression and counting stay
    /// on the seen-set, where they were.
    applied: std::collections::BTreeSet<Txid>,
    /// `(patron, node)` for every relationship a patron ended with
    /// prejudice: what the evaluation of a disavowal came to, kept where
    /// the disavowal itself is not.
    determinations: BTreeSet<(Keyhash, Keyhash)>,
    /// The bodies of what it took, held while the process runs so the fold
    /// can read them.  **Never written**: the act lives in the archives of
    /// the parties to it.
    records: BTreeMap<Txid, Vec<u8>>,
    /// The fold's result.
    pub table: Table,
    /// Where each node was last said to be, so it can be reached without
    /// asking anyone (design §15.1.1).  A node's own adoption puts it
    /// here; the anchor its path is relative to is here too, at the empty
    /// path, which is what that anchor being the anchor means.
    ///
    /// **Keyed by party *and* subnet.**  A party adopted under two patrons
    /// is in two of them (`wire-format.md` §2.3: a node bound under two
    /// patrons keeps two series), and its path in one says nothing about
    /// its path in the other.  Keyed by party alone the second record
    /// would replace the first, and this client would hold one of the two
    /// places a party actually has with no way to tell which.
    places: BTreeMap<Placement, Place>,
    /// The locator as propagated, for the nodes a record placed.  A party
    /// this client only knows the position of, because a subordinate's
    /// record named it as an anchor, is in `places` and not here.
    locators: BTreeMap<Placement, Locator>,
    /// Where the infrastructure in this horizon answers, from the endpoint
    /// records the patron flooded (`wire-format.md` §7.6).
    ///
    /// **Only infra nodes publish one**, so holding a record is also what
    /// says its publisher is infrastructure — the same evidence a node
    /// reads it as [author, 2026-09-14]. Without these a client holds a
    /// shape with no addresses in it: it can say who its patron's siblings
    /// are and not reach any of them.
    endpoints: BTreeMap<(Keyhash, u32), EndpointRecord>,
    /// The delegations of the parties in the horizon, one per delegating
    /// keyhash, the newest by `not_before` (`light-client-requirements.md`
    /// §4.2) [author, 2026-09-21]: what binds a delegated peer on a direct
    /// path without waiting for its frame.  Current state, never a history
    /// of keys.
    delegations: BTreeMap<Keyhash, Delegation>,
    /// `(subject, series, counter)` retired by an equivocation: neither
    /// content is current and no later one for that pair is taken
    /// (`wire-format.md` §10.1.2).
    conflicts: BTreeSet<(Keyhash, u32, u32)>,
    /// Records whose signatures could not be checked, by the signer whose
    /// material is missing: what the node's replay is to a client that
    /// knows nobody yet, applied when the material comes — from an
    /// introduction, a first message, or a peer's returned blob.  Bounded
    /// by [`PENDING_MAX`] records in all; the oldest held goes first.
    pending: BTreeMap<Keyhash, Vec<Vec<u8>>>,
}

/// The most records held pending a signer's material, in all.
pub const PENDING_MAX: usize = 512;

/// Whether `bytes` is a peering record naming exactly `a` and `b`.
pub fn peering_names(bytes: &[u8], a: &Keyhash, b: &Keyhash) -> bool {
    let Ok(rec) = Record::parse(bytes) else {
        return false;
    };
    if rec.tx_type != rhtn_archive::tx::TYPE_PEERING {
        return false;
    }
    let (Some(x), Some(y)) = (rec.field_hash(1), rec.field_hash(2)) else {
        return false;
    };
    (x == *a && y == *b) || (x == *b && y == *a)
}

/// **Where a party runs, as the record says it**: the provider, and the
/// zone that provider calls the place (`wire-format.md` §4.4 fields 2 and
/// 4).
///
/// **The pair is the unit and the ASN is the key of it** [author,
/// 2026-11-06]: dispersal by ASN alone remediates the provider, and
/// dispersal by ASN *and* zone also remediates what attaches to a place —
/// war, disaster, the grid, the backbone, a local government (design
/// §3.4). The zone is a provider's own word, so it means nothing apart
/// from its ASN, which is why it refines a key rather than being one.
pub type ProviderZone = (u64, Option<String>);

/// The place in a peering's address field, where that field is a network
/// point carrying an ASN (`wire-format.md` §4.4: a point's field 2, absent
/// where the peer did not state it; field 4 is the zone beside it).
/// **Nothing where the field is a locator**: that peer runs no instance,
/// so it is inside no provider.
///
/// **A zone with no ASN is nothing here**, not a place of its own: two
/// providers' words for a city are not comparable without a geography
/// this client does not hold.
fn place_at(body: &[u8], field: u64) -> Option<ProviderZone> {
    use rhtn_codec::cbor::{Item, as_uint, map_get, parse_all, value_slice};
    let r = value_slice(body, field)?;
    let buf = &body[r];
    let item = parse_all(buf).ok()?;
    let Item::Map(m) = &item else { return None };
    // a locator's field 1 is a 32-byte anchor; a point's is four octets
    match map_get(m, 1) {
        Some(Item::Bytes(b)) if b.len() == 4 => {}
        _ => return None,
    }
    let asn = map_get(m, 2).and_then(as_uint)?;
    // the ranges a parse hands back are into `buf`, not into `body`
    let zone = match map_get(m, 4) {
        Some(Item::Text(t)) => std::str::from_utf8(&buf[t.clone()])
            .ok()
            .map(str::to_string),
        _ => None,
    };
    Some((asn, zone))
}

impl Horizon {
    /// An empty horizon belonging to `me`, holding no record.
    pub fn new(me: Keyhash) -> Horizon {
        Horizon {
            me,
            seen: BTreeMap::new(),
            applied: BTreeSet::new(),
            determinations: BTreeSet::new(),
            records: BTreeMap::new(),
            table: Table::with_me(me),
            places: BTreeMap::new(),
            locators: BTreeMap::new(),
            endpoints: BTreeMap::new(),
            delegations: BTreeMap::new(),
            conflicts: BTreeSet::new(),
            pending: BTreeMap::new(),
        }
    }

    /// How many records are held pending a signer's material.
    pub fn pending(&self) -> usize {
        self.pending.values().map(Vec::len).sum()
    }

    /// Hold `bytes` until `missing`'s material comes, the oldest held
    /// going where the bound is met.
    fn park(&mut self, missing: Keyhash, bytes: &[u8]) {
        let held = self.pending.entry(missing).or_default();
        if held.iter().any(|b| b == bytes) {
            return;
        }
        held.push(bytes.to_vec());
        while self.pending() > PENDING_MAX {
            let Some(first) = self.pending.keys().next().copied() else {
                break;
            };
            let list = self.pending.get_mut(&first).expect("a key just read");
            list.remove(0);
            if list.is_empty() {
                self.pending.remove(&first);
            }
        }
    }

    /// Remove and return every propagated record waiting on `who`'s key
    /// material, oldest first, so a caller that can also inspect carried
    /// identities (`Client::take_propagated`) can re-ingest them in order.
    pub fn take_pending(&mut self, who: &Keyhash) -> Vec<Vec<u8>> {
        let Some(mut held) = self.pending.remove(who) else {
            return Vec::new();
        };
        held.sort_by_key(|b| Record::parse(b).map(|r| (r.effective, r.txid)).ok());
        held
    }

    /// **`who`'s material is held now**: whatever waited on it is taken
    /// again, oldest first, each parking anew under the next signer still
    /// missing.  How many applied.
    pub fn material_arrived<L: Lookup + ?Sized>(&mut self, who: &Keyhash, ids: &L) -> usize {
        let held = self.take_pending(who);
        let mut applied = 0;
        for bytes in held {
            if matches!(self.ingest(&bytes, ids), Took::Applied) {
                applied += 1;
            }
        }
        if applied > 0 {
            tracing::info!(target: "hz", who = %crate::diag::id8(who), applied, "hz.pending.applied");
        }
        applied
    }

    /// Whose horizon this is.
    pub fn me(&self) -> Keyhash {
        self.me
    }

    /// Take the delegation of a serving node this client has actively attached
    /// to (`wire-format.md` §8.2 field 6): verified under `ids` and required
    /// to name `serving`, so `NodeKey` replies signed by a delegated serving
    /// node verify even before a topology record places `serving` in the
    /// horizon. Does not widen [`ingest_delegation`] for propagated gossip.
    pub fn ingest_serving_delegation<L: Lookup + ?Sized>(
        &mut self,
        serving: &Keyhash,
        bytes: &[u8],
        ids: &L,
    ) -> Took {
        let Ok(d) = verify::delegation(ids, bytes) else {
            return Took::Refused;
        };
        if d.keyhash != *serving {
            return Took::Refused;
        }
        if self
            .delegations
            .get(&d.keyhash)
            .is_some_and(|held| held.not_before >= d.not_before)
        {
            return Took::Duplicate;
        }
        self.delegations.insert(d.keyhash, d);
        Took::Applied
    }

    /// Take a delegation the serving node propagated (`wire-format.md`
    /// §10.1): stored when it verifies under the delegating keyhash's
    /// material and that keyhash is a party this client can place, the
    /// newest per keyhash kept and the rest dropped.
    pub fn ingest_delegation<L: Lookup + ?Sized>(&mut self, bytes: &[u8], ids: &L) -> Took {
        let took = self.ingest_delegation_in(bytes, ids);
        tracing::debug!(target: "hz", kind = "delegation", took = ?took, "hz.took");
        took
    }

    fn ingest_delegation_in<L: Lookup + ?Sized>(&mut self, bytes: &[u8], ids: &L) -> Took {
        let Ok(d) = verify::delegation(ids, bytes) else {
            return Took::Refused;
        };
        // bounded by the horizon, as the records are: a delegation of a
        // party this client cannot place is not one it will dial
        if d.keyhash != self.me && self.distance(&d.keyhash).is_none() {
            return Took::Refused;
        }
        if self
            .delegations
            .get(&d.keyhash)
            .is_some_and(|held| held.not_before >= d.not_before)
        {
            return Took::Duplicate;
        }
        self.delegations.insert(d.keyhash, d);
        Took::Applied
    }

    /// The delegations held, as they go to the device's own storage
    /// beside the snapshot: current state this client verified when it
    /// took them, and not a history.
    pub fn delegations_held(&self) -> Vec<u8> {
        use rhtn_codec::encode::*;
        let mut out = Vec::new();
        emit_array_head(&mut out, self.delegations.len());
        for d in self.delegations.values() {
            emit_array_head(&mut out, 4);
            emit_bstr(&mut out, &d.key);
            emit_bstr(&mut out, &d.keyhash);
            emit_uint(&mut out, d.not_before);
            emit_uint(&mut out, d.not_after);
        }
        out
    }

    /// Put held delegations back, whole or not at all.
    pub fn restore_delegations(&mut self, b: &[u8]) -> Option<usize> {
        use crate::durable::*;
        let item = rhtn_codec::cbor::parse_all(b).ok()?;
        let mut held = BTreeMap::new();
        for d in array(&item)? {
            let [key, keyhash, nb, na] = array(d)?.as_slice() else {
                return None;
            };
            let d = Delegation {
                key: fixed::<32>(b, key)?,
                keyhash: fixed::<32>(b, keyhash)?,
                not_before: uint(nb)?,
                not_after: uint(na)?,
            };
            held.insert(d.keyhash, d);
        }
        let n = held.len();
        self.delegations = held;
        Some(n)
    }

    /// The delegation held for a party in the horizon.
    pub fn delegation(&self, keyhash: &Keyhash) -> Option<&Delegation> {
        self.delegations.get(keyhash)
    }

    /// The held delegation naming transport key `key`.
    pub fn delegation_by_key(&self, key: &[u8; 32]) -> Option<&Delegation> {
        self.delegations.values().find(|d| d.key == *key)
    }

    /// How many delegations are held.
    pub fn delegations(&self) -> usize {
        self.delegations.len()
    }

    /// Take an endpoint record the serving node propagated.
    ///
    /// Bounded by the same horizon the records are: one for a party this
    /// client cannot place is not a party it has any use for an address
    /// of.
    pub fn ingest_endpoint<L: Lookup + ?Sized>(&mut self, bytes: &[u8], ids: &L) -> Took {
        let took = self.ingest_endpoint_in(bytes, ids);
        tracing::debug!(target: "hz", kind = "endpoint", took = ?took, "hz.took");
        took
    }

    fn ingest_endpoint_in<L: Lookup + ?Sized>(&mut self, bytes: &[u8], ids: &L) -> Took {
        let Ok(er) = EndpointRecord::parse(bytes) else {
            return Took::Refused;
        };
        if er.signature_checks(ids) == Some(false) {
            return Took::Refused;
        }
        if self.table.distance(&self.me, &er.node, 2).is_none() {
            return Took::Refused;
        }
        let key = (er.node, er.seqno.series);
        // **§10.1.2's rule, the same one a node applies** — decided in
        // `rhtn-archive` and stored here.  This client's series evidence
        // is its own table: an open binding's series is the one the
        // relationship is in, which a reissue moves and an adoption opens.
        let proved = self
            .table
            .bindings()
            .iter()
            .any(|b| b.node == er.node && b.open() && b.series == er.seqno.series);
        let line = endpoint::decide(
            self.endpoints.get(&key),
            &er,
            self.conflicts
                .contains(&(er.node, er.seqno.series, er.seqno.counter)),
            self.endpoints
                .keys()
                .any(|(n, ser)| *n == er.node && *ser != er.seqno.series),
            proved,
        );
        match line {
            endpoint::Line::Duplicate => return Took::Duplicate,
            endpoint::Line::Conflict => {
                // neither content is current, and the pair is retired: a
                // holder that kept the earlier one would let arrival order
                // split the view
                self.endpoints.remove(&key);
                self.conflicts
                    .insert((er.node, er.seqno.series, er.seqno.counter));
                return Took::Conflict;
            }
            endpoint::Line::Unproved => return Took::Unproved,
            endpoint::Line::Current => {}
        }
        // **holding it is what marks the publisher infrastructure**: §7.6
        // has only infra nodes publish, and nothing else distinguishes the
        // two from outside.
        self.table.mark_infra(er.node);
        self.endpoints.insert(key, er);
        Took::Applied
    }

    /// Where `node` says it answers, across every line it published on,
    /// as the `NetworkPoint`s were encoded.
    ///
    /// **Left encoded on the way out** because the type that reads one
    /// belongs to the transport, and a client's copy of its own
    /// neighbourhood has no business depending on a socket library.
    pub fn endpoints_of(&self, node: &Keyhash) -> Vec<Vec<u8>> {
        if self.table.distance(&self.me, node, 2).is_none() {
            return Vec::new();
        }
        let mut out: Vec<Vec<u8>> = Vec::new();
        for (_, e) in self.endpoints.range((*node, 0)..=(*node, u32::MAX)) {
            for p in &e.endpoints {
                if !out.contains(p) {
                    out.push(p.clone());
                }
            }
        }
        out
    }

    /// **Whether `node` published an endpoint record on `series`**
    /// (`wire-format.md` §7.6).
    ///
    /// The series is what ties a record to a subnet: an endpoint record
    /// names a node and its addresses and no subnet, and is signed on
    /// the line its publisher holds in the subnet it serves
    /// ([`crate::ceremony::Client::endpoint_record_in`]). So *is there
    /// an infra node of mine in this subnet* is this question, asked of
    /// this key on the line it holds there.
    pub fn infra_on(&self, node: &Keyhash, series: u32) -> bool {
        self.endpoints.contains_key(&(*node, series))
    }

    /// The infrastructure this client can reach without asking anyone: the
    /// parties in its horizon that have published an endpoint record, with
    /// where each answers.
    ///
    /// **This is what routing around an unanswering node is made of**
    /// (`light-client-requirements.md` §4.2): a client that had to ask its
    /// patron where the alternatives are cannot use them when the patron
    /// is the thing that is down.
    pub fn reachable_infra(&self) -> Vec<(Keyhash, Vec<Vec<u8>>)> {
        let inside = self.table.horizon(&self.me, 2);
        let mut seen: Vec<Keyhash> = self
            .endpoints
            .keys()
            .map(|(n, _)| *n)
            .filter(|n| inside.contains(n))
            .collect();
        seen.dedup();
        seen.into_iter()
            .map(|n| (n, self.endpoints_of(&n)))
            .collect()
    }

    /// Who serves `peer`, and where: the nearest ancestor in a subnet
    /// this client can place `peer` in that has published an endpoint
    /// record (`wire-format.md` §7.6, §7.7.2 — resolution terminates at
    /// the nearest infrastructure ancestor, which is the node the target
    /// attaches to).
    ///
    /// **Holding an endpoint record is what says a party is
    /// infrastructure** [author, 2026-09-14], so the nearest ancestor
    /// holding one is the nearest infra ancestor; no type is read off a
    /// position, because type is not a function of position
    /// (`light-client-requirements.md` §4.2).
    ///
    /// **A party that published one is its own upstream.**  That is
    /// §7.7.3's empty residual: the target *is* the serving node, and a
    /// client addressing an infra node addresses it directly.
    ///
    /// Bounded by the horizon throughout, since both of the stores this
    /// reads are.
    pub fn upstream_of(&self, peer: &Keyhash) -> Upstream {
        self.upstream_among(peer, &self.places_of(peer))
    }

    /// **The same walk, held to one of the peer's addresses** — the subnet
    /// whose anchor is `anchor` [author, 2026-11-11: *"Outbound messages
    /// attempt to reach the recipient through the last subnet from which a
    /// message by that user was received"*]. Unknown where the peer has no
    /// place there, which the caller reads as *fall back to every address*.
    pub fn upstream_of_in(&self, peer: &Keyhash, anchor: &Keyhash) -> Upstream {
        let places: Vec<&Place> = self
            .places_of(peer)
            .into_iter()
            .filter(|p| p.anchor == *anchor)
            .collect();
        if places.is_empty() && self.endpoints_of(peer).is_empty() {
            return Upstream::Unknown;
        }
        self.upstream_among(peer, &places)
    }

    /// **One upstream per address the peer is known at**, each with its
    /// anchor — for a first message, which floods every subnet known for
    /// its recipient [author, 2026-11-11]. A peer addressable itself is one
    /// entry under no anchor.
    pub fn upstreams_of(&self, peer: &Keyhash) -> Vec<(Keyhash, Upstream)> {
        let own = self.endpoints_of(peer);
        if !own.is_empty() {
            return vec![(
                [0u8; 32],
                Upstream::Known {
                    node: *peer,
                    endpoints: own,
                    key_material: None,
                },
            )];
        }
        self.places_of(peer)
            .into_iter()
            .map(|p| {
                (
                    p.anchor,
                    self.upstream_among(peer, std::slice::from_ref(&p)),
                )
            })
            .collect()
    }

    /// The walk over the given places of `peer`: the peer itself where it
    /// has an address, else the deepest known node with one on any of
    /// those paths, else the first place as a position to ask a
    /// resolution about, else nothing.
    /// **The node above `node`** (design §14.1.2) [author, 2026-11-17]:
    /// the nearest ancestor in a subnet this client can place `node` in
    /// that has published an endpoint record, `node` itself excluded, with
    /// where it answers. What a client fails over to once its serving
    /// node's siblings have not answered; found here because the client
    /// cannot ask anyone where it is when its own node is the one dark.
    pub fn above(&self, node: &Keyhash) -> Option<(Keyhash, Vec<Vec<u8>>)> {
        self.nearest_infra_above(node, &self.places_of(node))
    }

    /// The longest proper prefix of `peer`'s places held by a party with
    /// an endpoint record: the nearest ancestor, not any ancestor.  An
    /// anchor sits at the empty path, so it is the last candidate rather
    /// than a special case.
    fn nearest_infra_above(
        &self,
        peer: &Keyhash,
        places: &[&Place],
    ) -> Option<(Keyhash, Vec<Vec<u8>>)> {
        let mut best: Option<(u64, Keyhash, Vec<Vec<u8>>)> = None;
        for p in places {
            let theirs = nibbles_of(&p.path, p.nibbles);
            for ((node, anchor), place) in &self.places {
                if *anchor != p.anchor || node == peer || place.nibbles >= p.nibbles {
                    continue;
                }
                let hops = nibbles_of(&place.path, place.nibbles);
                if !theirs.starts_with(&hops) {
                    continue;
                }
                let endpoints = self.endpoints_of(node);
                if endpoints.is_empty() {
                    continue;
                }
                if best.as_ref().is_none_or(|(n, _, _)| place.nibbles > *n) {
                    best = Some((place.nibbles, *node, endpoints));
                }
            }
        }
        best.map(|(_, node, endpoints)| (node, endpoints))
    }

    fn upstream_among(&self, peer: &Keyhash, places: &[&Place]) -> Upstream {
        let own = self.endpoints_of(peer);
        if !own.is_empty() {
            return Upstream::Known {
                node: *peer,
                endpoints: own,
                key_material: None,
            };
        }
        if let Some((node, endpoints)) = self.nearest_infra_above(peer, places) {
            return Upstream::Known {
                node,
                endpoints,
                key_material: None,
            };
        }
        // a position with no address above it: there is something to ask
        // a resolution about. **Which subnet is the caller's to say**
        // [author, 2026-11-11] — the one the last message came by, or
        // every one for a first message — where this once took the first
        // as good as any
        match places.first() {
            Some(p) => Upstream::Position {
                anchor: p.anchor,
                path: p.path.clone(),
                nibbles: p.nibbles,
            },
            None => Upstream::Unknown,
        }
    }

    /// Whether this horizon has already taken `txid`.
    pub fn holds(&self, txid: &Txid) -> bool {
        self.seen.contains_key(txid)
    }

    /// `(patron, node)` for every relationship a patron ended **with
    /// prejudice** in what this client holds (`wire-format.md` §4.3).
    ///
    /// **Read from the records, not from the binding's end.** Whichever of
    /// a departure and a disavowal reached the fold first is the one the
    /// binding records, and design §18.5 is explicit that a member does
    /// not order the two — so a determination that lost the race is still
    /// a determination the patron made and this client holds.
    pub fn determinations(&self) -> Vec<(Keyhash, Keyhash)> {
        self.determinations.iter().copied().collect()
    }

    /// Note what a record determined, at the moment it is taken: the
    /// disavowal itself is not kept, and this is what it came to.
    fn note_determination(&mut self, rec: &Record) {
        if rec.tx_type != rhtn_archive::tx::TYPE_DISAVOWAL {
            return;
        }
        // §4.3 puts the reason in field 4; absent, nothing is alleged
        if !rec.field_uint(4).is_some_and(End::band) {
            return;
        }
        if let (Some(patron), Some(node)) = (rec.field_hash(1), rec.field_hash(2)) {
            self.determinations.insert((patron, node));
        }
    }

    /// How many records are held.
    pub fn records(&self) -> usize {
        self.seen.len()
    }

    /// Take a record the serving node propagated.
    ///
    /// **Evidence is not dereferenced.**  What a client holds about two
    /// other parties is a position and not a weighed edge, which is what
    /// `Evaluation::Deferred` records (`wire-format.md` §3.4); a client
    /// that refused every adoption whose presence record it does not hold
    /// would hold almost no horizon at all.
    pub fn ingest<L: Lookup + ?Sized>(&mut self, bytes: &[u8], ids: &L) -> Took {
        let took = self.ingest_in(bytes, ids);
        // parsed again for the event alone, in a build that has events
        if tracing::event_enabled!(target: "hz", tracing::Level::DEBUG) {
            let txid = Record::parse(bytes)
                .map(|r| crate::diag::id8(&r.txid))
                .unwrap_or_default();
            tracing::debug!(target: "hz", kind = "record", %txid, took = ?took, "hz.took");
        }
        took
    }

    fn ingest_in<L: Lookup + ?Sized>(&mut self, bytes: &[u8], ids: &L) -> Took {
        let Ok(rec) = Record::parse(bytes) else {
            return Took::Refused;
        };
        // **seen is not the same as applied.**  Seen suppresses counting
        // and forwarding, and it survives a wake that discards the derived
        // copy; applied says the CURRENT table reflects the record.  After
        // a discard the two part company, and a repropagated record this
        // client has seen is exactly the repair TOP-036 promises — taken
        // again, counted never.
        if self.seen.contains_key(&rec.txid) && self.applied.contains(&rec.txid) {
            return Took::Duplicate;
        }
        match self
            .table
            .apply_with(&rec, ids, &self.records, None, Evaluation::Deferred)
        {
            Ok(_) => {}
            Err(rhtn_archive::topology::Refusal::Signatures(
                rhtn_archive::record::SigStatus::Unverifiable { missing },
            )) => {
                self.park(missing, bytes);
                return Took::Pending;
            }
            Err(_) => return Took::Refused,
        }
        self.note_locator(&rec);
        self.note_end(&rec);
        self.note_determination(&rec);
        self.seen.insert(rec.txid, rec.effective);
        self.applied.insert(rec.txid);
        self.records.insert(rec.txid, bytes.to_vec());
        Took::Applied
    }

    /// A record that ended a binding moves an address, not just an edge.
    ///
    /// **The table and the address book answer different questions**
    /// [author, 2026-09-14].  The fold closes the binding, and that is the
    /// whole of what the topology says.  What a holder still needs is a way
    /// to reach the party: it has left the place its old path named, and
    /// every path under it named through that patron is now wrong by one
    /// ancestor.  So an observer that saw the ending **re-anchors the
    /// departed party on itself and rewrites the subtree beneath it**,
    /// which is what a root is — `Locator::root`'s empty path, arrived at
    /// by subtraction rather than by minting.
    ///
    /// **Only where the party has no patron left in that subnet.** A node
    /// bound twice in one subnet is not a state the tree admits, but a
    /// disavowal racing a re-adoption can leave one binding open, and a
    /// party still placed under a patron is not a root of anything.
    fn note_end(&mut self, rec: &Record) {
        let Some((node, anchor)) = self
            .table
            .bindings()
            .iter()
            .find(|b| matches!(&b.end, Some((t, _, _)) if *t == rec.txid))
            .and_then(|b| b.anchor.map(|a| (b.node, a)))
        else {
            return;
        };
        if anchor == node
            || self
                .table
                .bindings()
                .iter()
                .any(|b| b.node == node && b.anchor == Some(anchor) && b.open())
        {
            return;
        }
        self.reanchor(node, anchor);
    }

    /// Move `node` and everything placed beneath it out of `anchor`'s
    /// subnet and under `node` itself, each path shortened by the prefix
    /// that reached `node`.
    fn reanchor(&mut self, node: Keyhash, anchor: Keyhash) {
        let Some(base) = self
            .places
            .get(&(node, anchor))
            .map(|p| nibbles_of(&p.path, p.nibbles))
        else {
            return;
        };
        // **an empty prefix is every path in the subnet**, and a party at
        // the empty path under an anchor that is not itself is malformed
        // (`wire-format.md` §2.1's self-anchor is the only empty one).
        // Moving the whole subnet on one is not a repair.
        if base.is_empty() {
            return;
        }
        let moved: Vec<(Keyhash, Vec<u8>)> = self
            .places
            .iter()
            .filter(|((_, a), _)| *a == anchor)
            .filter_map(|((x, _), p)| {
                nibbles_of(&p.path, p.nibbles)
                    .strip_prefix(&base[..])
                    .map(|rest| (*x, rest.to_vec()))
            })
            .collect();
        for (x, rest) in moved {
            self.places.remove(&(x, anchor));
            // **the propagated locator goes with it**: it named a position
            // in a subnet this party has left, and nobody has propagated a
            // replacement.  A place with no locator is the ordinary state
            // of a party known only by where it sits.
            self.locators.remove(&(x, anchor));
            let (path, nibbles) = pack(&rest);
            self.places.insert(
                (x, node),
                Place {
                    anchor: node,
                    path,
                    nibbles,
                },
            );
        }
    }

    /// An adoption names where its subject sits, and that is the whole of
    /// what a client needs to reach it (`wire-format.md` §2.3).  A later
    /// one for the same party replaces the earlier, which is what makes
    /// the propagated version the system of record here.
    fn note_locator(&mut self, rec: &Record) {
        let (Some(node), Some(loc)) = (rec.field_hash(1), rec.locator()) else {
            return;
        };
        // **a party placed under someone is not its own anchor.** An
        // ending may have re-anchored it on itself ([`Horizon::reanchor`]);
        // an adoption propagated afterwards says that is over, and leaving
        // the self-anchor would have this client holding a party as a root
        // and as a subordinate at once.  What was placed *beneath* it stays
        // where it was put: nothing translates a path when an ancestor
        // moves (design §12.6.2), and those go stale as any other does.
        if node != loc.anchor {
            self.places.remove(&(node, node));
        }
        self.places.insert(
            (node, loc.anchor),
            Place {
                anchor: loc.anchor,
                path: loc.path.clone(),
                nibbles: loc.nibbles,
            },
        );
        // the anchor a path is relative to sits at the empty path under
        // itself: a fact the record states rather than one derived from it
        self.places
            .entry((loc.anchor, loc.anchor))
            .or_insert(Place {
                anchor: loc.anchor,
                path: Vec::new(),
                nibbles: 0,
            });
        self.locators.insert((node, loc.anchor), loc);
    }

    /// Where `node` sits, for a resolution this client runs itself.
    ///
    /// **Bounded by the horizon on the way out**
    /// (`light-client-requirements.md` §4.2), not by remembering to prune.
    /// An ending moves a place rather than deleting one ([`Horizon::note_end`]),
    /// so a party that left one subnet is still in the map — under itself —
    /// until [`Horizon::prune`] drops what the horizon no longer covers, and
    /// a replay reaches the same map by the same route.  Reading through the
    /// current bound makes the replayed view and the incremental one agree by
    /// construction.
    /// Every subnet this client can place `node` in, ordered by anchor.
    ///
    /// **Plural because a party may be in more than one**, and a caller
    /// that took one of several without saying which would be asserting
    /// something the records do not.
    pub fn places_of(&self, node: &Keyhash) -> Vec<&Place> {
        if self.table.distance(&self.me, node, 2).is_none() {
            return Vec::new();
        }
        self.places
            .range((*node, [0; 32])..=(*node, [0xff; 32]))
            .map(|(_, p)| p)
            .collect()
    }

    /// Where `node` sits in the subnet `anchor` names, if this client can
    /// place it there.
    pub fn place_in(&self, node: &Keyhash, anchor: &Keyhash) -> Option<&Place> {
        self.table.distance(&self.me, node, 2)?;
        self.places.get(&(*node, *anchor))
    }

    /// The locator a record carried for `node`, series and counter
    /// included.  A node this client places only as an anchor has none.
    ///
    /// Bounded by the horizon, as [`Horizon::place`] is and for the same
    /// reason.
    pub fn locators_of(&self, node: &Keyhash) -> Vec<&Locator> {
        if self.table.distance(&self.me, node, 2).is_none() {
            return Vec::new();
        }
        self.locators
            .range((*node, [0; 32])..=(*node, [0xff; 32]))
            .map(|(_, l)| l)
            .collect()
    }

    /// The locator a record carried for `node` in the subnet `anchor`
    /// names.
    pub fn locator_in(&self, node: &Keyhash, anchor: &Keyhash) -> Option<&Locator> {
        self.table.distance(&self.me, node, 2)?;
        self.locators.get(&(*node, *anchor))
    }

    /// Every node this client can place without asking anyone, inside the
    /// horizon and no wider.
    pub fn resolvable(&self) -> Vec<Keyhash> {
        let inside = self.table.horizon(&self.me, 2);
        let mut out: Vec<Keyhash> = self
            .places
            .keys()
            .map(|(n, _)| *n)
            .filter(|n| inside.contains(n))
            .collect();
        out.dedup();
        out
    }

    /// The parties one adoption or sibling edge away.
    ///
    /// **Named because the flow metric asks for it**: an evaluator builds
    /// its graph from the edges it holds, and the first ring is where a
    /// client's own evidence is densest.
    pub fn adjacent(&self) -> Vec<Keyhash> {
        self.table
            .horizon(&self.me, 1)
            .into_iter()
            .filter(|k| *k != self.me)
            .collect()
    }
    /// **Where this horizon has seen each party peering from, by provider
    /// and zone** (`light-client-requirements.md` §6; design §3.4): a
    /// peering record carries each endpoint's address and, where that
    /// endpoint runs an instance, its ASN and the zone the provider calls
    /// that place, so this is the whole of what one operator can see of
    /// concentration. A party seen at two places counts at both; a party
    /// whose field holds a locator rather than a point runs no instance
    /// and counts nowhere.
    ///
    /// **Keyed by the pair** [author, 2026-11-06], because the two answer
    /// different risks: see [`ProviderZone`]. A point stating an ASN and no zone
    /// is a place of its own — the provider, somewhere unstated — and not
    /// a member of any of its zones, since nothing here may guess which.
    ///
    /// **Nothing beyond the horizon is counted**, which is design
    /// §16.3.1's bound read the honest way: what is held is what was
    /// propagated here.
    pub fn places_seen(&self) -> BTreeMap<ProviderZone, BTreeSet<Keyhash>> {
        let mut out: BTreeMap<ProviderZone, BTreeSet<Keyhash>> = BTreeMap::new();
        for bytes in self.records.values() {
            let Ok(rec) = Record::parse(bytes) else {
                continue;
            };
            if rec.tx_type != rhtn_archive::tx::TYPE_PEERING {
                continue;
            }
            let body = &rec.bytes[rec.body.clone()];
            for (party, field) in [(1u64, 3u64), (2, 4)] {
                let Some(who) = rec.field_hash(party) else {
                    continue;
                };
                if let Some(place) = place_at(body, field) {
                    out.entry(place).or_default().insert(who);
                }
            }
        }
        out
    }

    /// **The same, by provider alone**: every zone of one ASN folded
    /// together, which is the question the provider chooser asks. A party
    /// seen in two zones of one provider counts once there, the set being
    /// of parties and not of sightings.
    pub fn asns_seen(&self) -> BTreeMap<u64, BTreeSet<Keyhash>> {
        let mut out: BTreeMap<u64, BTreeSet<Keyhash>> = BTreeMap::new();
        for ((asn, _), who) in self.places_seen() {
            out.entry(asn).or_default().extend(who);
        }
        out
    }

    /// **The parties peered with `me` by the peering records held here.**
    /// What the serving node replayed at attach, which is what a client
    /// that lost its archive has of its own peerings before anything of
    /// its own comes back from them (design §6.3, §10.2): it is how such
    /// a client knows whose greeting to take and whom to ask.
    pub fn peers_of(&self, me: &Keyhash) -> Vec<Keyhash> {
        let mut out = Vec::new();
        for bytes in self.records.values() {
            let Ok(rec) = Record::parse(bytes) else {
                continue;
            };
            if rec.tx_type != rhtn_archive::tx::TYPE_PEERING {
                continue;
            }
            let (Some(a), Some(b)) = (rec.field_hash(1), rec.field_hash(2)) else {
                continue;
            };
            let other = if a == *me {
                b
            } else if b == *me {
                a
            } else {
                continue;
            };
            if !out.contains(&other) {
                out.push(other);
            }
        }
        out
    }

    /// The peering record between `me` and `other` held here, as bytes.
    pub fn peering_record(&self, me: &Keyhash, other: &Keyhash) -> Option<Vec<u8>> {
        self.records
            .values()
            .find(|bytes| peering_names(bytes, me, other))
            .cloned()
    }

    /// How many adoption or sibling edges away `other` is; nothing beyond
    /// the horizon.
    pub fn distance(&self, other: &Keyhash) -> Option<usize> {
        self.table.distance(&self.me, other, 2)
    }

    /// Drop what has left the horizon (`light-client-requirements.md`
    /// §4.2), and say how many parties were forgotten.  A copy that only
    /// ever grew would become a record of people this client has no reason
    /// to know anything about.
    ///
    /// The records go with the locators: keeping the transactions of a
    /// party dropped from the table would put them back on the next
    /// rebuild.
    pub fn prune(&mut self) -> usize {
        let inside = self.table.horizon(&self.me, 2);
        let parties = |m: &BTreeMap<Placement, Place>| {
            m.keys()
                .map(|(n, _)| *n)
                .collect::<std::collections::BTreeSet<_>>()
                .len()
        };
        let before = parties(&self.places);
        self.places.retain(|(n, _), _| inside.contains(n));
        self.locators.retain(|(n, _), _| inside.contains(n));
        self.endpoints.retain(|(n, _), _| inside.contains(n));
        self.delegations
            .retain(|n, _| inside.contains(n) || *n == self.me);
        self.determinations
            .retain(|(p, n)| inside.contains(p) || inside.contains(n));
        self.records.retain(|_, b| {
            Record::parse(b).is_ok_and(|r| {
                r.participants().iter().any(|p| inside.contains(p))
                    || r.field_hash(1).is_some_and(|k| inside.contains(&k))
                    || r.field_hash(2).is_some_and(|k| inside.contains(&k))
            })
        });
        let forgotten = before - parties(&self.places);
        tracing::info!(target: "hz", forgotten, kept = parties(&self.places), "hz.pruned");
        forgotten
    }

    /// The derived shape as it goes to local storage, with the watermark
    /// that says which records produced it.
    pub fn materialise(&self) -> Snapshot {
        let mut at: Vec<(u64, Txid)> = self.seen.iter().map(|(t, e)| (*e, *t)).collect();
        at.sort();
        let folded = rhtn_archive::topology::fold_digest(at.iter().map(|(_, t)| t));
        let mut out = Vec::new();
        rhtn_codec::encode::emit_array_head(&mut out, 4);
        rhtn_codec::encode::emit_bstr(&mut out, &self.table.materialise());
        rhtn_codec::encode::emit_bstr(&mut out, &encode_places(&self.places, &self.locators));
        // **the addresses go with the shape** (`light-client-requirements.md`
        // §4.2): the copy exists to route around a patron that is not
        // answering, and a restored horizon holding positions and no
        // endpoints cannot.  Endpoint records are not transactions, so a
        // replay cannot rebuild them — if they are not written here they
        // are gone until the patron floods them again.
        rhtn_codec::encode::emit_bstr(&mut out, &encode_lines(&self.endpoints, &self.conflicts));
        // **what the disavowals came to**, kept where they are not: a
        // determination a patron made is this client's to hold, and the
        // record that carried it is the patron's and the subject's
        rhtn_codec::encode::emit_bstr(&mut out, &encode_determinations(&self.determinations));
        Snapshot {
            folded,
            high: at.last().copied(),
            table: out,
        }
    }

    /// Wake: take the snapshot where it can account for the records held,
    /// and fold in only what arrived since.  Anything else replays.
    ///
    /// **The failure is slow, never wrong.**  A snapshot from another
    /// client, one whose bytes are damaged, or one whose watermark cannot
    /// be squared with what is held, all land on the same answer a fold
    /// from nothing gives.
    pub fn wake<L: Lookup + ?Sized>(&mut self, snap: Option<&Snapshot>, ids: &L) -> Woke {
        let woke = self.wake_in(snap, ids);
        tracing::info!(target: "hz", snapshot = snap.is_some(), seen = self.seen.len(), woke = ?woke, "hz.woke");
        woke
    }

    fn wake_in<L: Lookup + ?Sized>(&mut self, snap: Option<&Snapshot>, ids: &L) -> Woke {
        // **the watermark is taken over the seen-set**, which survives a
        // wake where the acts do not; what it cannot account for it cannot
        // be caught up with either, and the copy is discarded whole
        let mut keys: Vec<(u64, Txid)> = self.seen.iter().map(|(t, e)| (*e, *t)).collect();
        keys.sort();
        let all: Vec<Vec<u8>> = keys
            .iter()
            .filter_map(|(_, t)| self.records.get(t).cloned())
            .collect();
        let taken = snap.and_then(|s| {
            let later = unfolded(s, &keys, |k| *k)?;
            // **every later fact must have its body in hand.**  One that
            // does not is one this copy cannot be caught up with, and a
            // copy that cannot account for the facts is discarded whole
            // (TOP-036) — never certified current with the gap folded
            // silently away.  The bodies come from the txid index, not a
            // scan.
            let mut later_bodies = Vec::with_capacity(later.len());
            for i in later {
                later_bodies.push(self.records.get(&keys[i].1)?.clone());
            }
            self.take(s)?;
            Some(later_bodies)
        });
        match taken {
            Some(later) => {
                // the snapshot accounts for everything at its watermark;
                // what lies past it is applied only as it actually folds
                let past: std::collections::BTreeSet<Txid> = later
                    .iter()
                    .filter_map(|b| Record::parse(b).ok().map(|r| r.txid))
                    .collect();
                self.applied = self
                    .seen
                    .keys()
                    .filter(|t| !past.contains(*t))
                    .copied()
                    .collect();
                for bytes in &later {
                    if let Ok(rec) = Record::parse(bytes)
                        && self
                            .table
                            .apply_with(&rec, ids, &self.records, None, Evaluation::Deferred)
                            .is_ok()
                    {
                        self.note_locator(&rec);
                        self.note_end(&rec);
                        self.applied.insert(rec.txid);
                    }
                }
                if later.is_empty() {
                    Woke::Current
                } else {
                    Woke::Extended {
                        folded: later.len(),
                    }
                }
            }
            None => {
                self.table = Table::with_me(self.me);
                self.places.clear();
                self.locators.clear();
                // the copy is gone: nothing is applied until a body is,
                // and the seen-set stays, which is what makes the repair
                // a re-take rather than a re-count
                self.applied.clear();
                for bytes in &all {
                    if let Ok(rec) = Record::parse(bytes)
                        && self
                            .table
                            .apply_with(&rec, ids, &self.records, None, Evaluation::Deferred)
                            .is_ok()
                    {
                        self.note_locator(&rec);
                        self.note_end(&rec);
                        self.applied.insert(rec.txid);
                    }
                }
                Woke::Replayed {
                    replayed: all.len(),
                }
            }
        }
    }

    /// Install a snapshot's table and locators.
    fn take(&mut self, snap: &Snapshot) -> Option<()> {
        let item = rhtn_codec::cbor::parse_all(&snap.table).ok()?;
        let rhtn_codec::cbor::Item::Array(parts) = &item else {
            return None;
        };
        // three elements is the shape written before the determinations
        // rode with the copy; it is read rather than refused
        let (t, l, e, d) = match parts.as_slice() {
            [
                rhtn_codec::cbor::Item::Bytes(t),
                rhtn_codec::cbor::Item::Bytes(l),
                rhtn_codec::cbor::Item::Bytes(e),
            ] => (t, l, e, None),
            [
                rhtn_codec::cbor::Item::Bytes(t),
                rhtn_codec::cbor::Item::Bytes(l),
                rhtn_codec::cbor::Item::Bytes(e),
                rhtn_codec::cbor::Item::Bytes(d),
            ] => (t, l, e, Some(d)),
            _ => return None,
        };
        let mut table = Table::from_materialised(&snap.table[t.clone()])?;
        let (places, locators) = decode_places(&snap.table[l.clone()])?;
        let (endpoints, conflicts) = decode_lines(&snap.table[e.clone()])?;
        let determinations = match d {
            Some(d) => decode_determinations(&snap.table[d.clone()])?,
            None => BTreeSet::new(),
        };
        // whose horizon this is, is this client's own answer and never a
        // snapshot's: a copy naming somebody else is one to discard
        if table.me != Some(self.me) {
            return None;
        }
        table.prefer = self.table.prefer.take();
        self.table = table;
        self.places = places;
        self.locators = locators;
        self.endpoints = endpoints;
        self.conflicts = conflicts;
        self.determinations.extend(determinations);
        Some(())
    }

    /// The records held, for a caller that persists them beside the
    /// snapshot.
    pub fn stored(&self) -> impl Iterator<Item = (&Txid, &Vec<u8>)> {
        self.records.iter()
    }

    /// Put a record back without folding it: what a load does before it
    /// wakes.
    pub fn restore_record(&mut self, bytes: Vec<u8>) -> bool {
        match Record::parse(&bytes) {
            Ok(r) => {
                self.note_determination(&r);
                self.seen.insert(r.txid, r.effective);
                self.records.insert(r.txid, bytes).is_none()
            }
            Err(_) => false,
        }
    }

    /// Put a seen fact back without its act: what a load does where the
    /// body is gone, which after a restart is every one of them.
    pub fn restore_seen(&mut self, txid: Txid, effective: u64) {
        self.seen.insert(txid, effective);
    }

    /// Put back what a disavowal determined.
    pub fn restore_determination(&mut self, patron: Keyhash, node: Keyhash) {
        self.determinations.insert((patron, node));
    }

    /// The seen-set, for a caller that persists it beside the snapshot.
    pub fn seen(&self) -> Vec<(Txid, u64)> {
        self.seen.iter().map(|(t, e)| (*t, *e)).collect()
    }
}

/// One row per node placed: the place, and the locator where a record
/// carried one.  An empty locator field is a node placed as an anchor and
/// nothing more.
/// **The row shape is unchanged by the key.**  It already carried the
/// party and the anchor as separate fields, because a place is a path
/// relative to one; keying by both puts two rows where there was one and
/// leaves what a row says alone.
/// The endpoint lines and the pairs an equivocation retired, as they go to
/// local storage (`wire-format.md` §10.1.2).
///
/// **The retirements travel with the lines.** A restored client that took
/// the addresses and forgot which pairs were retired would accept a
/// conflicting record it had already ruled out.
fn encode_determinations(d: &BTreeSet<(Keyhash, Keyhash)>) -> Vec<u8> {
    use rhtn_codec::encode::*;
    let mut out = Vec::new();
    emit_array_head(&mut out, d.len());
    for (patron, node) in d {
        emit_array_head(&mut out, 2);
        emit_bstr(&mut out, patron);
        emit_bstr(&mut out, node);
    }
    out
}

fn decode_determinations(b: &[u8]) -> Option<BTreeSet<(Keyhash, Keyhash)>> {
    let item = rhtn_codec::cbor::parse_all(b).ok()?;
    let rhtn_codec::cbor::Item::Array(a) = &item else {
        return None;
    };
    let mut out = BTreeSet::new();
    for one in a {
        let rhtn_codec::cbor::Item::Array(pair) = one else {
            return None;
        };
        let [
            rhtn_codec::cbor::Item::Bytes(p),
            rhtn_codec::cbor::Item::Bytes(n),
        ] = pair.as_slice()
        else {
            return None;
        };
        out.insert((
            <[u8; 32]>::try_from(&b[p.clone()]).ok()?,
            <[u8; 32]>::try_from(&b[n.clone()]).ok()?,
        ));
    }
    Some(out)
}

fn encode_lines(
    endpoints: &BTreeMap<(Keyhash, u32), EndpointRecord>,
    conflicts: &BTreeSet<(Keyhash, u32, u32)>,
) -> Vec<u8> {
    use rhtn_codec::encode::*;
    let mut out = Vec::new();
    emit_array_head(&mut out, 2);
    emit_array_head(&mut out, endpoints.len());
    for e in endpoints.values() {
        emit_bstr(&mut out, &e.bytes);
    }
    emit_array_head(&mut out, conflicts.len());
    for (n, series, counter) in conflicts {
        emit_array_head(&mut out, 3);
        emit_bstr(&mut out, n);
        emit_uint(&mut out, *series as u64);
        emit_uint(&mut out, *counter as u64);
    }
    out
}

type Lines = (
    BTreeMap<(Keyhash, u32), EndpointRecord>,
    BTreeSet<(Keyhash, u32, u32)>,
);

fn decode_lines(b: &[u8]) -> Option<Lines> {
    use rhtn_codec::cbor::{Item, parse_all};
    let item = parse_all(b).ok()?;
    let Item::Array(parts) = &item else {
        return None;
    };
    let [Item::Array(recs), Item::Array(cs)] = parts.as_slice() else {
        return None;
    };
    let mut endpoints = BTreeMap::new();
    for r in recs {
        let Item::Bytes(range) = r else { return None };
        let er = EndpointRecord::parse(&b[range.clone()]).ok()?;
        endpoints.insert((er.node, er.seqno.series), er);
    }
    let mut conflicts = BTreeSet::new();
    for c in cs {
        let Item::Array(f) = c else { return None };
        let [Item::Bytes(n), Item::Uint(series), Item::Uint(counter)] = f.as_slice() else {
            return None;
        };
        let node: Keyhash = b[n.clone()].try_into().ok()?;
        conflicts.insert((
            node,
            u32::try_from(*series).ok()?,
            u32::try_from(*counter).ok()?,
        ));
    }
    Some((endpoints, conflicts))
}

fn encode_places(
    places: &BTreeMap<Placement, Place>,
    locators: &BTreeMap<Placement, Locator>,
) -> Vec<u8> {
    use rhtn_codec::encode::*;
    let mut out = Vec::new();
    emit_array_head(&mut out, places.len());
    for (k, p) in places {
        let (node, _) = k;
        emit_array_head(&mut out, 5);
        emit_bstr(&mut out, node);
        emit_bstr(&mut out, &p.anchor);
        emit_bstr(&mut out, &p.path);
        emit_uint(&mut out, p.nibbles);
        match locators.get(k) {
            Some(loc) => {
                let mut one = Vec::new();
                loc.emit(&mut one);
                emit_bstr(&mut out, &one);
            }
            None => emit_bstr(&mut out, &[]),
        }
    }
    out
}

type Placed = (BTreeMap<Placement, Place>, BTreeMap<Placement, Locator>);

fn decode_places(b: &[u8]) -> Option<Placed> {
    use rhtn_codec::cbor::{Item, parse_all};
    let item = parse_all(b).ok()?;
    let Item::Array(rows) = &item else {
        return None;
    };
    let (mut places, mut locators) = (BTreeMap::new(), BTreeMap::new());
    for row in rows {
        let Item::Array(f) = row else { return None };
        let [
            Item::Bytes(k),
            Item::Bytes(a),
            Item::Bytes(p),
            Item::Uint(n),
            Item::Bytes(l),
        ] = f.as_slice()
        else {
            return None;
        };
        let node: Keyhash = b[k.clone()].try_into().ok()?;
        let anchor: Keyhash = b[a.clone()].try_into().ok()?;
        places.insert(
            (node, anchor),
            Place {
                anchor,
                path: b[p.clone()].to_vec(),
                nibbles: *n,
            },
        );
        if !l.is_empty() {
            locators.insert((node, anchor), Locator::decode(&b[l.clone()]).ok()?);
        }
    }
    Some((places, locators))
}
