use super::*;

impl Client {
    /// As the recovering subject: the prior key this rotation claims.
    pub fn prior_key(&self) -> Option<Keyhash> {
        self.rotation
            .as_ref()
            .and_then(|r| r.old_key())
            .map(|k| k.public.keyhash)
    }

    /// As a recovery verifier, its own querier (design §9.1): the query
    /// about the person in front of me, under this meeting's
    /// pre-commitment, addressed to myself — only where my own records show
    /// I met the prior key claimed.
    pub fn recovery_query(&mut self, prior: Keyhash) -> Result<VerificationQuery, Abort> {
        if !self.store.has_met(&prior) {
            return Err(Abort::NotRecognised);
        }
        let me = self.keyhash();
        self.query_for(me)
    }

    /// As a recovery verifier: the recognition is the person's (design
    /// §9.1), so the one question of the meeting is asked; on yes, the
    /// hybrid response naming the prior key, `personal_knowledge`, `met`.
    pub fn recognise(
        &mut self,
        q: &VerificationQuery,
        consent: &[u8],
        prior: Keyhash,
    ) -> Result<Vec<u8>, Abort> {
        let subject = q.subject;
        if !self.device.operator.ask(&format!(
            "Do you recognise the person in front of you as the holder of {}?",
            hex8(&prior)
        )) {
            return Err(Abort::NotRecognised);
        }
        Ok(recovery_response_with_consent(
            self.signer()?,
            &subject,
            &q.query_id(),
            consent,
            &prior,
        ))
    }

    /// As the recovering subject: a response to the query I consented to,
    /// verified hybrid under its verifier, naming my prior key.
    pub fn take_recovery_response(&mut self, bytes: &[u8]) -> Result<(), String> {
        let r = Response::read(bytes)?;
        let prior = self.prior_key().ok_or("no prior key")?;
        if r.subject != self.keyhash() || r.selection_basis != 0 {
            return Err("not about me as a recovery".into());
        }
        if !self
            .subject
            .consented(&self.ceremony_id().ok_or("no ceremony")?)
            .contains(&r.query_id)
        {
            return Err("a query I did not consent to".into());
        }
        verify::response(&self.known, bytes, true).map_err(|e| e.to_string())?;
        if crate::query::prior_key_of(bytes) != Some(prior) {
            return Err("names another prior key".into());
        }
        self.recovery_responses.push(bytes.to_vec());
        Ok(())
    }

    /// As the recovering subject: the `Recovery` block for adoption under
    /// `patron` — the old key's successor statement over prior, new and
    /// patron, and the responses gathered — and the old archive's head.
    pub fn recovery_block(&self, patron: &Keyhash) -> Result<(Vec<u8>, Option<Txid>), Abort> {
        let rot = self.rotation.as_ref().ok_or(Abort::NoPriorKey)?;
        let old = rot.old_key().ok_or(Abort::NoPriorKey)?;
        if !self
            .recovery_responses
            .iter()
            .any(|r| Response::read(r).is_ok_and(|x| x.verdict == crate::query::Verdict::Match))
        {
            return Err(Abort::NotRecognised);
        }
        Ok((
            recovery_block(
                old,
                &self.keyhash(),
                patron,
                self.recovery_responses.clone(),
            ),
            rot.old_head(),
        ))
    }

    /// As a patron: the adoption body for `node` under my position, the
    /// evidence checked against the body's own fields before anything is
    /// signed (`wire-format.md` §4.1).
    pub fn propose_adoption(
        &self,
        node: Keyhash,
        node_back: &[Txid],
        what: Adopting,
    ) -> Result<Vec<u8>, Abort> {
        self.propose_adoption_in(self.subnet(), node, node_back, what)
    }

    /// The same, naming the subnet to adopt into: one this client holds a
    /// position in, or none for the one under its own key.
    ///
    /// **Which tree matters and is the patron's to say.** A patron in two
    /// subnets sits at a different path in each, and the locator it issues
    /// is its path in the one it is adopting into; adopting "somewhere"
    /// would put the subordinate at an address the other subnet cannot
    /// read.  The locator names the subnet (`wire-format.md` §2.3): the
    /// patron's own; a lone root's first adoption names none, its own
    /// txid being the id from then on (design §13.8).
    pub fn propose_adoption_in(
        &self,
        subnet: Option<Txid>,
        node: Keyhash,
        node_back: &[Txid],
        what: Adopting,
    ) -> Result<Vec<u8>, Abort> {
        let Adopting {
            evidence,
            series,
            presented_head,
            key_material,
            carrying,
        } = what;
        // **carry the adopted node's key material** [author, 2026-11-03]:
        // `wire-format.md` §4.1 is what the field is for, and a patron
        // composing this has just met that node in person, so it holds
        // their material already (`Ceremony::known`).
        //
        // **Why it matters later, far from here.** A record is
        // unverifiable until every signer's identity is known, and this
        // one is signed by the node it introduces. A party given this
        // record afterwards — a node being taught the subnet it was
        // launched into (`infra-client-requirements.md` §4.4) — has no
        // other way to obtain that identity: the material does not travel
        // in the topology class, and the one who could serve it is reached
        // through the node that does not yet work. Carried here, the
        // record introduces its own subject and verifies anywhere.
        //
        // The caller's value wins where it gave one, which is the recovery
        // path naming a party it is introducing deliberately.
        let key_material = key_material.or_else(|| {
            self.known
                .iter()
                .find(|i| i.keyhash == node)
                .map(|i| i.key_material())
        });
        let pos = match subnet {
            Some(s) => self
                .position_in(&s)
                .ok_or_else(|| Abort::PatronRefused(format!("no position in {}", hex8(&s))))?,
            None => self.own_position(),
        };
        // **a rotation reuses the address the succeeded key holds, and
        // takes no second slot** [author, 2026-11-07]: *"An in-flight
        // rotation should not impact the patron's 10 sub limit, so the
        // same address can be assigned to the new ID as was held by the
        // old"* (design §9.1). A patron at all ten would otherwise refuse
        // every rotation inside a full subnet, since the adoption would
        // be an eleventh subordinate — and a rotation adds no member.
        //
        // **Which key is being succeeded is the `Recovery` block's own
        // statement** (`wire-format.md` §4.1 field 1), not a caller's
        // claim: a composer that could name the party whose address it
        // takes could take somebody else's.
        let index = match &evidence {
            Evidence::Recovery(block) => {
                let prior = succeeded_key(block).ok_or_else(|| {
                    Abort::PatronRefused("that recovery block names no prior key".into())
                })?;
                self.index_held_by(&pos, &prior)?
            }
            _ => self.free_index(&pos)?,
        };
        let mut path = pos.path.clone();
        let nibbles = pos.nibbles + 1;
        if pos.nibbles.is_multiple_of(2) {
            path.push(index << 4);
        } else {
            let last = path.len() - 1;
            path[last] |= index;
        }
        let locator = Locator {
            anchor: pos.anchor,
            path,
            nibbles,
            seqno: Seqno { series, counter: 0 },
            subnet: pos.subnet,
        };
        let back = self.archive.next_back_pointers();
        let a = Adoption {
            node,
            patron: self.keyhash(),
            locator,
            timestamp: self.now_s(),
            key_material,
            evidence,
            presented_head,
            back: [node_back, &back],
            carrying,
        };
        let body = adoption_body(&a);
        verify::adoption_evidence(&self.known, &body)
            .map_err(|e| Abort::PatronRefused(e.to_string()))?;
        Ok(body)
    }

    /// **The index a party already occupies beneath `pos`**, which is what
    /// a rotation takes rather than a free one (design §9.1).
    ///
    /// **Refused where that party holds none here.** A rotation is of a
    /// member of this subnet; a key that is not one has no address to
    /// reuse, and taking a free index for it would make the rotation an
    /// ordinary adoption wearing a `Recovery`. **A relationship this
    /// client can see has ended is not an address held**, which is the
    /// same test [`Client::free_index`] applies in the other direction —
    /// a key that departed and then presented a recovery is rotating
    /// nothing.
    pub(super) fn index_held_by(&self, pos: &Locator, who: &Keyhash) -> Result<u8, Abort> {
        let me = self.keyhash();
        let ended: BTreeSet<Keyhash> = self
            .horizon
            .table
            .bindings()
            .iter()
            .filter(|b| b.patron == me && b.end.is_some())
            .map(|b| b.node)
            .collect();
        if ended.contains(who) {
            return Err(Abort::PatronRefused(format!(
                "{} has left this subnet, so it holds no address to rotate into",
                hex8(who)
            )));
        }
        for rec in self
            .archive
            .records()
            .filter(|r| r.tx_type == TYPE_ADOPTION)
        {
            let (Some(patron), Some(node), Some(loc)) =
                (rec.field_hash(2), rec.field_hash(1), rec.locator())
            else {
                continue;
            };
            let below = loc.anchor == pos.anchor
                && loc.nibbles == pos.nibbles + 1
                && (loc.subnet == pos.subnet || Some(rec.txid) == pos.subnet);
            if patron != me || !below || node != *who {
                continue;
            }
            if let Some(i) = loc.slot() {
                return Ok(i);
            }
        }
        Err(Abort::PatronRefused(format!(
            "{} is not a subordinate of this position, so there is no address to rotate into",
            hex8(who)
        )))
    }

    /// The lowest subordinate index this client has not already issued in
    /// the subnet `anchor` names.
    ///
    /// **Ten slots and no eleventh.** design §3.1 gives every node at most
    /// `f = 10` subordinates and `wire-format.md` §2.1 gives a path nibble
    /// the values 0 to 9, which is the same ten counted twice: the index
    /// *is* the slot. Two subordinates at one index would be two parties at
    /// one address, and the routing slot beneath it holds one occupant.
    ///
    /// **Read from this client's own archive**, which is the only complete
    /// record of what it has issued. A holder elsewhere may not have the
    /// other adoptions and so cannot check this; the patron always can,
    /// which is design §1.1's test answered in the patron's favour.
    pub(super) fn free_index(&self, pos: &Locator) -> Result<u8, Abort> {
        let me = self.keyhash();
        // a relationship this client can see has ended frees the index it
        // held.  **Where it can see none, every index it issued stays
        // taken**: a patron that cannot observe a departure has no grounds
        // to reissue the slot, and reissuing one it was wrong about would
        // put two parties at one address.
        let ended: BTreeSet<Keyhash> = self
            .horizon
            .table
            .bindings()
            .iter()
            .filter(|b| b.patron == me && b.end.is_some())
            .map(|b| b.node)
            .collect();
        let mut taken: BTreeSet<u8> = BTreeSet::new();
        for rec in self
            .archive
            .records()
            .filter(|r| r.tx_type == TYPE_ADOPTION)
        {
            let (Some(patron), Some(node), Some(loc)) =
                (rec.field_hash(2), rec.field_hash(1), rec.locator())
            else {
                continue;
            };
            // a subordinate of this position: one hop below it, in its
            // subnet — or the first adoption under a lone root, which
            // names the subnet by its own txid (design §13.8)
            let below = loc.anchor == pos.anchor
                && loc.nibbles == pos.nibbles + 1
                && (loc.subnet == pos.subnet || Some(rec.txid) == pos.subnet);
            if patron != me || !below || ended.contains(&node) {
                continue;
            }
            if let Some(i) = loc.slot() {
                taken.insert(i);
            }
        }
        (0..10).find(|i| !taken.contains(i)).ok_or_else(|| {
            Abort::PatronRefused(
                "all ten subordinate slots are taken (design §3.1: at most f = 10 subordinates)"
                    .into(),
            )
        })
    }

    /// **As the party being adopted: check the body before signing it**
    /// (`light-client-requirements.md` §7; design §6.1.1, where every
    /// adoption carries both signatures).
    ///
    /// [`Client::sign_body`] signs what it is handed, which is right for
    /// a caller that built the body itself. **A body that arrived is a
    /// different object**: a signature on it puts this key under a
    /// patron, in a series, at an address this device did not choose, so
    /// a device that signed whatever reached it would be adopted by
    /// anybody able to reach it. Every field is checked against what this
    /// client holds, and a body that fails is refused with its reason —
    /// which the person is shown and the proposer is told, since a
    /// refusal here is an ordinary answer and not a fault.
    ///
    /// **What is checked, and why each is checkable here.** The node is
    /// me, the patron is somebody I have met, and the evidence is the
    /// presence record of *that* meeting, which my own archive holds. The
    /// position extends the patron's own by one nibble in the patron's
    /// anchor — their locator came with their intent (§14.3.2) and is
    /// signed, so the claim is theirs and not the body's. The series is
    /// one this key has never occupied (`light-client-requirements.md`
    /// §2), the counter opens at zero (`wire-format.md` §2.3), and the
    /// back-pointers the body carries for me are my archive's own, since
    /// a signature over somebody else's is a commitment to a position in
    /// the DAG I am not at.
    pub fn review_and_sign_adoption(&mut self, body: &[u8]) -> Result<Vec<u8>, Abort> {
        use rhtn_codec::cbor::{Item, map_get, parse_all};
        let me = self.keyhash();
        let item = parse_all(body).map_err(|e| Abort::Malformed(format!("adoption body: {e}")))?;
        rhtn_codec::schema::check_body_of_type(body, &item, TYPE_ADOPTION)
            .map_err(|e| Abort::Malformed(format!("adoption body: {}", e.0)))?;
        let Item::Map(m) = &item else {
            return Err(Abort::Malformed("adoption body is not a map".into()));
        };
        let bytes_at = |k: u64| match map_get(m, k) {
            Some(Item::Bytes(r)) => Some(body[r.clone()].to_vec()),
            _ => None,
        };
        let key_at = |k: u64| -> Option<Keyhash> { bytes_at(k)?.try_into().ok() };
        let refused = |why: String| Abort::NodeRefused(why);

        // 1. an adoption of me, by somebody else
        let node = key_at(1).ok_or_else(|| Abort::Malformed("field 1".into()))?;
        if node != me {
            return Err(refused("an adoption of another party".into()));
        }
        let patron = key_at(2).ok_or_else(|| Abort::Malformed("field 2".into()))?;
        if patron == me {
            return Err(refused("a patron is somebody else".into()));
        }

        // 2. **the evidence is a meeting of these two that I hold, or a
        // move this person accepted.** A recovery is the subject's own to
        // assemble (design §9.0), so a body carrying one did not come from
        // this path and is not signed on it
        if rhtn_codec::cbor::value_slice(body, 6).is_some() {
            return Err(refused(
                "a recovery adoption is assembled by its subject, not proposed to it".into(),
            ));
        }
        let transfer = rhtn_codec::cbor::value_slice(body, 9);
        let not_before = match transfer.clone() {
            // a transfer (design §6.2.3, `wire-format.md` §7.10.4): field
            // 9 is the statement this person accepted for a move under
            // this patron, byte for byte, and the move is inside the horizon
            Some(r9) => {
                let (former, block) = self.accepted_move(&patron).ok_or_else(|| {
                    refused(format!(
                        "no move under {} was accepted, so a transfer to it is not this key's",
                        hex8(&patron)
                    ))
                })?;
                if body[r9] != transfer_map(&former, &block)[..] {
                    return Err(refused(
                        "the statement the body carries is not the one held".into(),
                    ));
                }
                if !self.within_horizon(&me, &patron) || !self.within_horizon(&former, &patron) {
                    return Err(refused(format!(
                        "{} is outside the horizon, and a transfer moves only inside it",
                        hex8(&patron)
                    )));
                }
                0
            }
            None => {
                let pop: Txid = bytes_at(8)
                    .ok_or_else(|| refused("no presence evidence (field 8)".into()))?
                    .try_into()
                    .map_err(|_| Abort::Malformed("field 8 is not a txid".into()))?;
                let held = self
                    .store
                    .records
                    .get(&pop)
                    .ok_or_else(|| refused(format!("no record {} is held here", hex8(&pop))))?;
                let meeting = Record::parse(held).map_err(Abort::Record)?;
                if meeting.tx_type != TYPE_PRESENCE {
                    return Err(refused("the evidence is not a presence record".into()));
                }
                // **as a set, not a sequence**: field 3 has no canonical
                // order and carries the proposer's (`wire-format.md`
                // §4.5), so which of the two is first says nothing about
                // who they are
                let mut met = meeting.participants();
                met.sort();
                if met != participants(me, patron).to_vec() {
                    return Err(refused("the evidence is a meeting of other parties".into()));
                }
                meeting.effective
            }
        };

        // 3. the position is the patron's to issue: one nibble below
        // their own, in their own anchor
        let r3 = rhtn_codec::cbor::value_slice(body, 3)
            .ok_or_else(|| Abort::Malformed("field 3".into()))?;
        let loc = Locator::decode(&body[r3]).map_err(Abort::Malformed)?;
        let theirs = if transfer.is_some() {
            // **the patron's place as this key's horizon holds it**: no
            // meeting handed its locator, and a transfer's new patron is
            // inside the horizon, whose records carry it
            let mut l = match self.horizon.locator_in(&patron, &loc.anchor) {
                Some(l) => l.clone(),
                // the subnet's root, which no record places: its position
                // is the anchor itself (`wire-format.md` §2.1)
                None if patron == loc.anchor => Locator::root_in(
                    patron,
                    Seqno {
                        series: 1,
                        counter: 0,
                    },
                    loc.subnet,
                ),
                None => {
                    return Err(refused(format!(
                        "no place of {} in this address's subnet is in this key's horizon",
                        hex8(&patron)
                    )));
                }
            };
            // a record of a lone root's first adoption names no subnet,
            // its own txid being the id (design §13.8), and a held
            // position says which: the body's
            if l.subnet.is_none() {
                l.subnet = loc.subnet;
            }
            l
        } else {
            let theirs = self
                .store
                .contacts
                .get(&patron)
                .and_then(|c| c.locator.as_deref())
                .ok_or_else(|| {
                    refused("no position of the patron's own is held, so nothing says this address is theirs to issue".into())
                })?;
            rhtn_archive::locator::SignedLocator::parse(theirs)
                .map_err(Abort::Malformed)?
                .locator
        };
        // **or one hop below the patron's own key** (`wire-format.md` §2.1,
        // design §13.8): a patron that holds a position in somebody else's
        // subnet may still root one under its own key — "which tree is the
        // patron's to say" — and the locator this side holds for it is its
        // position elsewhere, which says nothing against that. The subnet
        // such an address names is the patron's own, which nobody but the
        // patron can vouch for (design §1.1). On the bench the patron MRK,
        // adopted under GXV an hour before, chose a new subnet under its own
        // key and GXV refused the body against the position it held for MRK
        // in GXV's own subnet (run 9613069-a2-nodeless-reverse-1,
        // 2026-10-24).
        let under_own_key =
            transfer.is_none() && loc.anchor == patron && loc.nibbles == 1 && loc.path.len() == 1;
        if !under_own_key && (loc.anchor != theirs.anchor || loc.nibbles != theirs.nibbles + 1) {
            return Err(refused(format!(
                "the address is not one hop below the patron's own position in {}",
                hex8(&theirs.anchor)
            )));
        }
        // and in the patron's subnet: the one its own position names, or
        // none where the patron is a lone root adopting for the first
        // time, this record's own txid being the id (`wire-format.md`
        // §2.3, §4.1; design §13.8)
        if !under_own_key && loc.subnet != theirs.subnet {
            return Err(refused(match theirs.subnet {
                Some(s) => format!(
                    "the address is in a subnet other than the patron's, {}",
                    hex8(&s)
                ),
                None => "the patron is a lone root, whose first adoption names no subnet".into(),
            }));
        }
        // and the hops above the last are the patron's own, nibble by
        // nibble (`wire-format.md` §2.1: packed four bits, high first)
        let nibble = |path: &[u8], i: u64| -> Option<u8> {
            let byte = *path.get(usize::try_from(i / 2).ok()?)?;
            Some(if i.is_multiple_of(2) {
                byte >> 4
            } else {
                byte & 0x0f
            })
        };
        for i in 0..(if under_own_key { 0 } else { theirs.nibbles }) {
            if nibble(&loc.path, i) != nibble(&theirs.path, i) {
                return Err(refused(
                    "the address does not extend the patron's own path".into(),
                ));
            }
        }

        // 3b. the scope the body says I bring is one I root
        // (`wire-format.md` §4.1 field 10): my own claim, copied by the
        // patron, and not a scope of anybody else's
        if let Some(carried) = key_at(10)
            && !self.scopes_rooted().contains(&carried)
        {
            return Err(refused(format!(
                "the body says this key brings scope {}, which it does not root",
                hex8(&carried)
            )));
        }

        // 4. a series this key has never occupied, opening at zero
        if loc.seqno.counter != 0 {
            return Err(refused("an adoption opens a series at counter zero".into()));
        }
        if self.archive.series_occupied().contains(&loc.seqno.series) {
            return Err(refused(format!(
                "series {} is one this key has occupied",
                loc.seqno.series
            )));
        }

        // 5. my own back-pointers, and a timestamp my clock can hold
        let mine = self.archive.next_back_pointers();
        // **the first list is the node's** (`wire-format.md` §3.1: an
        // adoption's signer order is node, then patron), and this body
        // adopts me
        let Some(Item::Array(lists)) = map_get(m, 0) else {
            return Err(Abort::Malformed("key 0".into()));
        };
        let Some(Item::Array(ours)) = lists.first() else {
            return Err(Abort::Malformed(
                "key 0 carries no list for the node".into(),
            ));
        };
        let carried: Vec<Txid> = ours
            .iter()
            .filter_map(|it| match it {
                Item::Bytes(r) => <Txid>::try_from(&body[r.clone()]).ok(),
                _ => None,
            })
            .collect();
        if carried != mine {
            return Err(refused(
                "the body carries back-pointers that are not this archive's".into(),
            ));
        }
        let when = match map_get(m, 4) {
            Some(it) => {
                rhtn_codec::cbor::as_uint(it).ok_or_else(|| Abort::Malformed("field 4".into()))?
            }
            None => return Err(Abort::Malformed("field 4".into())),
        };
        if when < not_before {
            return Err(refused(
                "the adoption is timestamped before the meeting it rests on".into(),
            ));
        }
        let now = self.now_s();
        if when > now.saturating_add(self.cfg.clock_tolerance_s) {
            return Err(refused(format!(
                "the adoption is timestamped {} s ahead of this clock",
                when - now
            )));
        }
        verify::adoption_evidence(&self.known, body)
            .map_err(|e| refused(format!("the evidence does not verify: {e}")))?;

        let entries = self.signer()?.sign_entries(aad::ENVELOPE, body);
        tracing::info!(
            target: "cer",
            role = "node",
            patron = %id8(&patron),
            series = loc.seqno.series,
            "cer.adoption.signed"
        );
        Ok(entries)
    }

    /// Sign a body I proposed or was shown, as its subject or its patron.
    pub fn sign_body(&self, body: &[u8]) -> Result<Vec<u8>, Abort> {
        Ok(self.signer()?.sign_entries(aad::ENVELOPE, body))
    }

    /// Take a finalized adoption I signed: appended, kept, and — where it
    /// is an adoption *of me* — folded into where I sit.
    pub fn take_adoption(&mut self, envelope: &[u8]) -> Result<Txid, Abort> {
        self.changed.insert(rhtn_model::Noun::Meetings);
        let rec = Record::parse(envelope).map_err(Abort::Record)?;
        verify::envelope(&self.known, envelope).map_err(|e| Abort::Record(e.to_string()))?;
        let t = rec.txid;
        // an adoption **of me**: under whom, and into which subnet — the
        // root's first adoption naming its subnet by its own txid
        let under = (rec.tx_type == TYPE_ADOPTION && rec.field_hash(1) == Some(self.keyhash()))
            .then(|| Some((rec.field_hash(2)?, rec.locator()?.subnet.unwrap_or(t))))
            .flatten();
        self.archive.append(rec).map_err(Abort::Record)?;
        self.store.records.insert(t, envelope.to_vec());
        self.adopt_own_positions();
        self.invite_from_meeting(under);
        if let Some((patron, subnet)) = under {
            self.notify_subordinates_of_grandpatron(patron, subnet, envelope);
        }
        self.outbox.push(Msg::Record(envelope.to_vec()));
        // **a position just gained is a subnet the default name goes to
        // now**, not at the next attach: the counterparty of this very
        // adoption is the first to ask what this key is called there
        match self.default_profile_if_absent() {
            Ok(msgs) => self.outbox.extend(msgs),
            Err(e) => tracing::warn!(target: "cer", ?e, "the default alias could not be published"),
        }
        Ok(t)
    }

    /// **The node the meeting's patron carried, as an invitation**
    /// [author, 2026-11-21]: *"auto-invite via the bluetooth channel during
    /// an adoption into a subnet where a node already exists"*.
    ///
    /// Held as a link's invitation is, on the subnet the adoption placed me
    /// in, so **what lands is what a link lands**: proved, and agreed to
    /// with the member's one tap. Nothing attaches here. A point from
    /// anybody but the party this adoption placed me under is dropped with
    /// nothing kept: a peer met at a regular meeting, or a patron's own
    /// side of the same adoption, holds no invitation of mine.
    ///
    /// **The node may be the patron's own or its patron's** [author,
    /// 2026-11-22]: a member is served from the nearest infrastructure
    /// node on its patron chain (`light-client-requirements.md` §4), and
    /// that is never further up than the grandpatron. A patron's node
    /// comes with the patron's adoption of the sender and the patron's
    /// material, and is held only once that adoption verifies — the
    /// sender's signature under the key pinned at this meeting, the
    /// patron's under the material carried — and places the sender in the
    /// subnet this adoption placed me in
    /// ([`Client::patrons_adoption_carried`]). **The material is then
    /// pinned**, so the invitation can be proved, and kept with it
    /// ([`PayloadState::carried`]) so a restart before the person answers
    /// does not leave it unprovable [author, 2026-11-22]; nothing else of
    /// the record is kept: it is not filed in this archive. Not placed by
    /// [`Client::place_invitation`], which refuses a node that is not a
    /// patron's or already agreed to: **a link cannot introduce a node and
    /// the in-person adoption does**. Proving binds the key that answers
    /// to the keyhash, as it does a link's.
    pub(super) fn invite_from_meeting(&mut self, under: Option<(Keyhash, Txid)>) {
        use crate::local::CarriedNode;
        let Some((sender, carried)) = self.met_node.take() else {
            return;
        };
        let dropped = |why: &str| {
            tracing::info!(target: "cer", from = %id8(&sender), why, "cer.node.dropped");
        };
        let Some((_, subnet)) = under.filter(|(p, _)| *p == sender) else {
            dropped("not this identity's patron");
            return;
        };
        let (point, above) = match carried {
            CarriedNode::Own(point) => (Some(point), None),
            CarriedNode::Grandpatron { adoption, material } => {
                match self.patrons_adoption_carried(&sender, &subnet, &adoption, &material) {
                    Ok(id) => (None, Some(id)),
                    Err(why) => {
                        dropped(&why);
                        return;
                    }
                }
            }
            CarriedNode::Patrons {
                point,
                adoption,
                material,
            } => match self.patrons_adoption_carried(&sender, &subnet, &adoption, &material) {
                Ok(id) => (Some(point), Some(id)),
                Err(why) => {
                    dropped(&why);
                    return;
                }
            },
        };
        let node = above.as_ref().map_or(sender, |id| id.keyhash);
        // an identity is not invited to serve from itself
        if node == self.keyhash() {
            dropped("this identity's own");
            return;
        }
        if let Some(id) = above {
            // **pin the verified grandpatron's KeyMaterial unconditionally**
            // [bench, 2026-11-30]: even when no NetworkPoint was carried yet
            // (nodeless adoption), the adoptee now holds its grandpatron's
            // verified material so a later `fueros://attach` link verifies and
            // attaches without re-meeting in person
            self.payload.carried.insert(node, id.key_material());
            if !self.known.iter().any(|k| k.keyhash == id.keyhash) {
                self.known.push(id);
            }
            self.changed.insert(rhtn_model::Noun::Contacts);
        }
        let Some(point) = point else {
            return;
        };
        let Some(at) = point_address(&point) else {
            dropped("no address");
            return;
        };
        if self.offer_relocation(node, at, Some(subnet), None) {
            self.adoption_invited = Some(node);
        }
    }

    /// **The patron's adoption of `sender`, as `sender` carried it beside
    /// its patron's node** [author, 2026-11-22], checked against what this
    /// member holds and nothing it does not: an adoption whose adopted
    /// party is `sender` and whose patron is the identity `material` names,
    /// placing `sender` in `subnet`, and signed by both — `sender` under
    /// the key this member pinned at the meeting, the patron under the
    /// material. The patron's identity where all of that holds, why not
    /// otherwise.
    pub(super) fn patrons_adoption_carried(
        &self,
        sender: &Keyhash,
        subnet: &Txid,
        adoption: &[u8],
        material: &[u8],
    ) -> Result<Identity, String> {
        let patron = Identity::from_key_material(material).ok_or("not key material")?;
        let rec = Record::parse(adoption)?;
        if rec.tx_type != TYPE_ADOPTION {
            return Err("not an adoption".into());
        }
        if rec.field_hash(1) != Some(*sender) {
            return Err("an adoption of somebody else".into());
        }
        if rec.field_hash(2) != Some(patron.keyhash) {
            return Err("an adoption by somebody other than the material's".into());
        }
        let at = rec.locator().ok_or("an adoption giving no position")?;
        if at.subnet.unwrap_or(rec.txid) != *subnet {
            return Err("an adoption into another subnet".into());
        }
        let pinned = self
            .known
            .iter()
            .find(|k| k.keyhash == *sender)
            .ok_or("the sender is not pinned")?
            .clone();
        verify::envelope(&[pinned, patron.clone()][..], adoption).map_err(|e| e.to_string())?;
        Ok(patron)
    }

    /// **As either party: the peering body between this client and
    /// `other`** (`wire-format.md` §4.4; design §6.3).
    ///
    /// **A light client peers by locator.** Field 3 and field 4 take "a
    /// network point where that party runs an instance, its locator
    /// otherwise" [author, 2026-09-29], and a phone runs none: this
    /// client's own position goes in its field and the position it holds
    /// for `other` in theirs, each a snapshot at signing that the record
    /// is never reissued for.
    ///
    /// **The presence record is required unconditionally** (design §6.3):
    /// peers share no prior relationship to draw on, so a meeting is the
    /// whole of what a peering rests on. `other_back` is the other
    /// party's own back-pointers, which only they can supply.
    ///
    /// A peering carries none of the subnet's authority (design §15.1),
    /// so nothing here consults a patron and nothing asks one.
    pub fn propose_peering(
        &self,
        other: Keyhash,
        pop: Txid,
        other_back: &[Txid],
        commitment: Option<u64>,
    ) -> Result<Vec<u8>, Abort> {
        let me = self.keyhash();
        if other == me {
            return Err(Abort::Malformed("a peering is with somebody else".into()));
        }
        // the meeting it rests on, held here and of these two
        self.presence_of(&me, &other, &pop)?;
        let mine = self.acting_position();
        let theirs = self.position_held_for(&other)?;
        let back = self.archive.next_back_pointers();
        let (a, b, a_at, b_at, back_a, back_b) = if me <= other {
            (me, other, mine, theirs, back.clone(), other_back.to_vec())
        } else {
            (other, me, theirs, mine, other_back.to_vec(), back.clone())
        };
        let at = |l: &Locator| {
            let mut out = Vec::new();
            l.emit(&mut out);
            rhtn_archive::tx::PeerAt::Position(out)
        };
        Ok(rhtn_archive::tx::peering_body(&rhtn_archive::tx::Peering {
            back: [&back_a, &back_b],
            a,
            b,
            a_at: at(&a_at),
            b_at: at(&b_at),
            timestamp: self.now_s(),
            commitment,
            pop,
        }))
    }

    /// **As the other party: check the peering body, then sign it.**
    ///
    /// What this client can check is what it holds: that the record is
    /// between it and somebody else, that the meeting it rests on is one
    /// of this pair held here, that the address written for *this* party
    /// is this party's own position — nobody else writes where I am — and
    /// that my back-pointers are my archive's next and the timestamp is
    /// one my clock can hold. **The other party's address is theirs to
    /// state** (§4.4's snapshot), so a locator of theirs older than the
    /// one held here is not a fault.
    pub fn review_and_sign_peering(&mut self, body: &[u8]) -> Result<Vec<u8>, Abort> {
        use rhtn_codec::cbor::{Item, map_get, parse_all};
        let me = self.keyhash();
        let item = parse_all(body).map_err(|e| Abort::Malformed(format!("peering body: {e}")))?;
        rhtn_codec::schema::check_body_of_type(body, &item, rhtn_archive::tx::TYPE_PEERING)
            .map_err(|e| Abort::Malformed(format!("peering body: {}", e.0)))?;
        let Item::Map(m) = &item else {
            return Err(Abort::Malformed("peering body is not a map".into()));
        };
        let key_at = |k: u64| -> Option<Keyhash> {
            match map_get(m, k) {
                Some(Item::Bytes(r)) => body[r.clone()].to_vec().try_into().ok(),
                _ => None,
            }
        };
        let refused = |why: String| Abort::NodeRefused(why);

        // 1. a peering of mine, with somebody else
        let a = key_at(1).ok_or_else(|| Abort::Malformed("field 1".into()))?;
        let b = key_at(2).ok_or_else(|| Abort::Malformed("field 2".into()))?;
        let (mine_at, other) = if a == me {
            (3u64, b)
        } else if b == me {
            (4u64, a)
        } else {
            return Err(refused("a peering between other parties".into()));
        };

        // 2. the meeting it rests on, held here and of these two
        let pop: Txid =
            key_at(8).ok_or_else(|| refused("no presence evidence (field 8)".into()))?;
        self.presence_of(&me, &other, &pop)?;

        // 3. where it says I am is where I am: my own position, which is
        //    mine to state and nobody else's
        let r = rhtn_codec::cbor::value_slice(body, mine_at)
            .ok_or_else(|| Abort::Malformed(format!("field {mine_at}")))?;
        let stated = Locator::decode(&body[r]).map_err(|_| {
            refused("the address written for this key is not a locator of its own".into())
        })?;
        let held = self.acting_position();
        if (
            stated.anchor,
            stated.path.as_slice(),
            stated.nibbles,
            stated.subnet,
        ) != (held.anchor, held.path.as_slice(), held.nibbles, held.subnet)
        {
            return Err(refused(
                "the position written for this key is not the one it holds".into(),
            ));
        }

        // 4. my back-pointers, and a timestamp my clock can hold
        let mine = self.archive.next_back_pointers();
        // **key 0 holds one list per signer, in signer order**
        // (`wire-format.md` §3.1), which for a peering is A then B — so
        // the list that is mine is the one at my own side
        let Some(Item::Array(lists)) = map_get(m, 0) else {
            return Err(Abort::Malformed("key 0".into()));
        };
        let whose = usize::from(mine_at == 4);
        let Some(Item::Array(ours)) = lists.get(whose) else {
            return Err(Abort::Malformed(
                "key 0 carries no list for this key".into(),
            ));
        };
        let carried: Vec<Txid> = ours
            .iter()
            .filter_map(|it| match it {
                Item::Bytes(r) => <Txid>::try_from(&body[r.clone()]).ok(),
                _ => None,
            })
            .collect();
        if carried != mine {
            return Err(refused(
                "the back-pointers for this key are not this archive's next".into(),
            ));
        }
        let when = map_get(m, 5)
            .and_then(rhtn_codec::cbor::as_uint)
            .ok_or_else(|| Abort::Malformed("field 5".into()))?;
        let now = self.now_s();
        if when > now.saturating_add(self.cfg.clock_tolerance_s) {
            return Err(refused(format!(
                "the peering is timed {} seconds ahead of this clock",
                when - now
            )));
        }
        self.sign_body(body)
    }

    /// Take a finalised peering: held, and handed to the serving node to
    /// flood (`wire-format.md` §10.1). A peering is no part of this
    /// client's position, so nothing refolds.
    pub fn take_peering(&mut self, envelope: &[u8]) -> Result<Txid, Abort> {
        self.changed.insert(rhtn_model::Noun::Meetings);
        let rec = Record::parse(envelope).map_err(Abort::Record)?;
        if rec.tx_type != rhtn_archive::tx::TYPE_PEERING {
            return Err(Abort::Malformed("not a peering".into()));
        }
        verify::envelope(&self.known, envelope).map_err(|e| Abort::Record(e.to_string()))?;
        let t = rec.txid;
        self.archive.append(rec).map_err(Abort::Record)?;
        self.store.records.insert(t, envelope.to_vec());
        self.outbox.push(Msg::Record(envelope.to_vec()));
        Ok(t)
    }

    /// The presence record `pop` as this client holds it, refused where it
    /// is not held here or is not a meeting of `one` and `two`.
    pub(super) fn presence_of(
        &self,
        one: &Keyhash,
        two: &Keyhash,
        pop: &Txid,
    ) -> Result<(), Abort> {
        let held =
            self.store.records.get(pop).ok_or_else(|| {
                Abort::NodeRefused(format!("no record {} is held here", hex8(pop)))
            })?;
        let rec = Record::parse(held).map_err(Abort::Record)?;
        if rec.tx_type != TYPE_PRESENCE {
            return Err(Abort::NodeRefused(
                "the evidence is not a presence record".into(),
            ));
        }
        let mut met = rec.participants();
        met.sort();
        if met != participants(*one, *two).to_vec() {
            return Err(Abort::NodeRefused(
                "the evidence is a meeting of other parties".into(),
            ));
        }
        Ok(())
    }

    /// The position this client holds for `who`, from the locator it was
    /// handed (§2.3): what a peering writes in that party's field.
    pub(super) fn position_held_for(&self, who: &Keyhash) -> Result<Locator, Abort> {
        let sl = self
            .store
            .contacts
            .get(who)
            .and_then(|c| c.locator.as_deref())
            .ok_or_else(|| {
                Abort::NodeRefused(format!(
                    "no position is held for {}, so nothing says where to reach them",
                    hex8(who)
                ))
            })?;
        Ok(rhtn_archive::locator::SignedLocator::parse(sl)
            .map_err(Abort::Malformed)?
            .locator)
    }

    /// **Candidate providers ordered by how concentrated each already is
    /// inside this client's own horizon, least first**
    /// (`light-client-requirements.md` §6; PRD-11): each candidate's ASN
    /// with how many parties in the horizon are already seen peering from
    /// inside it. Ties keep the caller's order, so a list arrives back in
    /// a stable shape.
    ///
    /// **Nothing is hidden and nothing is scored.** Every candidate comes
    /// back, with its count beside it, because the screen marks the
    /// crowded rather than withholding them — and because what counts as
    /// crowded is a judgement this client has no figure for. The ordering
    /// speaks to one operator's own redundancy and not to the network's:
    /// visibility does not compose (design §16.2.1, §16.3.1).
    #[must_use]
    pub fn providers_by_concentration(&self, candidates: &[u64]) -> Vec<(u64, usize)> {
        let seen = self.horizon.asns_seen();
        let mut out: Vec<(usize, u64, usize)> = candidates
            .iter()
            .enumerate()
            .map(|(i, asn)| (i, *asn, seen.get(asn).map_or(0, |s| s.len())))
            .collect();
        out.sort_by_key(|(i, _, n)| (*n, *i));
        out.into_iter().map(|(_, asn, n)| (asn, n)).collect()
    }

    /// **One provider's zones ordered the same way, least first**
    /// [author, 2026-11-06]: *"If we only disperse by ASN then we are only
    /// remediating provider risk … ASN + region … remediates war,
    /// disaster, power grid, physical network backbone, and local
    /// government risk as well."*  So the screen that chooses a region
    /// asks this, and the screen that chooses a provider asks the
    /// question above it.
    ///
    /// **Counted against this provider's zone of that name and nothing
    /// else**: a zone label is the provider's own word
    /// ([`crate::horizon::ProviderZone`]), so `nyc1` of one company
    /// says nothing about `nyc1` of another. **A party seen at this
    /// provider with no zone stated counts against no zone of it**, since
    /// guessing which would be inventing the evidence the ordering rests
    /// on — the provider's own count has it, and that is the row above.
    ///
    /// Nothing is hidden and nothing is scored, for the reasons
    /// [`Client::providers_by_concentration`] gives.
    #[must_use]
    pub fn zones_by_concentration(&self, asn: u64, candidates: &[String]) -> Vec<(String, usize)> {
        let seen = self.horizon.places_seen();
        let mut out: Vec<(usize, &String, usize)> = candidates
            .iter()
            .enumerate()
            .map(|(i, zone)| {
                let n = seen
                    .get(&(asn, Some(zone.clone())))
                    .map_or(0, std::collections::BTreeSet::len);
                (i, zone, n)
            })
            .collect();
        out.sort_by_key(|(i, _, n)| (*n, *i));
        out.into_iter().map(|(_, z, n)| (z.clone(), n)).collect()
    }

    /// Write this client's own state where it can be read back: its
    /// archive, and the store beside it.
    ///
    /// **The identity is not written here.** It is minted by `rhtn keys`
    /// and read at start; a client that wrote its own signing key each
    /// time it saved would put the key wherever the store went, which is
    /// the aggregation design §13.7.1 spends its length avoiding.
    pub fn save(&self, dir: &std::path::Path) -> std::io::Result<()> {
        self.archive.save(dir)?;
        self.store.save(dir)?;
        std::fs::create_dir_all(dir)?;
        std::fs::write(dir.join("durable"), self.durable())
    }

    /// Start from what is at `dir` under the identity given, or from
    /// nothing where there is nothing there.
    ///
    /// **The positions are re-derived, never loaded.** Where this client
    /// sits is a fold over its own archive ([`Client::adopt_own_positions`]),
    /// so a restored archive reaches the same answer and a stored position
    /// could disagree with the records that produced it.
    pub fn at(
        dir: &std::path::Path,
        id: SigningIdentity,
        known: Vec<Identity>,
        cfg: Config,
        device: Device,
    ) -> std::io::Result<Client> {
        let kh = id.public.keyhash;
        let mut c = Client::new(id, known, cfg, device);
        // the durable blob carries what the two directories do and the
        // payload and horizon besides; where it exists it is the state,
        // and a blob that does not open is an error and not a fresh start
        match std::fs::read(dir.join("durable")) {
            Ok(b) => {
                c.restore_durable(&b).map_err(std::io::Error::other)?;
                return Ok(c);
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
        c.archive = Archive::load(dir, kh)?;
        c.store = ClientStore::load(dir)?;
        c.adopt_own_positions();
        c.sync_known_from_contacts();
        // **derived state is derived at every start** [author, 2026-10-11:
        // a client's behaviour must not depend on what this session did
        // first]: whom this client has met is a fold over its records,
        // and until now it was folded only at a finalize — so a restarted
        // client had met nobody until its next ceremony ended, nominated
        // nobody, and recognised none of a bundle it had every right to
        c.refresh_acquaintance();
        Ok(c)
    }

    /// Everything this device keeps for its next start (`crate::durable`):
    /// the archive's records, the store, the payload state, the horizon's
    /// records, snapshot and delegations, and the provider credential.
    /// The seed is not here: it is the platform's key storage's, and the
    /// shell supplies it at every start.
    pub fn durable(&self) -> Vec<u8> {
        use rhtn_codec::encode::*;
        let mut out = Vec::new();
        emit_array_head(&mut out, 7);
        let records: Vec<&Vec<u8>> = self.archive.records().map(|r| &r.bytes).collect();
        emit_array_head(&mut out, records.len());
        for r in records {
            emit_bstr(&mut out, r);
        }
        emit_bstr(&mut out, &self.store.encode());
        emit_bstr(&mut out, &self.payload.encode());
        // **the seen fact, not the act** (`infra-client-requirements.md`
        // §4.3, design §15.1.1 [author, 2026-09-23]): a client is no party
        // to another's adoption, so what it keeps of one is that it took it
        // and the shape it produced.  Written as `[txid, effective]`; a
        // blob written before this carried the bodies, and is read.
        let seen = self.horizon.seen();
        emit_array_head(&mut out, seen.len());
        for (txid, effective) in seen {
            emit_array_head(&mut out, 2);
            emit_bstr(&mut out, &txid);
            emit_uint(&mut out, effective);
        }
        emit_bstr(&mut out, &self.horizon.materialise().encode());
        emit_bstr(&mut out, &self.horizon.delegations_held());
        // the holder: whose state this is, so a blob is refused by any other
        // client, a device's material and sessions being its own; and what
        // it holds for its provider
        // and the application secret, the device's own, beside them
        emit_array_head(&mut out, 3);
        emit_bstr(&mut out, &self.public.keyhash);
        crate::durable::emit_opt_bstr(&mut out, self.provider_credential.as_deref());
        crate::durable::emit_opt_bstr(&mut out, self.application_secret.as_ref().map(|s| &s[..]));
        out
    }

    /// **The relations of this client's state, each as its own blob**
    /// [restructure step 5, 2026-11-14]: the archive, the store, the
    /// payload material, the horizon, the delegations and the holder, each
    /// `[version, body]` so a reader refuses what it cannot read rather than
    /// misreading it, and each written when it changes — a message sent
    /// does not rewrite the archive, and a bad write loses one relation.
    pub fn durable_parts(&self) -> Vec<(&'static str, Vec<u8>)> {
        use rhtn_codec::encode::*;
        let mut out = Vec::new();
        let mut part = |name: &'static str, body: &dyn Fn(&mut Vec<u8>)| {
            let mut b = Vec::new();
            emit_array_head(&mut b, 2);
            emit_uint(&mut b, RELATION_VERSION);
            body(&mut b);
            out.push((name, b));
        };
        part(RELATION_ARCHIVE, &|b| {
            let records: Vec<&Vec<u8>> = self.archive.records().map(|r| &r.bytes).collect();
            emit_array_head(b, records.len());
            for r in records {
                emit_bstr(b, r);
            }
        });
        part(RELATION_STORE, &|b| emit_bstr(b, &self.store.encode()));
        part(RELATION_PAYLOAD, &|b| emit_bstr(b, &self.payload.encode()));
        part(RELATION_HORIZON, &|b| {
            emit_array_head(b, 2);
            let seen = self.horizon.seen();
            emit_array_head(b, seen.len());
            for (txid, effective) in seen {
                emit_array_head(b, 2);
                emit_bstr(b, &txid);
                emit_uint(b, effective);
            }
            emit_bstr(b, &self.horizon.materialise().encode());
        });
        part(RELATION_DELEGATIONS, &|b| {
            emit_bstr(b, &self.horizon.delegations_held())
        });
        part(RELATION_HOLDER, &|b| {
            emit_array_head(b, 3);
            emit_bstr(b, &self.public.keyhash);
            crate::durable::emit_opt_bstr(b, self.provider_credential.as_deref());
            crate::durable::emit_opt_bstr(b, self.application_secret.as_ref().map(|s| &s[..]));
        });
        out
    }

    /// Restore from the relations [`Client::durable_parts`] wrote: every
    /// relation must be present and open, or nothing changes.
    pub fn restore_parts(&mut self, parts: &[(String, Vec<u8>)]) -> Result<Restored, String> {
        use crate::durable::*;
        let get = |name: &str| -> Result<(&[u8], rhtn_codec::cbor::Item), String> {
            let (_, b) = parts
                .iter()
                .find(|(n, _)| n == name)
                .ok_or_else(|| format!("no {name} relation"))?;
            let (_, f) = parse_array(b, 2).ok_or_else(|| format!("{name}: not a relation"))?;
            if uint(&f[0]) != Some(RELATION_VERSION) {
                return Err(format!("{name}: a version this reader does not know"));
            }
            Ok((b.as_slice(), f[1].clone()))
        };
        let (ab, archive) = get(RELATION_ARCHIVE)?;
        let (sb, store) = get(RELATION_STORE)?;
        let (pb, payload) = get(RELATION_PAYLOAD)?;
        let (hb, horizon) = get(RELATION_HORIZON)?;
        let (db, delegations) = get(RELATION_DELEGATIONS)?;
        let (ob, holder) = get(RELATION_HOLDER)?;
        let hz = array(&horizon).ok_or("horizon")?;
        if hz.len() != 2 {
            return Err("horizon".into());
        }
        let parsed = Parsed::read(
            &archive,
            ab,
            &store,
            sb,
            &payload,
            pb,
            &hz[0],
            &hz[1],
            hb,
            &delegations,
            db,
            &holder,
            ob,
        )?;
        self.apply_parsed(parsed)
    }

    /// Restore from the one blob [`Client::durable`] wrote: the shape every
    /// client wrote before the relations were split, read for the
    /// migration and by the backups.
    pub fn restore_durable(&mut self, b: &[u8]) -> Result<Restored, String> {
        use crate::durable::*;
        let (_, f) = parse_array(b, 7).ok_or("not a durable state")?;
        let parsed = Parsed::read(
            &f[0], b, &f[1], b, &f[2], b, &f[3], &f[4], b, &f[5], b, &f[6], b,
        )?;
        self.apply_parsed(parsed)
    }

    /// **Everything is built into temporaries before any of it lands**: the
    /// last fallible step is behind the first replacement, so a refusal
    /// leaves this client exactly as it was.
    pub(super) fn apply_parsed(&mut self, parsed: Parsed) -> Result<Restored, String> {
        let Parsed {
            owner,
            recs,
            store,
            payload,
            held,
            snap,
            delegations,
            provider,
            application_secret,
        } = parsed;
        if let Some(owner) = owner
            && owner != self.public.keyhash
        {
            return Err("this state belongs to another identity".into());
        }
        let kh = self.public.keyhash;
        let parsed_records: Vec<Record> = recs
            .iter()
            .map(|r| Record::parse(r))
            .collect::<Result<_, _>>()
            .map_err(|e| format!("record: {e}"))?;
        // in chain order, whatever order they were kept in: the archive's
        // one loader (`rhtn_archive::chain::Archive::from_records`)
        let archive =
            Archive::from_records(kh, parsed_records).map_err(|e| format!("record: {e}"))?;
        let records = archive.len();
        let mut horizon = Horizon::new(kh);
        for h in held {
            match h {
                HeldSeen::Fact(txid, effective) => horizon.restore_seen(txid, effective),
                HeldSeen::Act(bytes) => {
                    horizon.restore_record(bytes);
                }
            }
        }
        let woke = horizon.wake(Some(&snap), &self.known);
        horizon
            .restore_delegations(&delegations)
            .ok_or("delegations")?;
        self.archive = archive;
        self.store = store;
        // the secrets are the identity's: derived again where the seed is
        // here, and kept as written where they were handed over
        let card = self.payload.card.take();
        let derived = self.payload.secret.take();
        self.payload = payload;
        self.payload.card = card;
        if self.payload.secret.is_none() {
            self.payload.secret = derived;
        }
        self.horizon = horizon;
        self.provider_credential = provider;
        self.application_secret = application_secret;
        self.positions.clear();
        self.root_subnet = None;
        self.scopes.clear();
        self.root_carried = false;
        self.adopt_own_positions();
        // derived state is derived at every start (see `at`)
        self.sync_known_from_contacts();
        self.sync_horizon_contacts();
        self.refresh_acquaintance();
        Ok(Restored {
            records,
            horizon: woke,
        })
    }

    /// Take a backup's contents into a client that holds nothing yet: the
    /// records appended in order, the store and the provider credential
    /// installed, positions re-derived.  **Refused on a client with an
    /// archive**: what a client does with contents that would replace an
    /// intact identity is a decision, not a side effect of opening a file.
    pub fn install(&mut self, contents: backup::Contents) -> Result<usize, String> {
        self.install_returning_threads(contents).map(|(n, _)| n)
    }

    /// Install a backup and hand back any carried DM-thread snapshot for the
    /// FFI layer to re-seal under this device's storage key [bench, 2026-11-30].
    pub fn install_returning_threads(
        &mut self,
        mut contents: backup::Contents,
    ) -> Result<(usize, backup::ThreadSnapshot), String> {
        if !self.archive.is_empty() {
            return Err("this client already holds an archive".into());
        }
        // **decryption establishes which key this reader holds, not which
        // identity wrote the blob.**  Every backup names its subject in its
        // own right, and one that names another is refused however it
        // opened.
        match contents.owner {
            Some(owner) if owner == self.public.keyhash => {}
            Some(_) => return Err("this backup belongs to another identity".into()),
            None => return Err("this backup names no owner".into()),
        }
        let parsed: Vec<Record> = contents
            .records
            .iter()
            .map(|r| Record::parse(r))
            .collect::<Result<_, _>>()
            .map_err(|e| format!("record: {e}"))?;
        let archive = Archive::from_records(self.public.keyhash, parsed)
            .map_err(|e| format!("record: {e}"))?;
        let n = archive.len();
        self.archive = archive;
        // taken out rather than moved out: the contents wipe their seeds
        // on drop, and a type that drops cannot be moved out of piecemeal
        self.store = std::mem::take(&mut contents.store);
        self.provider_credential = contents.provider.take();
        let agreed = std::mem::take(&mut contents.agreed);
        let threads = std::mem::take(&mut contents.threads);
        let extras = std::mem::take(&mut contents.extras);
        for (node, addrs) in agreed {
            if !addrs.is_empty() {
                self.agree_to(node, addrs);
            }
        }
        for (node, material) in extras.carried {
            self.payload.carried.insert(node, material);
        }
        for (anchor, node) in extras.serving_at {
            self.payload.serving_at.insert(anchor, node);
        }
        for (peer, anchor) in extras.last_from {
            self.payload.last_from.insert(peer, anchor);
        }
        for (node, held) in extras.relocations {
            self.payload.relocations.insert(node, held);
        }
        // Fallback for pre-6-field backups of an operator: recover serving
        // agreement from any assigned operator instance remembered in the
        // restored store so the restored operator attaches automatically.
        if self.payload.agreed.is_empty() {
            let own_addrs: Vec<String> = self
                .store
                .operator_instances
                .values()
                .filter(|i| !i.unassigned)
                .filter_map(|i| {
                    if !i.endpoint.is_empty() {
                        Some(i.endpoint.clone())
                    } else if !i.at.is_empty() {
                        Some(format!("{}:7431", i.at.split(':').next().unwrap_or(&i.at)))
                    } else {
                        None
                    }
                })
                .collect();
            if !own_addrs.is_empty() {
                self.agree_to(self.public.keyhash, own_addrs);
            }
        }
        // Rebuild `known` from restored contacts AND carried grandpatron keys
        // before waking `horizon` so every subnet's topology verifies cleanly
        // [bench, 2026-11-30].
        self.sync_known_from_contacts();
        if let Some(board_bytes) = extras.boards {
            self.restore_board(&board_bytes);
            self.reset_board_cursors();
        }
        if let Some(hb) = extras.horizon
            && let Some((_, hf)) = crate::durable::parse_array(&hb, 2)
        {
            let mut horizon = Horizon::new(self.public.keyhash);
            if let Some(seen_items) = crate::durable::array(&hf[0]) {
                for entry in seen_items {
                    if let Some(pair) = crate::durable::array(entry)
                        && pair.len() == 2
                        && let Some(txid) = crate::durable::fixed::<32>(&hb, &pair[0])
                        && let Some(eff) = crate::durable::uint(&pair[1])
                    {
                        horizon.restore_seen(txid, eff);
                    }
                }
            }
            if let Some(snap_bytes) = crate::durable::bytes(&hb, &hf[1])
                && let Some(snap) = rhtn_archive::topology::Snapshot::decode(&snap_bytes)
            {
                horizon.wake(Some(&snap), &self.known);
            }
            if let Some(db) = extras.delegations {
                let _ = horizon.restore_delegations(&db);
            }
            self.horizon = horizon;
        }
        self.positions.clear();
        self.root_subnet = None;
        self.scopes.clear();
        self.root_carried = false;
        self.adopt_own_positions();
        self.sync_horizon_contacts();
        self.refresh_acquaintance();
        self.changed.extend([
            rhtn_model::Noun::Contacts,
            rhtn_model::Noun::Subnets,
            rhtn_model::Noun::Lines,
            rhtn_model::Noun::Profiles,
            rhtn_model::Noun::Meetings,
            rhtn_model::Noun::Connection,
            rhtn_model::Noun::Board,
            rhtn_model::Noun::Instances,
        ]);
        Ok((n, threads))
    }

    /// Everything a device loss would take away, enveloped under the key
    /// the identity derives (design §13.7.1).
    ///
    /// **The identity stays out.** The store writes no key and neither
    /// does this: what opens the blob is what a holder puts on a device by
    /// hand (`light-client-requirements.md` §2), and a device holding no
    /// seed can write no backup — [`backup::Failure::NoKey`].
    pub fn export(&self) -> Result<Vec<u8>, backup::Failure> {
        self.export_with_threads(Vec::new())
    }

    /// Same as [`Self::export`], carrying decrypted DM-thread snapshots
    /// and multi-subnet routing/board/horizon state inside the encrypted
    /// backup envelope [bench, 2026-11-30].
    pub fn export_with_threads(
        &self,
        threads: backup::ThreadSnapshot,
    ) -> Result<Vec<u8>, backup::Failure> {
        use rhtn_codec::encode::*;
        let root = self
            .signer()
            .map_err(|_| backup::Failure::NoKey)?
            .identity_root();
        let seen = self.horizon.seen();
        let snap = self.horizon.materialise().encode();
        let horizon = if !seen.is_empty() || !self.horizon.table.bindings().is_empty() {
            let mut h = Vec::new();
            emit_array_head(&mut h, 2);
            emit_array_head(&mut h, seen.len());
            for (txid, effective) in seen {
                emit_array_head(&mut h, 2);
                emit_bstr(&mut h, &txid);
                emit_uint(&mut h, effective);
            }
            emit_bstr(&mut h, &snap);
            Some(h)
        } else {
            None
        };
        let delegations_bytes = self.horizon.delegations_held();
        let delegations =
            (!delegations_bytes.is_empty() && horizon.is_some()).then_some(delegations_bytes);
        let boards = self.has_boards().then(|| self.board_part());
        let contents = backup::Contents {
            owner: Some(self.public.keyhash),
            records: self.archive.records().map(|r| r.bytes.clone()).collect(),
            store: self.store.clone(),
            provider: self.provider_credential.clone(),
            agreed: self
                .payload
                .agreed
                .iter()
                .map(|(k, v)| (*k, v.clone()))
                .collect(),
            threads,
            extras: backup::BackupExtras {
                carried: self
                    .payload
                    .carried
                    .iter()
                    .map(|(k, v)| (*k, v.clone()))
                    .collect(),
                serving_at: self
                    .payload
                    .serving_at
                    .iter()
                    .map(|(k, v)| (*k, *v))
                    .collect(),
                last_from: self
                    .payload
                    .last_from
                    .iter()
                    .map(|(k, v)| (*k, *v))
                    .collect(),
                relocations: self
                    .payload
                    .relocations
                    .iter()
                    .map(|(k, v)| (*k, v.clone()))
                    .collect(),
                boards,
                horizon,
                delegations,
            },
        };
        backup::export(&contents, &backup::Wrap::identity(), root)
    }

    /// **What a peer holds for this client** (design §6.3): the records
    /// and the view kept beside them — contacts, held locators, profiles,
    /// the own-capture rows — and **not the sealed captures of others, not
    /// the provider credential, never the identity**.  Under the same key
    /// as [`Client::export`], so a peer holds ciphertext it cannot read.
    pub fn export_for_peer(&self) -> Result<Vec<u8>, backup::Failure> {
        let root = self
            .signer()
            .map_err(|_| backup::Failure::NoKey)?
            .identity_root();
        let contents = backup::Contents {
            owner: Some(self.public.keyhash),
            records: self.archive.records().map(|r| r.bytes.clone()).collect(),
            store: self.store_for_peer(),
            provider: None,
            agreed: self
                .payload
                .agreed
                .iter()
                .map(|(k, v)| (*k, v.clone()))
                .collect(),
            threads: Vec::new(),
            extras: backup::BackupExtras {
                carried: self
                    .payload
                    .carried
                    .iter()
                    .map(|(k, v)| (*k, v.clone()))
                    .collect(),
                serving_at: self
                    .payload
                    .serving_at
                    .iter()
                    .map(|(k, v)| (*k, *v))
                    .collect(),
                ..Default::default()
            },
        };
        backup::export(&contents, &backup::Wrap::identity(), root)
    }

    /// The store as a peer blob carries it: without the sealed captures
    /// of others and without what this client holds for its own peers.
    pub(super) fn store_for_peer(&self) -> ClientStore {
        let mut store = self.store.clone();
        store.sealed.clear();
        store.held_for.clear();
        store
    }

    /// The plaintext a peer blob would carry now, digested: what decides
    /// whether a round has anything new to deposit.
    pub(super) fn peer_blob_digest(&self) -> [u8; 32] {
        let mut pre = Vec::new();
        for r in self.archive.records() {
            pre.extend_from_slice(&r.txid);
        }
        pre.extend_from_slice(&self.store_for_peer().encode());
        rhtn_codec::cose::sha256(&pre)
    }

    /// **Bring this client up to what a peer holds for it** (design §6.3,
    /// and §23.3's rule for a device that is behind): the blob opens under
    /// this identity or it is nothing; it names this identity or it is
    /// refused; then what it holds and this client does not is taken —
    /// records appended where they verify, contacts and the rest of the
    /// view inserted where absent.  **Nothing held here is replaced**: a
    /// peer's copy is older than the device that made it, and what is
    /// here is what this device knows now.  How much was taken.
    pub fn reconcile_from_peer(&mut self, blob: &[u8]) -> Result<Reconciled, String> {
        let root = self
            .signer()
            .map_err(|_| backup::Failure::NoKey.to_string())?
            .identity_root();
        let contents = backup::import(blob, root).map_err(|e| e.to_string())?;
        match contents.owner {
            Some(owner) if owner == self.public.keyhash => {}
            Some(_) => return Err("the blob a peer returned belongs to another identity".into()),
            None => return Err("the blob a peer returned names no owner".into()),
        }
        Ok(self.take_contents(contents, "peer"))
    }

    /// **Take what another holder of this identity's state has and this
    /// device lacks** (design §6.3 for a peer's blob, §23.3 for another
    /// device's dataset): the material its contacts carry first, then its
    /// records where they verify and chain, then the rest of the view
    /// where absent here.  **Nothing held here is replaced**: what is here
    /// is what this device knows now.  How much was taken, and how much
    /// refused.
    pub(super) fn take_contents(
        &mut self,
        mut contents: backup::Contents,
        via: &'static str,
    ) -> Reconciled {
        contents.scan(self.now_s(), self.cfg.subject.retention_seconds);
        let mut out = Reconciled::default();
        let theirs = std::mem::take(&mut contents.store);
        // **the contacts carry the material the records verify under**: a
        // device restored from its phrase knows nobody, so the material
        // comes in ahead of the records, and the pins follow the contacts
        // (§9.1). Insert the rich contacts from `theirs.contacts` BEFORE
        // calling `self.learned(who)`, so pending horizon replay cannot
        // pre-populate bare `How::Horizon` stubs that shadow the richer
        // backed-up contacts [bench, 2026-12-01].
        let mut newly_known = Vec::new();
        for c in theirs.contacts.values() {
            if let Some(idn) = Identity::from_key_material(&c.material)
                && !self.known.iter().any(|k| k.keyhash == idn.keyhash)
            {
                newly_known.push(idn.keyhash);
                self.known.push(idn);
            }
        }
        for (node, material) in contents.extras.carried {
            if !self.payload.carried.contains_key(&node) {
                if let Some(idn) = Identity::from_key_material(&material)
                    && !self.known.iter().any(|k| k.keyhash == idn.keyhash)
                {
                    newly_known.push(idn.keyhash);
                    self.known.push(idn);
                }
                self.payload.carried.insert(node, material);
            }
        }
        for (node, addrs) in contents.agreed {
            if !addrs.is_empty() {
                self.payload.agreed.entry(node).or_insert(addrs);
            }
        }
        for (anchor, node) in contents.extras.serving_at {
            self.payload.serving_at.entry(anchor).or_insert(node);
        }
        out.contacts += insert_absent(&mut self.store.contacts, theirs.contacts);
        for who in newly_known {
            self.learned(who);
        }
        // records: the ones not held, each verified under the keys this
        // client knows before it is appended, oldest first.  **A successor
        // ahead of its predecessor waits for it** rather than being
        // refused: the pass repeats while it makes progress, and what
        // still will not chain when it stops is refused
        let mut pending: Vec<Record> = contents
            .records
            .iter()
            .filter_map(|r| Record::parse(r).ok())
            .filter(|r| self.archive.get(&r.txid).is_none())
            .collect();
        pending.sort_by_key(|r| (r.effective, r.txid));
        loop {
            let before = pending.len();
            let mut again = Vec::new();
            for rec in pending {
                if verify::envelope(&self.known, &rec.bytes).is_err() {
                    out.refused += 1;
                    continue;
                }
                let (t, bytes) = (rec.txid, rec.bytes.clone());
                match self.archive.append(rec.clone()) {
                    Ok(_) => {
                        self.store.records.entry(t).or_insert(bytes);
                        out.records += 1;
                    }
                    Err(_) => again.push(rec),
                }
            }
            if again.is_empty() {
                break;
            }
            if again.len() == before {
                out.refused += again.len();
                break;
            }
            pending = again;
        }
        // the name this client went by, where it has none now
        if self.store.default_alias.is_none() && theirs.default_alias.is_some() {
            self.store.default_alias = theirs.default_alias.clone();
            out.other += 1;
        }
        out.other += insert_absent(&mut self.store.records, theirs.records);
        out.other += insert_absent(&mut self.store.own, theirs.own);
        out.other += insert_absent(&mut self.store.late, theirs.late);
        out.other += insert_absent(&mut self.store.disclosures, theirs.disclosures);
        out.other += insert_absent(&mut self.store.profiles, theirs.profiles);
        out.other += insert_absent(&mut self.store.subnet_profiles, theirs.subnet_profiles);
        out.other += insert_absent(&mut self.store.direct_hints, theirs.direct_hints);
        out.other += insert_absent(&mut self.store.placements, theirs.placements);
        out.other += insert_absent(&mut self.store.transfers, theirs.transfers);
        // **the sealed captures, as the ciphertext they are, and the blobs
        // held for peers** (design §23.3): a peer's blob carries neither
        // (`store_for_peer`), another device of this identity's dataset
        // carries both, and a replica of a capture whose key its subject
        // has not released is as inert here as where it came from
        out.other += insert_absent(&mut self.store.sealed, theirs.sealed);
        out.other += insert_absent(&mut self.store.held_for, theirs.held_for);
        if out.records > 0 {
            self.positions.clear();
            self.root_subnet = None;
            self.scopes.clear();
            self.root_carried = false;
            self.adopt_own_positions();
        }
        // what came in is a change like any other: the shell redraws what
        // it shows of it
        if out.contacts > 0 {
            self.changed.insert(rhtn_model::Noun::Contacts);
        }
        if out.other > 0 {
            self.changed.insert(rhtn_model::Noun::Profiles);
        }
        if out.records > 0 {
            self.changed.extend([
                rhtn_model::Noun::Subnets,
                rhtn_model::Noun::Lines,
                rhtn_model::Noun::Meetings,
            ]);
        }
        tracing::info!(
            target: "peer",
            via,
            records = out.records,
            contacts = out.contacts,
            other = out.other,
            refused = out.refused,
            "peer.reconciled"
        );
        out
    }

    /// **This device's half of a dataset pairing** (`wire-format.md`
    /// §14.3.3), to show the other device of this identity: a fresh
    /// contribution and this archive's heads.  Showing a new one ends any
    /// pairing before it.  **The carriage is the local interface alone**
    /// (design §23.3): the dataset is design §10.2's second factor, so no
    /// network path and no credential fetches it, and the two operations
    /// that move it run only behind a pairing and the person's yes.
    pub fn dataset_contribution(&mut self) -> Vec<u8> {
        let mut c = [0u8; 16];
        self.device.random.fill(&mut c);
        let heads = self.archive.heads();
        let bytes = crate::local::DatasetContribution {
            material: self.public.key_material(),
            device: self.keyhash(),
            contribution: c,
            heads: heads.clone(),
        }
        .encode();
        self.pairing = Some(Pairing {
            mine: c,
            theirs: None,
        });
        tracing::info!(
            target: "cer",
            which = "dataset-contribution",
            bytes = bytes.len(),
            heads = heads.len(),
            "cer.optical.shown"
        );
        bytes
    }

    /// **The other device's half, read off its screen.**  It must name
    /// this identity: a contribution from any other is refused as not mine,
    /// the dataset being for a device of this identity and nobody else.
    /// Either device may show first; a device that has not shown its own
    /// draws it now.  What comes back is the other device's heads, which is
    /// what the hand-over is measured against.
    pub fn take_dataset_contribution(&mut self, bytes: &[u8]) -> Result<Vec<Txid>, Abort> {
        let read = crate::local::DatasetContribution::decode(bytes).map_err(Abort::Malformed)?;
        if read.device != self.keyhash() {
            return Err(abort(
                "take_dataset_contribution",
                Abort::NotMine("a device of another identity"),
            ));
        }
        if self.pairing.is_none() {
            let mut c = [0u8; 16];
            self.device.random.fill(&mut c);
            self.pairing = Some(Pairing {
                mine: c,
                theirs: None,
            });
        }
        let p = self.pairing.as_mut().expect("drawn above");
        p.theirs = Some((read.contribution, read.heads.clone()));
        tracing::info!(
            target: "cer",
            which = "dataset-contribution",
            bytes = bytes.len(),
            heads = read.heads.len(),
            "cer.optical.read"
        );
        Ok(read.heads)
    }

    /// The pairing key and id, once both contributions are in, with the
    /// other device's heads: `NotActive` with no pairing under way,
    /// `NoCeremonyId` with this side's contribution shown and the other's
    /// not yet read.
    pub(super) fn pairing_keys(&self) -> Result<Paired, Abort> {
        let p = self.pairing.as_ref().ok_or(Abort::NotActive)?;
        let (theirs, heads) = p.theirs.as_ref().ok_or(Abort::NoCeremonyId)?;
        Ok(Paired {
            key: crate::keys::dataset_key(&p.mine, theirs),
            id: crate::keys::dataset_id(&p.mine, theirs),
            heads: heads.clone(),
        })
    }

    /// **The pairing's id**, once both contributions are held: what a
    /// shell names the local link by, as a ceremony's is named by its
    /// ceremony-id (`wire-format.md` §14.3.3).  The key stays here.
    pub fn dataset_pairing_id(&self) -> Result<[u8; 32], Abort> {
        Ok(self.pairing_keys()?.id)
    }

    /// **The dataset for the paired device, sealed, once its holder says
    /// yes** (design §23.3; `wire-format.md` §14.3.3): what the other's
    /// heads do not reach and the whole of the view, under the pairing key.
    /// The person's no is the refusal, and nothing is composed before it.
    pub fn dataset_carriage(&mut self) -> Result<Vec<u8>, Abort> {
        let Paired { key, id, heads } = self.pairing_keys()?;
        if !self
            .device
            .operator
            .ask("Hand everything this device holds of your identity to the device beside it?")
        {
            return Err(abort("dataset_carriage", Abort::Declined));
        }
        let plain = Zeroizing::new(self.dataset_for(&heads));
        tracing::info!(target: "cer", direction = "sent", bytes = plain.len(), "cer.dataset");
        Ok(crate::local::seal_carriage(&key, &id, &plain))
    }

    /// **The paired device's dataset, opened and taken once its holder says
    /// yes.**  Asked before anything is opened; unsealable under this
    /// pairing is refused as such; what opens is taken as a peer's blob is,
    /// with the sealed captures and held blobs besides.
    pub fn take_dataset_carriage(&mut self, sealed: &[u8]) -> Result<Reconciled, Abort> {
        let Paired { key, id, .. } = self.pairing_keys()?;
        if !self
            .device
            .operator
            .ask("Take everything the device beside you holds of your identity into this one?")
        {
            return Err(abort("take_dataset_carriage", Abort::Declined));
        }
        let plain = crate::local::open_carriage(&key, &id, sealed)
            .ok_or_else(|| abort("take_dataset_carriage", Abort::Unsealable))?;
        tracing::info!(target: "cer", direction = "received", bytes = plain.len(), "cer.dataset");
        self.take_dataset(&plain)
            .map_err(|e| abort("take_dataset_carriage", Abort::Malformed(e)))
    }

    /// **Everything this device holds of the identity, for another device
    /// of it that is behind** (design §23.3; `light-client-requirements.md`
    /// §4.2): the records the other's heads do not reach, and the whole of
    /// the view kept beside the archive — the contacts with the locators
    /// and aliases they carry, the profiles, the own-capture rows, the
    /// disclosure sets, late responses, direct hints and the blobs held for
    /// peers — and the sealed captures, as the ciphertext they are; and
    /// the nodes agreed to, with the addresses each agreement names
    /// [author, 2026-11-23], so the other device attaches where this one
    /// does.
    ///
    /// **No seed and no credential cross.**  The store writes no key; a
    /// signing device holds the identity because its holder put the
    /// material there (§2), and a device holding a transport credential
    /// acquires none here.  The provider credential is the backup's
    /// (design §13.7.1) and not the dataset's.  **Plaintext**: the bearer
    /// is the two devices' own (`wire-format.md` §14.3.3), and what it
    /// carries is what the other device already has the right to hold.
    ///
    /// `their_heads` is what the other device holds as its archive's
    /// heads; a record reachable from them in this archive is one it has,
    /// and is left out.  Heads this archive does not hold constrain
    /// nothing, and the other side drops what it already holds.
    pub(crate) fn dataset_for(&self, their_heads: &[Txid]) -> Vec<u8> {
        use rhtn_codec::encode::*;
        let me = self.keyhash();
        let mut reached: BTreeSet<Txid> = BTreeSet::new();
        let mut stack: Vec<Txid> = their_heads
            .iter()
            .copied()
            .filter(|h| self.archive.get(h).is_some())
            .collect();
        while let Some(t) = stack.pop() {
            if reached.insert(t)
                && let Some(r) = self.archive.get(&t)
            {
                stack.extend(r.back_pointers_of(&me).unwrap_or(&[]).iter().copied());
            }
        }
        let records: Vec<Vec<u8>> = self
            .archive
            .records()
            .filter(|r| !reached.contains(&r.txid))
            .map(|r| r.bytes.clone())
            .collect();
        let contents = backup::Contents {
            owner: Some(me),
            records,
            store: self.store.clone(),
            provider: None,
            agreed: Vec::new(),
            threads: Vec::new(),
            extras: Default::default(),
        };
        let heads = self.archive.heads();
        let mut out = Vec::new();
        emit_array_head(&mut out, 5);
        emit_uint(&mut out, DATASET_VERSION);
        emit_bstr(&mut out, &me);
        emit_array_head(&mut out, heads.len());
        for h in &heads {
            emit_bstr(&mut out, h);
        }
        emit_bstr(&mut out, &backup::encode_contents(&contents));
        emit_array_head(&mut out, self.payload.agreed.len());
        for (node, addresses) in &self.payload.agreed {
            emit_array_head(&mut out, 2);
            emit_bstr(&mut out, node);
            emit_array_head(&mut out, addresses.len());
            for a in addresses {
                emit_tstr(&mut out, a);
            }
        }
        tracing::info!(
            target: "peer",
            records = contents.records.len(),
            heads = heads.len(),
            "peer.dataset"
        );
        out
    }

    /// **Another device of this identity handed over what it holds**
    /// (design §23.3; `light-client-requirements.md` §4.2): refused unless
    /// it names this identity, then taken as a peer's blob is — records
    /// appended where they verify and chain, a fork kept as the two heads
    /// design §10.3's next record merges, the view and the sealed captures
    /// inserted where absent.  **Nothing is asked of the person and nothing
    /// of a seed**: a device holding none takes it as readily, and signs no
    /// more afterwards than before.
    ///
    /// **The other device's agreements are the person's**, both holders
    /// having said yes to the hand-over: each is taken, replacing this
    /// device's for the same node, and none this device holds is
    /// withdrawn [author, 2026-11-23].
    pub(crate) fn take_dataset(&mut self, bytes: &[u8]) -> Result<Reconciled, String> {
        use rhtn_codec::cbor::{Item, parse_all};
        let item = parse_all(bytes).map_err(|_| "not a dataset".to_string())?;
        let Item::Array(f) = &item else {
            return Err("not a dataset".into());
        };
        let [v, owner, _heads, body, agreed] = f.as_slice() else {
            return Err("not a dataset".into());
        };
        match v {
            Item::Uint(n) if *n == DATASET_VERSION => {}
            _ => return Err("a dataset version this reader does not know".into()),
        }
        let Item::Bytes(o) = owner else {
            return Err("not a dataset".into());
        };
        if bytes[o.clone()] != self.public.keyhash[..] {
            return Err("this dataset belongs to another identity".into());
        }
        let Item::Bytes(b) = body else {
            return Err("not a dataset".into());
        };
        let contents = backup::decode_contents(&bytes[b.clone()])
            .ok_or("the dataset's contents do not read")?;
        match contents.owner {
            Some(k) if k == self.public.keyhash => {}
            _ => return Err("this dataset names another owner".into()),
        }
        let agreements =
            dataset_agreements(bytes, agreed).ok_or("the dataset's agreements do not read")?;
        let taken = self.take_contents(contents, "device");
        // one naming no address is nothing to dial, and is left out
        for (node, addresses) in agreements.into_iter().filter(|(_, a)| !a.is_empty()) {
            self.agree_to(node, addresses);
        }
        Ok(taken)
    }

    /// **Every contact out of the dataset**, how many went: the bench's
    /// lever for watching a peer's copy bring them back (design §6.3).
    /// What this client verifies by is untouched, so its sessions and
    /// its pins stand; the contacts are what the next round's returned
    /// blob is reconciled against.
    pub fn forget_contacts(&mut self) -> usize {
        let n = self.store.contacts.len();
        self.store.contacts.clear();
        if n > 0 {
            self.changed.insert(rhtn_model::Noun::Contacts);
        }
        n
    }

    /// Rounds a peer may stay silent before what was deposited with it is
    /// taken as lost and deposited again, the first time; the interval
    /// doubles after each, up to [`PEER_REOPEN_CEILING`], so a peer that is
    /// gone costs a deposit ever more rarely. A client's own number, no
    /// part of the wire.
    pub const PEER_REOPEN_AFTER: u32 = 2;
    /// The longest a reopening interval grows to, in rounds.
    pub const PEER_REOPEN_CEILING: u32 = 64;

    /// **What goes to a peer on contact** (design §6.3): this client's
    /// current locator, so the peer's copy of where it stands is the
    /// present one; a request for the blob the peer holds of it; and a
    /// fresh deposit where the dataset changed since the last.  Queued in
    /// the outbox; `None` where `peer` is not one.
    pub fn greet_peer(&mut self, peer: Keyhash, held: bool) -> Option<()> {
        if !self.peers().contains(&peer) {
            return None;
        }
        // **a peer silent for too many rounds may have lost what it
        // held**: a process restored from its phrase holds no deposit,
        // so what was deposited there is taken as lost and goes again at
        // the next held contact
        let (silent, at) = self
            .peer_silence
            .entry(peer)
            .or_insert((0, Self::PEER_REOPEN_AFTER));
        *silent += 1;
        if *silent >= *at {
            *silent = 0;
            *at = (*at * 2).min(Self::PEER_REOPEN_CEILING);
            let next = *at;
            self.deposited.remove(&peer);
            tracing::info!(target: "peer", peer = %id8(&peer), next_after = next, "peer.reopen");
        }
        // **a greeting that waited for a node key is stale once another
        // goes**: whatever of the last greetings parked behind a fetch is
        // dropped before this one is queued, so a key that arrives carries
        // one greeting and not a round per minute of waiting [bench
        // 584a275-restore-kind30-1, 2026-10-30: a dozen flushed at once,
        // each answered with a 130 KB return]
        let stale = [
            payload::KIND_PEER_LOCATOR,
            payload::KIND_PEERING_RECORD,
            payload::KIND_BACKUP_REQUEST,
            payload::KIND_BACKUP_DEPOSIT,
        ];
        for (to, parked) in self.payload.pending.iter_mut() {
            if *to == peer {
                parked.retain(|p| !payload::unwrap(p).is_ok_and(|(k, _)| stale.contains(&k)));
            }
        }
        if let Ok(sl) = self.own_locator() {
            self.queue_to_peer(peer, payload::KIND_PEER_LOCATOR, &sl);
        }
        // **the peering record itself goes with every greeting**
        // [author, 2026-10-30]: a peer restored from its phrase holds no
        // record and takes nothing of kinds 26 to 29 from a party it holds
        // none with; the record, signed by the two of them, is what it
        // takes the sender as a peer by — the sender's own material having
        // come with the first message
        if let Some(rec) = self.peering_record_with(&peer) {
            self.queue_to_peer(peer, payload::KIND_PEERING_RECORD, &rec);
        }
        self.queue_to_peer(peer, payload::KIND_BACKUP_REQUEST, &[]);
        // the deposit on the direct path alone (design §6.3): where none
        // is held it waits for the contact that holds one
        let digest = self.peer_blob_digest();
        if held && self.deposited.get(&peer) != Some(&digest) {
            match self.export_for_peer() {
                Ok(blob) => {
                    tracing::info!(target: "peer", peer = %id8(&peer), bytes = blob.len(), "peer.deposit");
                    self.queue_to_peer(peer, payload::KIND_BACKUP_DEPOSIT, &blob);
                    self.deposited.insert(peer, digest);
                }
                Err(e) => {
                    tracing::info!(target: "peer", peer = %id8(&peer), why = %e, "peer.deposit.none");
                }
            }
        }
        Some(())
    }

    /// The peering record between this client and `peer`, from its own
    /// records or, where those are gone, from the horizon.
    pub(super) fn peering_record_with(&self, peer: &Keyhash) -> Option<Vec<u8>> {
        let me = self.public.keyhash;
        self.store
            .records
            .values()
            .find(|b| crate::horizon::peering_names(b, &me, peer))
            .cloned()
            .or_else(|| self.horizon.peering_record(&me, peer))
    }

    /// **A peering record a party sent of itself and this client**
    /// (`wire-format.md` §7.10.3, kind 30): taken from anybody, since it
    /// is what makes the sender a peer, and held where it names the two
    /// of them and verifies under their material — pending the sender's
    /// where that has not come, as the horizon holds any record.  What
    /// became of it, or why not.
    pub fn take_peering_record(&mut self, from: &Keyhash, bytes: &[u8]) -> Result<String, String> {
        let me = self.public.keyhash;
        if !crate::horizon::peering_names(bytes, &me, from) {
            return Err("not a peering record of the sender and this client".into());
        }
        let took = self.horizon.ingest(bytes, &self.known);
        tracing::info!(target: "peer", from = %id8(from), ?took, "peer.record");
        match took {
            crate::horizon::Took::Applied | crate::horizon::Took::Duplicate => {
                self.heard_peer(*from);
                Ok(format!("{}'s peering record is held", hex8(from)))
            }
            crate::horizon::Took::Pending => {
                Ok(format!("{}'s peering record waits on material", hex8(from)))
            }
            other => Err(format!("the peering record was refused: {other:?}")),
        }
    }

    /// A peer said something: its silence is over, and the next reopening
    /// is as far off as the first.
    pub(super) fn heard_peer(&mut self, peer: Keyhash) -> &mut Self {
        self.peer_silence.remove(&peer);
        self
    }

    pub(super) fn queue_to_peer(&mut self, peer: Keyhash, kind: u64, bytes: &[u8]) {
        match self.send_payload(peer, kind, bytes) {
            Ok(msgs) => self.outbox.extend(msgs),
            Err(e) => {
                tracing::info!(target: "peer", peer = %id8(&peer), kind = crate::diag::kind_name(kind), why = ?e, "peer.send.refused");
            }
        }
    }

    /// **Whether this client's archive holds an adoption of `node` under
    /// `patron`**: a record it signed, as one or the other.
    pub(super) fn adoption_between(&self, node: &Keyhash, patron: &Keyhash) -> bool {
        self.archive.records().any(|r| {
            r.tx_type == TYPE_ADOPTION
                && r.field_hash(1) == Some(*node)
                && r.field_hash(2) == Some(*patron)
        })
    }

    /// **Whether this key disavowed `node`**, by its horizon's view of the
    /// relationship.
    pub(super) fn disavowed(&self, node: &Keyhash) -> bool {
        let me = self.keyhash();
        self.horizon.table.bindings().iter().any(|b| {
            b.patron == me
                && b.node == *node
                && matches!(
                    b.end,
                    Some((_, _, rhtn_archive::topology::End::Disavowal(_)))
                )
        })
    }

    /// **Whether `node` sits under `patron` by this client's horizon**: an
    /// open binding, which is what a new patron knows of a move it was not
    /// a party to the adoption of.
    pub(super) fn bound_under(&self, node: &Keyhash, patron: &Keyhash) -> bool {
        self.horizon
            .table
            .bindings()
            .iter()
            .any(|b| b.node == *node && b.patron == *patron && b.end.is_none())
    }

    /// **Whether `a` and `b` are inside each other's horizon, by this
    /// client's view** (design §6.2, §15.1): within two adoption or
    /// sibling edges, the walk the horizon is drawn by, and mutual for
    /// that reason.  **A transfer is strictly in-horizon** [author,
    /// 2026-11-28], so every pair of its three parties must pass, and each
    /// party checks with what it holds; nobody else checks it.
    pub(super) fn within_horizon(&self, a: &Keyhash, b: &Keyhash) -> bool {
        self.horizon.table.distance(a, b, 2).is_some()
    }

    /// Every pair of a move's three parties inside each other's horizon.
    pub(super) fn move_in_horizon(
        &self,
        node: &Keyhash,
        former: &Keyhash,
        new_patron: &Keyhash,
    ) -> bool {
        self.within_horizon(node, former)
            && self.within_horizon(node, new_patron)
            && self.within_horizon(former, new_patron)
    }

    pub(super) fn hold_transfer(&mut self, t: crate::store::Transfer) {
        self.changed.insert(rhtn_model::Noun::Lines);
        self.store.transfers.insert(t.id(), t);
    }

    /// **A patron's person proposes a transfer** (design §6.2.3;
    /// `wire-format.md` §7.10.4) [author, 2026-11-28]: either patron
    /// proposes, the other agrees, and the node's person is then offered
    /// the adoption under the new patron, to sign or not.
    ///
    /// **Which patron this client is follows from what it holds.** Where
    /// `node` is a subordinate of this key, this is the former patron
    /// releasing it to `other`: the statement is signed here, by this
    /// person's act, and goes to the new patron's person to agree to.
    /// Otherwise this is the new patron asking `other`, the node's patron
    /// by this client's horizon, to release it; that patron's person
    /// agrees or not.
    ///
    /// **Refused where the move is not inside the horizon** of all three
    /// by this client's view, where the parties are not distinct (§4.1),
    /// where the node is not this key's to release and not bound under
    /// `other`, and where this key disavowed it.
    pub fn propose_transfer(&mut self, node: Keyhash, other: Keyhash) -> Result<Vec<Msg>, Abort> {
        use rhtn_codec::encode::{emit_bstr, emit_map_head, emit_uint};
        let me = self.keyhash();
        if node == me || other == me || node == other {
            return Err(Abort::PatronRefused(
                "a transfer's node, former patron and new patron are three parties (wire-format.md §4.1)"
                    .into(),
            ));
        }
        let releasing = self.adoption_between(&node, &me);
        let (former, new_patron) = if releasing { (me, other) } else { (other, me) };
        if releasing && self.disavowed(&node) {
            return Err(Abort::PatronRefused(format!(
                "this key disavowed {}, and vouches for no move of it",
                hex8(&node)
            )));
        }
        if !releasing && !self.bound_under(&node, &former) {
            return Err(Abort::NoRelationship(former));
        }
        if !self.move_in_horizon(&node, &former, &new_patron) {
            return Err(Abort::PatronRefused(format!(
                "moving {} from {} to {} is not inside the horizon, and a transfer moves only inside it (design §6.2)",
                hex8(&node),
                hex8(&former),
                hex8(&new_patron)
            )));
        }
        let msgs = if releasing {
            let block = rhtn_archive::tx::transfer_block(self.signer()?, &node, &new_patron);
            let grant = transfer_grant(&node, &me, &block);
            self.send_payload(new_patron, payload::KIND_TRANSFER_GRANT, &grant)
                .map_err(|e| Abort::Payload(e.to_string()))?
        } else {
            let mut req = Vec::new();
            emit_map_head(&mut req, 1);
            emit_uint(&mut req, 1);
            emit_bstr(&mut req, &node);
            let msgs = self
                .send_payload(former, payload::KIND_TRANSFER_REQUEST, &req)
                .map_err(|e| Abort::Payload(e.to_string()))?;
            self.hold_transfer(crate::store::Transfer {
                node,
                former,
                new_patron,
                block: None,
                stage: crate::store::Stage::Requested,
            });
            msgs
        };
        tracing::info!(target: "transfer", node = %id8(&node), former = %id8(&former), new_patron = %id8(&new_patron), releasing, "transfer.proposed");
        Ok(msgs)
    }

    /// **The transfers waiting on this client's person**: a new patron
    /// asking this key to release a node, a former patron offering one to
    /// this key, and an adoption offered to this key under a new patron.
    #[must_use]
    pub fn transfers_awaiting(&self) -> Vec<crate::store::Transfer> {
        use crate::store::Stage;
        self.store
            .transfers
            .values()
            .filter(|t| {
                matches!(
                    t.stage,
                    Stage::ReleaseAsked | Stage::TakeOffered | Stage::MoveOffered
                )
            })
            .cloned()
            .collect()
    }

    /// **The person's answer to a transfer waiting on them**, by
    /// [`crate::store::Transfer::id`]. A refusal drops it and tells
    /// nobody, as a patron that will not vouch answers nothing
    /// (`wire-format.md` §7.10.4); an agreement takes the move one party
    /// on.
    pub fn answer_transfer(&mut self, id: &Keyhash, agree: bool) -> Result<Vec<Msg>, Abort> {
        use crate::store::Stage;
        let t = self
            .store
            .transfers
            .get(id)
            .cloned()
            .ok_or_else(|| Abort::PatronRefused("no such transfer is waiting".into()))?;
        if !matches!(
            t.stage,
            Stage::ReleaseAsked | Stage::TakeOffered | Stage::MoveOffered
        ) {
            return Err(Abort::PatronRefused(
                "that transfer is not waiting on this person".into(),
            ));
        }
        self.changed.insert(rhtn_model::Noun::Lines);
        if !agree {
            self.store.transfers.remove(id);
            tracing::info!(target: "transfer", node = %id8(&t.node), "transfer.declined");
            return Ok(Vec::new());
        }
        // what was true when it arrived is checked again, a horizon
        // having moved since
        if !self.move_in_horizon(&t.node, &t.former, &t.new_patron) {
            self.store.transfers.remove(id);
            return Err(Abort::PatronRefused(
                "the move is no longer inside the horizon".into(),
            ));
        }
        let msgs = match t.stage {
            // the former patron agrees: its statement, to the new patron
            Stage::ReleaseAsked => {
                if self.disavowed(&t.node) || !self.adoption_between(&t.node, &t.former) {
                    self.store.transfers.remove(id);
                    return Err(Abort::PatronRefused(format!(
                        "{} is no longer this key's to release",
                        hex8(&t.node)
                    )));
                }
                let block =
                    rhtn_archive::tx::transfer_block(self.signer()?, &t.node, &t.new_patron);
                let grant = transfer_grant(&t.node, &t.former, &block);
                self.store.transfers.remove(id);
                self.send_payload(t.new_patron, payload::KIND_TRANSFER_GRANT, &grant)
            }
            // the new patron agrees: the adoption, offered to the node
            Stage::TakeOffered => {
                let block = t.block.clone().ok_or_else(|| {
                    Abort::PatronRefused("the former patron's statement is not held".into())
                })?;
                let msgs = self.offer_to_node(&t.node, &t.former, &block);
                self.hold_transfer(crate::store::Transfer {
                    stage: Stage::Offered,
                    ..t.clone()
                });
                msgs
            }
            // the node's person signs: what the new patron needs to
            // build the body, which is checked here before it is signed
            Stage::MoveOffered => {
                let ask = self.acceptance()?;
                let msgs = self.send_payload(t.new_patron, payload::KIND_TRANSFER_ACCEPT, &ask);
                self.hold_transfer(crate::store::Transfer {
                    stage: Stage::Accepted,
                    ..t.clone()
                });
                msgs
            }
            _ => unreachable!("matched above"),
        }
        .map_err(|e| Abort::Payload(e.to_string()))?;
        tracing::info!(target: "transfer", node = %id8(&t.node), stage = ?t.stage, "transfer.agreed");
        Ok(msgs)
    }

    /// The offer of an adoption to `node` on `former`'s statement (kind 33).
    pub(super) fn offer_to_node(
        &mut self,
        node: &Keyhash,
        former: &Keyhash,
        block: &[u8],
    ) -> Result<Vec<Msg>, PayloadError> {
        use rhtn_codec::encode::{emit_map_head, emit_uint};
        let mut offer = Vec::new();
        emit_map_head(&mut offer, 1);
        emit_uint(&mut offer, 1);
        offer.extend_from_slice(&transfer_map(former, block));
        self.send_payload(*node, payload::KIND_TRANSFER_OFFER, &offer)
    }

    /// The node's acceptance (kind 34): a series this key has never
    /// occupied and its back-pointers, the two things the new patron
    /// cannot work out for itself.
    pub(super) fn acceptance(&self) -> Result<Vec<u8>, Abort> {
        use rhtn_codec::encode::{emit_array_head, emit_bstr, emit_map_head, emit_uint};
        let candidates: Vec<u32> = (0..16).map(|_| u32::from_le_bytes(self.random())).collect();
        let series = crate::rotation::fresh_series(&self.archive, candidates).ok_or_else(|| {
            Abort::PatronRefused("no series this key has never occupied came up".into())
        })?;
        let back = self.archive.next_back_pointers();
        let mut ask = Vec::new();
        emit_map_head(&mut ask, 2);
        emit_uint(&mut ask, 1);
        emit_uint(&mut ask, u64::from(series));
        emit_uint(&mut ask, 2);
        emit_array_head(&mut ask, back.len());
        for t in &back {
            emit_bstr(&mut ask, t);
        }
        Ok(ask)
    }

    /// The move this key accepted under `new_patron`: the former patron
    /// and the statement the body's field 9 must carry.
    pub(super) fn accepted_move(&self, new_patron: &Keyhash) -> Option<(Keyhash, Vec<u8>)> {
        let me = self.keyhash();
        let t = self
            .store
            .transfers
            .get(&crate::store::Transfer::id_of(&me, new_patron))?;
        (t.stage == crate::store::Stage::Accepted && t.node == me)
            .then(|| Some((t.former, t.block.clone()?)))
            .flatten()
    }

    /// **As the former patron: a new patron asks for a node of mine**
    /// (kind 31). Held for this person to agree to or not where the node
    /// is this key's subordinate, not disavowed, and the move is inside
    /// the horizon by this client's view; **nothing is answered
    /// otherwise**, and a requester hearing nothing knows only that, as a
    /// backup request does (§7.10.3).
    pub(super) fn take_transfer_request(&mut self, from: Keyhash, inner: &[u8]) -> String {
        use rhtn_codec::cbor::{Item, map_get, parse_all};
        let me = self.keyhash();
        let node: Option<Keyhash> = match &parse_all(inner) {
            Ok(Item::Map(m)) if m.len() == 1 => match map_get(m, 1) {
                Some(Item::Bytes(r)) => inner[r.clone()].try_into().ok(),
                _ => None,
            },
            _ => None,
        };
        let Some(node) = node else {
            return format!("{}'s transfer request does not decode", hex8(&from));
        };
        if node == me || node == from {
            return format!(
                "{} asked for itself or this key, which no transfer moves",
                hex8(&from)
            );
        }
        if !self.adoption_between(&node, &me) {
            tracing::info!(target: "transfer", from = %id8(&from), "transfer.refused.not_ours");
            return format!(
                "{} asked for {}, whom this key never adopted",
                hex8(&from),
                hex8(&node)
            );
        }
        if self.disavowed(&node) {
            tracing::info!(target: "transfer", from = %id8(&from), "transfer.refused.disavowed");
            return format!(
                "{} asked for {}, whom this key disavowed",
                hex8(&from),
                hex8(&node)
            );
        }
        if !self.move_in_horizon(&node, &me, &from) {
            tracing::info!(target: "transfer", from = %id8(&from), node = %id8(&node), "transfer.refused.outside");
            return format!(
                "{} asked for {}, and the move is outside the horizon",
                hex8(&from),
                hex8(&node)
            );
        }
        self.hold_transfer(crate::store::Transfer {
            node,
            former: me,
            new_patron: from,
            block: None,
            stage: crate::store::Stage::ReleaseAsked,
        });
        tracing::info!(target: "transfer", node = %id8(&node), new_patron = %id8(&from), "transfer.release.asked");
        format!("{} asks for {}", hex8(&from), hex8(&node))
    }

    /// **As the new patron: a former patron's statement** (kind 32). Where
    /// this key's person asked for it, the adoption is offered to the node
    /// at once; where the former patron's person proposed it, it waits for
    /// this person to agree. Held where the statement verifies over the
    /// node, the sender and this key, the node is bound under the sender
    /// by this horizon and the move is inside it; dropped otherwise.
    pub(super) fn take_transfer_grant(&mut self, from: Keyhash, inner: &[u8]) -> String {
        use crate::store::Stage;
        use rhtn_codec::cbor::{Item, map_get, parse_all, value_slice, value_slice_at};
        let me = self.keyhash();
        let read = || -> Option<(Keyhash, Keyhash, Vec<u8>)> {
            let item = parse_all(inner).ok()?;
            let Item::Map(m) = &item else {
                return None;
            };
            let node: Keyhash = match map_get(m, 1)? {
                Item::Bytes(r) => inner[r.clone()].try_into().ok()?,
                _ => return None,
            };
            let Item::Map(t) = map_get(m, 2)? else {
                return None;
            };
            let former: Keyhash = match map_get(t, 1)? {
                Item::Bytes(r) => inner[r.clone()].try_into().ok()?,
                _ => return None,
            };
            let at = value_slice(inner, 2)?.start;
            let block = inner[value_slice_at(inner, at, 2)?].to_vec();
            Some((node, former, block))
        };
        let Some((node, former, block)) = read() else {
            return format!("{}'s transfer statement does not decode", hex8(&from));
        };
        if former != from || node == me || node == from {
            return format!(
                "{} sent a transfer statement that is not its own release of another party",
                hex8(&from)
            );
        }
        if let Err(e) = verify::transfer_statement(&self.known, &node, &from, &me, &block) {
            return format!("{}'s transfer statement was refused: {e:?}", hex8(&from));
        }
        if !self.bound_under(&node, &from) || !self.move_in_horizon(&node, &from, &me) {
            tracing::info!(target: "transfer", node = %id8(&node), former = %id8(&from), "transfer.refused.outside");
            return format!(
                "{} released {}, and the move is not one inside this key's horizon",
                hex8(&from),
                hex8(&node)
            );
        }
        let id = crate::store::Transfer::id_of(&node, &me);
        let asked = self
            .store
            .transfers
            .get(&id)
            .is_some_and(|t| t.stage == Stage::Requested && t.former == from);
        if asked
            && let Err(e) = self
                .offer_to_node(&node, &from, &block)
                .map(|msgs| self.outbox.extend(msgs))
        {
            return format!("the adoption was not offered to {}: {e}", hex8(&node));
        }
        self.hold_transfer(crate::store::Transfer {
            node,
            former,
            new_patron: me,
            block: Some(block),
            stage: if asked {
                Stage::Offered
            } else {
                Stage::TakeOffered
            },
        });
        tracing::info!(target: "transfer", node = %id8(&node), former = %id8(&from), asked, "transfer.release.held");
        if asked {
            format!(
                "{} released {}, who is offered the adoption",
                hex8(&from),
                hex8(&node)
            )
        } else {
            format!("{} offers {}", hex8(&from), hex8(&node))
        }
    }

    /// **As the node: an adoption offered under the sender** (kind 33),
    /// held for this person to sign or not where the statement verifies
    /// over this key, its former patron and the sender, this key was
    /// adopted by that former patron, and the move is inside the horizon
    /// by this client's view.
    pub(super) fn take_transfer_offer(&mut self, from: Keyhash, inner: &[u8]) -> String {
        use rhtn_codec::cbor::{Item, map_get, parse_all, value_slice, value_slice_at};
        let me = self.keyhash();
        let read = || -> Option<(Keyhash, Vec<u8>)> {
            let item = parse_all(inner).ok()?;
            let Item::Map(m) = &item else {
                return None;
            };
            let Item::Map(t) = map_get(m, 1)? else {
                return None;
            };
            let former: Keyhash = match map_get(t, 1)? {
                Item::Bytes(r) => inner[r.clone()].try_into().ok()?,
                _ => return None,
            };
            let at = value_slice(inner, 1)?.start;
            let block = inner[value_slice_at(inner, at, 2)?].to_vec();
            Some((former, block))
        };
        let Some((former, block)) = read() else {
            return format!("{}'s adoption offer does not decode", hex8(&from));
        };
        if former == me || former == from {
            return format!(
                "{} offered a move from itself or from this key",
                hex8(&from)
            );
        }
        if let Err(e) = verify::transfer_statement(&self.known, &me, &former, &from, &block) {
            return format!("{}'s adoption offer was refused: {e:?}", hex8(&from));
        }
        if !self.adoption_between(&me, &former) {
            return format!(
                "{} offered a move from {}, who never adopted this key",
                hex8(&from),
                hex8(&former)
            );
        }
        if !self.move_in_horizon(&me, &former, &from) {
            tracing::info!(target: "transfer", new_patron = %id8(&from), former = %id8(&former), "transfer.refused.outside");
            return format!(
                "{} offered a move from {}, and the move is not inside this key's horizon",
                hex8(&from),
                hex8(&former)
            );
        }
        self.hold_transfer(crate::store::Transfer {
            node: me,
            former,
            new_patron: from,
            block: Some(block),
            stage: crate::store::Stage::MoveOffered,
        });
        tracing::info!(target: "transfer", new_patron = %id8(&from), former = %id8(&former), "transfer.move.offered");
        format!(
            "{} offers an adoption on {}'s release",
            hex8(&from),
            hex8(&former)
        )
    }

    /// **As the new patron: the node signed the offer** (kind 34). The body
    /// is built here, in a slot of this key's own, with field 9 the
    /// statement both patrons agreed to, signed without asking anyone
    /// again — this person agreed when the move was offered — and sent
    /// with its entries.
    pub(super) fn take_transfer_accept(&mut self, from: Keyhash, inner: &[u8]) -> String {
        use rhtn_codec::cbor::{Item, as_uint, map_get, parse_all};
        use rhtn_codec::encode::{emit_array_head, emit_bstr, emit_map_head, emit_uint};
        let me = self.keyhash();
        let read = || -> Option<(u32, Vec<Txid>)> {
            let item = parse_all(inner).ok()?;
            let Item::Map(m) = &item else {
                return None;
            };
            let series = u32::try_from(as_uint(map_get(m, 1)?)?).ok()?;
            let Item::Array(bs) = map_get(m, 2)? else {
                return None;
            };
            let back = bs
                .iter()
                .map(|it| match it {
                    Item::Bytes(r) => <Txid>::try_from(&inner[r.clone()]).ok(),
                    _ => None,
                })
                .collect::<Option<Vec<Txid>>>()?;
            Some((series, back))
        };
        let Some((series, back)) = read() else {
            return format!("{}'s acceptance does not decode", hex8(&from));
        };
        let held = self
            .store
            .transfers
            .get(&crate::store::Transfer::id_of(&from, &me))
            .filter(|t| t.stage == crate::store::Stage::Offered)
            .and_then(|t| Some((t.former, t.block.clone()?)));
        let Some((former, block)) = held else {
            return format!(
                "{} accepted an adoption this key did not offer it",
                hex8(&from)
            );
        };
        if !self.move_in_horizon(&from, &former, &me) {
            return format!(
                "{} accepted, and the move is no longer inside the horizon",
                hex8(&from)
            );
        }
        // into the subnet the node is moving within: the one its place
        // under the former patron names, where this key holds a position
        let subnet = self
            .horizon
            .locators_of(&from)
            .iter()
            .filter_map(|l| l.subnet)
            .find(|s| self.position_in(s).is_some())
            .or_else(|| self.subnet());
        let body = match self.propose_adoption_in(
            subnet,
            from,
            &back,
            Adopting {
                evidence: Evidence::Transfer { former, block },
                series,
                presented_head: None,
                key_material: None,
                carrying: None,
            },
        ) {
            Ok(b) => b,
            Err(e) => return format!("no adoption of {} was built: {e:?}", hex8(&from)),
        };
        let entries = match self.sign_body(&body) {
            Ok(e) => e,
            Err(e) => return format!("the adoption of {} was not signed: {e:?}", hex8(&from)),
        };
        let mut reply = Vec::new();
        emit_map_head(&mut reply, 2);
        emit_uint(&mut reply, 1);
        emit_bstr(&mut reply, &body);
        emit_uint(&mut reply, 2);
        emit_array_head(&mut reply, 2);
        reply.extend_from_slice(&entries);
        match self.send_payload(from, payload::KIND_TRANSFER_BODY, &reply) {
            Ok(msgs) => self.outbox.extend(msgs),
            Err(e) => return format!("the adoption of {} was not sent: {e}", hex8(&from)),
        }
        tracing::info!(target: "transfer", node = %id8(&from), former = %id8(&former), "transfer.adoption.signed");
        format!("adopting {} on {}'s release", hex8(&from), hex8(&former))
    }

    /// **As the node: sign the body the new patron built, and finish it**
    /// (kind 35): reviewed as every adoption body is
    /// ([`Client::review_and_sign_adoption`], which takes field 9 only for
    /// the move this person signed the offer of), the envelope assembled
    /// from both signers' entries, kept, and sent back (kind 36).
    pub(super) fn take_transfer_body(&mut self, from: Keyhash, inner: &[u8]) -> String {
        use rhtn_codec::cbor::{Item, map_get, parse_all, value_slice};
        let me = self.keyhash();
        let read = || -> Option<(Vec<u8>, Vec<u8>)> {
            let item = parse_all(inner).ok()?;
            let Item::Map(m) = &item else {
                return None;
            };
            let Item::Bytes(r) = map_get(m, 1)? else {
                return None;
            };
            let body = inner[r.clone()].to_vec();
            let Item::Array(a) = map_get(m, 2)? else {
                return None;
            };
            if a.len() != 2 {
                return None;
            }
            // the two entries without the array's own head, as an envelope
            // carries them (`wire-format.md` §3.5)
            let r2 = value_slice(inner, 2)?;
            Some((body, inner[r2.start + 1..r2.end].to_vec()))
        };
        let Some((body, theirs)) = read() else {
            return format!("{}'s adoption body does not decode", hex8(&from));
        };
        let Some((former, _)) = self.accepted_move(&from) else {
            return format!(
                "{} sent an adoption body and this person accepted no move under it",
                hex8(&from)
            );
        };
        let mine = match self.review_and_sign_adoption(&body) {
            Ok(e) => e,
            Err(e) => return format!("{}'s adoption body was refused: {e:?}", hex8(&from)),
        };
        let env = rhtn_archive::tx::envelope_from_entries(
            TYPE_ADOPTION,
            &body,
            &[(me, mine), (from, theirs)],
        );
        match Record::parse(&env) {
            Ok(rec) if rec.field_hash(2) == Some(from) => {}
            _ => return format!("{}'s adoption body names another patron", hex8(&from)),
        }
        if let Err(e) = self.take_adoption(&env) {
            return format!("the adoption under {} was not kept: {e:?}", hex8(&from));
        }
        self.store
            .transfers
            .remove(&crate::store::Transfer::id_of(&me, &from));
        match self.send_payload(from, payload::KIND_TRANSFER_RECORD, &env) {
            Ok(msgs) => self.outbox.extend(msgs),
            Err(e) => {
                tracing::warn!(target: "transfer", patron = %id8(&from), ?e, "transfer.record.unsent")
            }
        }
        tracing::info!(target: "transfer", patron = %id8(&from), former = %id8(&former), "transfer.adopted");
        format!(
            "adopted under {} on {}'s release",
            hex8(&from),
            hex8(&former)
        )
    }

    /// **As the new patron: keep the record of an adoption this key
    /// signed** (kind 36): an adoption of the sender under this key on a
    /// transfer this key offered, whose signatures
    /// [`Client::take_adoption`] checks.
    pub(super) fn take_transfer_record(&mut self, from: Keyhash, inner: &[u8]) -> String {
        let me = self.keyhash();
        let rec = match Record::parse(inner) {
            Ok(r) => r,
            Err(e) => return format!("{}'s transfer record does not read: {e}", hex8(&from)),
        };
        let carries_statement =
            rhtn_codec::cbor::value_slice(&rec.bytes[rec.body.clone()], 9).is_some();
        let id = crate::store::Transfer::id_of(&from, &me);
        let offered = self
            .store
            .transfers
            .get(&id)
            .is_some_and(|t| t.stage == crate::store::Stage::Offered);
        if rec.tx_type != TYPE_ADOPTION
            || rec.field_hash(1) != Some(from)
            || rec.field_hash(2) != Some(me)
            || !carries_statement
            || !offered
        {
            return format!(
                "{} sent a record that is not the transfer adoption this key offered it",
                hex8(&from)
            );
        }
        match self.take_adoption(inner) {
            Ok(_) => {
                self.store.transfers.remove(&id);
                tracing::info!(target: "transfer", node = %id8(&from), "transfer.recorded");
                format!("{} is adopted here", hex8(&from))
            }
            Err(e) => format!("{}'s adoption here was not kept: {e:?}", hex8(&from)),
        }
    }

    /// Whether this client operates an infrastructure node of its own for
    /// `subnet` (either an `EndpointRecord` on this key's line in `subnet`, or
    /// a remembered non-unassigned operator instance serving `subnet`).
    fn operates_node_for(&self, subnet: &Txid) -> bool {
        let me = self.keyhash();
        if self
            .line_in(Some(*subnet))
            .ok()
            .is_some_and(|series| self.horizon.infra_on(&me, series))
        {
            return true;
        }
        let hex_subnet: String = subnet.iter().map(|b| format!("{b:02x}")).collect();
        self.store.operator_instances.values().any(|i| {
            !i.unassigned
                && !i.at.is_empty()
                && i.subnet
                    .as_deref()
                    .is_some_and(|s| s.eq_ignore_ascii_case(&hex_subnet))
        })
    }

    /// **Automatic point-to-point push from a nodeless patron to every active
    /// subordinate after a transfer or re-adoption under a new patron**
    /// (`wire-format.md` §7.10.4, kind 37) [bench, 2026-11-30]:
    ///
    /// When a nodeless patron moves under a different grandpatron than the one
    /// active when its subordinates were adopted, those subordinates are not
    /// physically present over Bluetooth and hold only the old grandpatron's
    /// `KeyMaterial`. Pushing `GrandpatronNotice` (`{ 1: Envelope, 2:
    /// KeyMaterial, ? 3: NetworkPoint }`) over the normal sealed end-to-end
    /// payload path delivers the new grandpatron's verified key material (and,
    /// where known, its node address) to every active subordinate — whether
    /// over a direct path or queued at the subordinate's serving node.
    fn notify_subordinates_of_grandpatron(&mut self, patron: Keyhash, subnet: Txid, env: &[u8]) {
        use rhtn_codec::cbor::value_slice;
        use rhtn_codec::encode::{emit_map_head, emit_uint};

        let me = self.keyhash();
        if patron == me || self.operates_node_for(&subnet) {
            return;
        }
        let Some(material) = self
            .known
            .iter()
            .find(|k| k.keyhash == patron)
            .map(Identity::key_material)
        else {
            return;
        };
        let is_transfer = Record::parse(env)
            .ok()
            .is_some_and(|r| value_slice(&r.bytes[r.body.clone()], 9).is_some());

        let ended: std::collections::BTreeSet<Txid> = self
            .horizon
            .table
            .bindings()
            .iter()
            .filter(|b| !b.open())
            .map(|b| b.adoption)
            .collect();

        let mut subs: std::collections::BTreeSet<Keyhash> = std::collections::BTreeSet::new();
        for rec in self.archive.records() {
            if rec.tx_type != TYPE_ADOPTION
                || rec.field_hash(2) != Some(me)
                || ended.contains(&rec.txid)
            {
                continue;
            }
            let Some(sub) = rec.field_hash(1) else {
                continue;
            };
            if sub == me || sub == patron {
                continue;
            }
            let Some(loc) = rec.locator() else {
                continue;
            };
            let sub_subnet = loc.subnet.unwrap_or(rec.txid);
            if sub_subnet == subnet || (is_transfer && !self.operates_node_for(&sub_subnet)) {
                subs.insert(sub);
            }
        }
        if subs.is_empty() {
            return;
        }

        // Optional zone-free NetworkPoint where `patron`'s node answers, from
        // this client's own agreement or from `patron`'s published endpoint
        // records in the horizon.
        let point = self
            .payload
            .agreed
            .get(&patron)
            .and_then(|addrs| addrs.iter().find_map(|a| point_bytes(a)))
            .or_else(|| {
                self.horizon
                    .endpoints_of(&patron)
                    .iter()
                    .find_map(|ep| bare_point_from_endpoint(ep))
            });

        let mut body = Vec::new();
        emit_map_head(&mut body, 2 + usize::from(point.is_some()));
        emit_uint(&mut body, 1);
        body.extend_from_slice(env);
        emit_uint(&mut body, 2);
        body.extend_from_slice(&material);
        if let Some(ref pt) = point {
            emit_uint(&mut body, 3);
            body.extend_from_slice(pt);
        }

        for sub in subs {
            match self.send_payload(sub, payload::KIND_GRANDPATRON_NOTICE, &body) {
                Ok(msgs) => {
                    self.outbox.extend(msgs);
                    tracing::info!(
                        target: "transfer",
                        sub = %id8(&sub),
                        grandpatron = %id8(&patron),
                        has_point = point.is_some(),
                        "transfer.grandpatron.pushed"
                    );
                }
                Err(e) => {
                    tracing::warn!(
                        target: "transfer",
                        sub = %id8(&sub),
                        grandpatron = %id8(&patron),
                        ?e,
                        "transfer.grandpatron.unsent"
                    );
                }
            }
        }
    }

    /// **As a subordinate: take a `GrandpatronNotice` (kind 37) pushed by an
    /// active patron** (`wire-format.md` §7.10.4) [bench, 2026-11-30]:
    ///
    /// Strictly verifies that `from` is an active patron of this identity,
    /// that both hybrid signatures on the carried adoption verify under
    /// `from`'s pinned key and the carried `KeyMaterial`, and that the
    /// adoption either places `from` in a subnet where `from` is this
    /// identity's patron or carries a `Transfer` block (field 9). Pins the
    /// new grandpatron's `KeyMaterial` into `payload.carried` + `known` (and
    /// marks `Contacts` so transport pins refresh), and where a `NetworkPoint`
    /// rides in field 3, holds it as an unproved relocation on that subnet.
    pub(super) fn take_grandpatron_notice(&mut self, from: Keyhash, inner: &[u8]) -> String {
        use rhtn_codec::cbor::{Item, parse_all, value_slice};

        let me = self.keyhash();
        struct Notice {
            adoption: Vec<u8>,
            material: Vec<u8>,
            point: Option<Vec<u8>>,
        }
        let read = || -> Option<Notice> {
            let item = parse_all(inner).ok()?;
            let Item::Map(m) = &item else {
                return None;
            };
            if m.len() != 2 && m.len() != 3 {
                return None;
            }
            for (k, _) in m {
                let key = rhtn_codec::cbor::as_uint(k)?;
                if !(1..=3).contains(&key) {
                    return None;
                }
            }
            let r1 = value_slice(inner, 1)?;
            let r2 = value_slice(inner, 2)?;
            let point = match value_slice(inner, 3) {
                Some(r3) => {
                    let b = inner[r3].to_vec();
                    rhtn_codec::schema::unsigned_network_point(&b).ok()?;
                    Some(b)
                }
                None if m.len() == 2 => None,
                None => return None,
            };
            Some(Notice {
                adoption: inner[r1].to_vec(),
                material: inner[r2].to_vec(),
                point,
            })
        };
        let Some(Notice {
            adoption,
            material,
            point,
        }) = read()
        else {
            return format!("{}'s grandpatron notice does not decode", hex8(&from));
        };

        let rels: Vec<_> = crate::rotation::relationships(&self.archive)
            .into_iter()
            .filter(|r| r.patron == from)
            .collect();
        if rels.is_empty() {
            return format!(
                "{} sent a grandpatron notice and is not a patron of this key",
                hex8(&from)
            );
        }

        let Some(new_gp) = Identity::from_key_material(&material) else {
            return format!(
                "{}'s grandpatron notice carries malformed key material",
                hex8(&from)
            );
        };
        if new_gp.keyhash == me {
            return format!("{} named this identity as its own grandpatron", hex8(&from));
        }
        let rec = match Record::parse(&adoption) {
            Ok(r) => r,
            Err(e) => {
                return format!(
                    "{}'s grandpatron notice adoption does not parse: {e}",
                    hex8(&from)
                );
            }
        };
        if rec.tx_type != TYPE_ADOPTION
            || rec.field_hash(1) != Some(from)
            || rec.field_hash(2) != Some(new_gp.keyhash)
        {
            return format!(
                "{}'s grandpatron notice adoption does not name the sender and carried key",
                hex8(&from)
            );
        }
        let Some(at_loc) = rec.locator() else {
            return format!(
                "{}'s grandpatron notice adoption carries no locator",
                hex8(&from)
            );
        };
        let ad_subnet = at_loc.subnet.unwrap_or(rec.txid);
        let carries_transfer = value_slice(&rec.bytes[rec.body.clone()], 9).is_some();

        let target_subnet = rels
            .iter()
            .map(|r| r.position.subnet.unwrap_or(r.chain.adoption.txid))
            .find(|s| *s == ad_subnet)
            .or_else(|| {
                carries_transfer.then(|| {
                    rels[0]
                        .position
                        .subnet
                        .unwrap_or(rels[0].chain.adoption.txid)
                })
            });
        let Some(target_subnet) = target_subnet else {
            return format!("{}'s grandpatron notice is for another subnet", hex8(&from));
        };

        if !self.known.iter().any(|k| k.keyhash == from) {
            return format!("{} is not pinned", hex8(&from));
        }
        // Include `self.known` beside `new_gp` so a transfer adoption's
        // field-9 `Transfer` block verifies under the former grandpatron's
        // key already held here [bench, 2026-11-30].
        let mut keys = self.known.clone();
        if !keys.iter().any(|k| k.keyhash == new_gp.keyhash) {
            keys.push(new_gp.clone());
        }
        if let Err(e) = verify::envelope(&keys[..], &adoption) {
            return format!(
                "{}'s grandpatron notice adoption failed signature verification: {e}",
                hex8(&from)
            );
        }

        let gp_keyhash = new_gp.keyhash;
        self.payload
            .carried
            .insert(gp_keyhash, new_gp.key_material());
        if !self.known.iter().any(|k| k.keyhash == gp_keyhash) {
            self.known.push(new_gp);
        }
        self.changed.insert(rhtn_model::Noun::Contacts);

        let mut offered = false;
        if let Some(pt) = point
            && let Some(at) = point_address(&pt)
        {
            offered = self.offer_relocation(gp_keyhash, at, Some(target_subnet), None);
        }
        tracing::info!(
            target: "transfer",
            patron = %id8(&from),
            grandpatron = %id8(&gp_keyhash),
            offered,
            "transfer.grandpatron.taken"
        );
        format!(
            "{} moved under grandpatron {}",
            hex8(&from),
            hex8(&gp_keyhash)
        )
    }

    /// Open a backup and **scan it before any of it lands**
    /// (design §13.7.1: import is where over-retention leaks). What the
    /// scan discarded is returned beside the contents rather than
    /// swallowed: a person restoring is entitled to know their backup held
    /// material their own commitment had run out on.
    ///
    /// **Nothing is merged here.** This opens and scans; what a client
    /// does with contents that would replace an intact identity is its
    /// own decision and not this function's to make quietly.
    pub fn import(
        &self,
        blob: &[u8],
    ) -> Result<(backup::Contents, backup::Discarded), backup::Failure> {
        let root = self
            .signer()
            .map_err(|_| backup::Failure::NoKey)?
            .identity_root();
        let mut contents = backup::import(blob, root)?;
        let discarded = contents.scan(self.now_s(), self.cfg.subject.retention_seconds);
        Ok((contents, discarded))
    }

    /// Leave `patron` (`wire-format.md` §4.2).
    ///
    /// **Nothing to propose and nobody to ask.** §4.2 has the old patron
    /// not sign, and design §6.2 forbids a party with authority over
    /// another from gating an action whose sole effect is to end that
    /// authority — so this mints, signs, appends and posts in one step.
    /// There is no countersignature to wait for and no refusal that can
    /// come back; that is what makes exit a right rather than a request.
    ///
    /// The sequence is the relationship's current series at the next
    /// counter, which §4.2 requires and §2.3 scopes to that series alone.
    /// Afterwards this client holds no position in the subnet it left, and
    /// the envelope is in the outbox for its serving node to flood.
    pub fn depart(&mut self, patron: Keyhash, reason: Option<u64>) -> Result<Txid, Abort> {
        self.changed.insert(rhtn_model::Noun::Lines);
        self.changed.insert(rhtn_model::Noun::Subnets);
        let me = self.keyhash();
        let rel = crate::rotation::relationships(&self.archive)
            .into_iter()
            .find(|r| r.patron == patron)
            .ok_or(Abort::NoRelationship(patron))?;
        // **the archive shows every relationship this key ever had**, and
        // one it has already left is not one it can leave again — a second
        // departure would advance the counter over a binding that closed.
        // The position is where that is known: one address, one patron,
        // so the address the adoption gave answers it — by address and
        // not by subnet, because a root's first adoption names none
        // (design §13.8) and the position held fills it in
        let held = self
            .positions
            .values()
            .find(|p| {
                p.anchor == rel.position.anchor
                    && p.path == rel.position.path
                    && p.nibbles == rel.position.nibbles
            })
            .ok_or(Abort::NoRelationship(patron))?;
        let counter = held
            .seqno
            .counter
            .checked_add(1)
            .ok_or(Abort::CounterExhausted)?;
        let back = self.archive.next_back_pointers();
        let body = departure_body(
            &back,
            &me,
            &patron,
            Seqno {
                series: rel.series(),
                counter,
            },
            self.now_s(),
            reason,
        );
        let env = envelope(TYPE_DEPARTURE, &body, &[self.signer()?]);
        let rec = Record::parse(&env).map_err(Abort::Record)?;
        let t = rec.txid;
        self.archive.append(rec).map_err(Abort::Record)?;
        self.store.records.insert(t, env.clone());
        self.adopt_own_positions();
        self.outbox.push(Msg::Record(env));
        Ok(t)
    }

    /// What this client has made and not yet handed up, taken away.
    /// What the courier is owed: everything the outbox holds **except**
    /// the counterparty's carriages, which no node carries.
    pub fn outbox(&mut self) -> Vec<Msg> {
        let (carriages, rest): (Vec<Msg>, Vec<Msg>) = std::mem::take(&mut self.outbox)
            .into_iter()
            .partition(|m| matches!(m, Msg::Carriage(_)));
        self.outbox = carriages;
        rest
    }

    /// What the bearer is owed: the counterparty's carriages, drained.
    ///
    /// **Separate from [`Client::outbox`] because the two go different
    /// ways**, and a carriage handed to a courier would be refused by a
    /// node that knows no such thing. A caller that drains one and not the
    /// other leaves the ceremony waiting, so every path that can produce a
    /// carriage drains this.
    pub fn carriages(&mut self) -> Vec<Vec<u8>> {
        let (carriages, rest): (Vec<Msg>, Vec<Msg>) = std::mem::take(&mut self.outbox)
            .into_iter()
            .partition(|m| matches!(m, Msg::Carriage(_)));
        self.outbox = rest;
        carriages
            .into_iter()
            .filter_map(|m| match m {
                Msg::Carriage(b) => Some(b),
                _ => None,
            })
            .collect()
    }

    /// Take a conversation step off the bearer: open it, and hand the
    /// kind and bytes to the same path a payload-borne step takes.
    ///
    /// **The anchor is the key.** A carriage that does not open under this
    /// ceremony's session key is refused as [`Abort::Unsealable`], which
    /// is all a receiver can say about bytes from a party without the key;
    /// everything the step itself claims is checked by `converse_in` on
    /// the plaintext, exactly as for a step that arrived over the network.
    pub fn take_conversation_carriage(
        &mut self,
        bytes: &[u8],
    ) -> Result<crate::sequence::Conversed, Abort> {
        let from = self.active.as_ref().ok_or(Abort::NotActive)?.peer()?;
        let plain = self.open(bytes)?;
        let (kind, inner) = crate::payload::unwrap(&plain).map_err(Abort::Malformed)?;
        Ok(self.converse_in(from, kind, &inner))
    }

    /// Where this client sits in the subnet `subnet` names (design §13.8):
    /// the position it was adopted into there, or its own self-anchored
    /// one where that is the subnet under its own key.
    #[must_use]
    pub fn position_in(&self, subnet: &Txid) -> Option<Locator> {
        if let Some(p) = self.positions.get(subnet) {
            return Some(p.clone());
        }
        // the subnet under its own key, while that scope is not carried
        // under a patron (`wire-format.md` §4.1 field 10)
        (self.root_subnet == Some(*subnet) && !self.root_carried).then(|| self.own_position())
    }

    /// **Which of this client's contacts are in `subnet`** [author,
    /// 2026-11-20], by the locator each handed it, with the name each goes
    /// by where one is held: what an invitation's brief says, so that a
    /// lookalike subnet, which can copy a name and a picture but not an id
    /// (design §13.8), is joined knowing whether anyone met is in it. It
    /// corroborates and proves nothing, and a locator is as fresh as the
    /// last one handed (`light-client-requirements.md` §7).
    #[must_use]
    pub fn contacts_in(&self, subnet: &Txid) -> Vec<(Keyhash, Option<String>)> {
        let me = self.keyhash();
        self.store
            .contacts
            .iter()
            .filter(|(k, c)| **k != me && c.subnet() == Some(*subnet))
            .map(|(k, c)| (*k, c.alias.clone()))
            .collect()
    }

    /// This client's position under its own key.
    ///
    /// **A party with no ancestor names itself** (`wire-format.md` §2.1):
    /// the empty path, and the subnet its first adoption as a lone root
    /// named by its txid, or none while it has adopted nobody.
    #[must_use]
    pub fn own_position(&self) -> Locator {
        Locator::root_in(
            self.keyhash(),
            Seqno {
                series: 1,
                counter: 0,
            },
            self.root_subnet,
        )
    }

    /// Where this client acts when nothing names a subnet: its position
    /// in the first it was adopted into, or its own while it has no
    /// patron.
    #[must_use]
    pub fn acting_position(&self) -> Locator {
        self.positions
            .values()
            .next()
            .cloned()
            .unwrap_or_else(|| self.own_position())
    }

    /// The subnet this client acts in when nothing names one: the first it
    /// was adopted into, else the one under its own key, else none.
    #[must_use]
    pub fn subnet(&self) -> Option<Txid> {
        self.positions
            .keys()
            .next()
            .copied()
            .or(self.root_subnet.filter(|_| !self.root_carried))
    }

    /// Every subnet this client has a position in: the one under its own
    /// key first where it names one, then each it was adopted into, and
    /// each scope it now roots after departing the subnet it was in.
    #[must_use]
    pub fn subnets(&self) -> Vec<Txid> {
        let mut out: Vec<Txid> = self
            .root_subnet
            .filter(|_| !self.root_carried)
            .into_iter()
            .collect();
        out.extend(self.positions.keys().copied());
        out
    }

    /// **What this key is in one subnet** (`Robot/light-client-screens.md`,
    /// the crowns): whether it is the root there, and how many
    /// subordinates it still holds there.
    ///
    /// **All three are local records** [author, 2026-10-28], and each is
    /// read off the one that settles it:
    ///
    /// - **The root is the patron named in the subnet's own anchoring
    ///   record.** A subnet's id *is* the txid of the adoption that first
    ///   gave its root a subordinate (design §13.8), so the question is
    ///   whether this key is the patron in the record that txid names —
    ///   which a root holds, having signed it.
    /// - **An infra node is one this key published an endpoint record
    ///   for, on the line it holds in that subnet.** The record names no
    ///   subnet (`wire-format.md` §7.6) and is signed on that line's
    ///   series ([`Client::endpoint_record_in`]), which is what ties it
    ///   to one. **The instance is a device of this identity, not a key
    ///   of its own** — it runs under a delegation — so the node's
    ///   endpoint record is this key's own.
    /// - **A subordinate is an adoption this key granted** into that
    ///   subnet that nothing has since ended.
    ///
    /// The three overlap and only the highest is drawn; **that
    /// precedence is the shell's**, in one place, rather than decided
    /// again here.
    pub fn subnet_rank(&self) -> Vec<SubnetRank> {
        let me = self.keyhash();
        // the adoptions this key granted, by the subnet each placed
        // somebody in.  **This key's own archive**, because an adoption
        // it signed is one it holds whether or not anything propagated
        // it back; the table below says which of them have since ended.
        let mut granted: BTreeMap<Txid, Vec<Txid>> = BTreeMap::new();
        for rec in self.archive.records() {
            if rec.tx_type == TYPE_ADOPTION
                && rec.field_hash(2) == Some(me)
                && rec.field_hash(1) != Some(me)
                && let Some(l) = rec.locator()
            {
                // a root's first adoption names no subnet and is the
                // subnet (design §13.8)
                let subnet = l.subnet.unwrap_or(rec.txid);
                granted.entry(subnet).or_default().push(rec.txid);
            }
        }
        // **ended rather than open**, which is the safe way round for a
        // mark on a screen: a binding the propagated copy has not been
        // told about is one this key granted and nothing has ended, so
        // it still counts. Asking for `open` instead would blank the
        // crown of a patron whose own adoptions have not come back.
        let ended: std::collections::BTreeSet<Txid> = self
            .horizon
            .table
            .bindings()
            .iter()
            .filter(|b| !b.open())
            .map(|b| b.adoption)
            .collect();
        self.subnets()
            .into_iter()
            .map(|subnet| SubnetRank {
                subnet,
                // the anchoring record itself, rather than the position
                // this key derived from it: one record, one reading
                root: self
                    .archive
                    .get(&subnet)
                    .is_some_and(|r| r.tx_type == TYPE_ADOPTION && r.field_hash(2) == Some(me)),
                operator: self
                    .line_in(Some(subnet))
                    .ok()
                    .is_some_and(|series| self.horizon.infra_on(&me, series)),
                subordinates: granted
                    .get(&subnet)
                    .map(|v| v.iter().filter(|t| !ended.contains(*t)).count())
                    .unwrap_or(0),
            })
            .collect()
    }

    /// The scopes this client roots and could bring under a patron
    /// (`wire-format.md` §4.1 field 10): the one under its own key where
    /// its first adoption named it and it is not carried already, and
    /// each it carried out of a subnet it departed.
    #[must_use]
    pub fn scopes_rooted(&self) -> Vec<Txid> {
        let mut out: Vec<Txid> = self
            .root_subnet
            .filter(|_| !self.root_carried)
            .into_iter()
            .collect();
        out.extend(
            self.positions
                .iter()
                .filter(|(_, l)| l.anchor == self.keyhash() && l.nibbles == 0)
                .map(|(s, _)| *s)
                .filter(|s| Some(*s) != self.root_subnet),
        );
        out
    }

    /// This client's scope id in `subnet` (design §13.8): the txid of its
    /// first adoption there, or none where it has adopted nobody there.
    /// Latent while it sits under a patron, and the subnet's own id once
    /// it has departed.
    #[must_use]
    pub fn scope_in(&self, subnet: &Txid) -> Option<Txid> {
        self.scopes.get(subnet).copied()
    }

    /// Fold this client's own adoptions and departures into where it
    /// sits, one position per subnet.  Derived from the archive rather
    /// than kept beside it, so a restored archive reaches the same answer;
    /// a later adoption under one patron replaces the earlier, which is
    /// what a reissue is.
    ///
    /// **Read in order, because both directions occur.** A departure this
    /// client signed takes the position away — a party that left is not
    /// still at the address it left — and a re-adoption afterwards puts
    /// one back. Filtering rather than replaying would make the two
    /// cancel in whichever order they were written.
    pub(super) fn adopt_own_positions(&mut self) {
        self.changed.insert(rhtn_model::Noun::Subnets);
        self.changed.insert(rhtn_model::Noun::Lines);
        self.refresh_card();
        let me = self.keyhash();
        // **the relationship's own order decides, not the archive's**
        // [found 2026-10-14]: this folded `records()`, which is by txid —
        // a hash — so a departure that happened to sort before the
        // adoption it ends removed nothing and the adoption put the
        // position back. `wire-format.md` §2.3 gives one series per
        // patron relationship and every record this key signs in it the
        // next counter, so (series, counter) is the order in which the
        // relationship advances, and the last word in it is what is held.
        let mut last: BTreeMap<Keyhash, (u32, u32, Option<Locator>)> = BTreeMap::new();
        // the scope each open relationship carried under its patron
        // (`wire-format.md` §4.1 field 10), by patron
        let mut carried: BTreeMap<Keyhash, Txid> = BTreeMap::new();
        // **a scope is named by the first adoption that gave this key a
        // subordinate in a subnet** (design §13.8): the earliest by the
        // record's own time, the txid deciding a tie, per subnet — and
        // the lone root's own, whose first adoption names no subnet
        let mut first: BTreeMap<Option<Txid>, (u64, Txid)> = BTreeMap::new();
        // the subnet each relationship this key was adopted into is in,
        // for the scope a departure leaves this key the root of
        let mut subnet_under: BTreeMap<Keyhash, Txid> = BTreeMap::new();
        for rec in self.archive.records() {
            if rec.tx_type == TYPE_ADOPTION
                && rec.field_hash(2) == Some(me)
                && let Some(loc) = rec.locator()
            {
                let at = (rec.effective, rec.txid);
                let e = first.entry(loc.subnet).or_insert(at);
                if at < *e {
                    *e = at;
                }
            }
            if rec.field_hash(1) != Some(me) {
                continue;
            }
            let said = match rec.tx_type {
                TYPE_ADOPTION => Some(rec.locator().map(|l| {
                    // the root's first adoption names its subnet by its
                    // own txid; this key's position says so from here on
                    let subnet = l.subnet.unwrap_or(rec.txid);
                    if let Some(p) = rec.field_hash(2) {
                        subnet_under.insert(p, subnet);
                        match rec.carried_scope() {
                            Some(s) => {
                                carried.insert(p, s);
                            }
                            None => {
                                carried.remove(&p);
                            }
                        }
                    }
                    Locator {
                        subnet: Some(subnet),
                        ..l
                    }
                })),
                TYPE_DEPARTURE => Some(None),
                _ => None,
            };
            let (Some(said), Some(patron), Some(seq)) = (said, rec.field_hash(2), rec.seqno())
            else {
                continue;
            };
            let at = (seq.series, seq.counter);
            match last.get(&patron) {
                Some((s, c, _)) if (*s, *c) >= at => {}
                _ => {
                    last.insert(patron, (at.0, at.1, said));
                }
            }
        }
        // **then what the nodes attached to placed it by** (§8.2 field 7),
        // for a relationship the archive says nothing of: a device restored
        // from the phrase holds no archive, and where it does, the
        // archive's own word on that patron stands
        // **under the patron the record names**, which is the node that
        // handed it or a patron that node serves this identity through
        for bytes in self.store.placements.values() {
            let Ok(rec) = Record::parse(bytes) else {
                continue;
            };
            let Some(patron) = rec.field_hash(2) else {
                continue;
            };
            if last.contains_key(&patron) {
                continue;
            }
            let (Some(l), Some(seq)) = (rec.locator(), rec.seqno()) else {
                continue;
            };
            if let Some(s) = rec.carried_scope() {
                carried.insert(patron, s);
            }
            let subnet = l.subnet.unwrap_or(rec.txid);
            subnet_under.insert(patron, subnet);
            let at = Locator {
                subnet: Some(subnet),
                ..l
            };
            last.insert(patron, (seq.series, seq.counter, Some(at)));
        }
        self.root_subnet = first.get(&None).map(|(_, t)| *t);
        self.scopes = first
            .iter()
            .filter_map(|(s, (_, t))| Some(((*s)?, *t)))
            .collect();
        self.positions = last
            .iter()
            .filter_map(|(_, (_, _, loc))| loc.clone())
            .filter_map(|l| Some((l.subnet?, l)))
            .collect();
        // **a scope carried under a patron is no subnet of its own while
        // the relationship is open** (design §13.8): every position in it
        // shows the patron's subnet, and this key lists it no more
        let open_carried: BTreeSet<Txid> = last
            .iter()
            .filter(|(_, (_, _, held))| held.is_some())
            .filter_map(|(p, _)| carried.get(p).copied())
            .collect();
        self.root_carried = self.root_subnet.is_some_and(|s| open_carried.contains(&s));
        for s in &open_carried {
            self.positions.remove(s);
        }
        // **a departure roots the scope this key carried** (design §13.8,
        // §12.7.7): where it had subordinates in the subnet it left, it is
        // now the root of a subnet named by its scope id there, at the
        // self-anchor
        for (patron, (_, _, held)) in &last {
            if held.is_some() {
                continue;
            }
            // the scope it had there, and the one it brought there, both
            // stand alone again; the one under its own key is its own
            // position already
            let had = subnet_under
                .get(patron)
                .and_then(|s| self.scopes.get(s))
                .copied();
            let brought = carried.get(patron).copied();
            for scope in had.into_iter().chain(brought) {
                if Some(scope) == self.root_subnet {
                    continue;
                }
                let root = Locator::root_in(
                    me,
                    Seqno {
                        series: 1,
                        counter: 0,
                    },
                    Some(scope),
                );
                self.positions.entry(scope).or_insert(root);
            }
        }
    }

    /// The chain proving my series under `patron`, presented when asked
    /// (`wire-format.md` §4.6.1) and propagated to nobody.
    pub fn present_chain(&self, patron: &Keyhash) -> Vec<Vec<u8>> {
        self.archive
            .chain_for(patron)
            .map(|c| c.bytes())
            .unwrap_or_default()
    }

    /// As the recovering subject: seal every old line as the old key's
    /// last act (design §9.0).  After this the old key is gone.
    pub fn seal_old_lines(&mut self) -> Vec<(Keyhash, Vec<u8>)> {
        match self.rotation.as_mut() {
            Some(r) => r.seal().to_vec(),
            None => Vec::new(),
        }
    }
}
