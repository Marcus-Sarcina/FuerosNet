use super::*;

/// Parse a `KIND_OWN` profile from this client's own local store.
///
/// Accepts the current split `KIND_OWN` format (`wire-format.md` §7.11) first,
/// and falls back to extracting fields 1..=6 from legacy pre-split `KIND_OWN`
/// blobs written before field 8 (`EncryptionKey`) moved to `KIND_ENCRYPTION_KEY`.
/// Used strictly on the client's own stored bytes so `refreshed_profiles()`
/// automatically migrates and re-signs them into clean split `KIND_OWN` +
/// `KIND_ENCRYPTION_KEY` objects on attach without losing custom aliases or
/// avatars; never used for inbound network replies.
pub(crate) fn parse_own_profile(bytes: &[u8]) -> Option<rhtn_archive::profile::Profile> {
    if let Ok(p) = rhtn_archive::profile::Profile::parse(bytes) {
        return Some(p);
    }
    use rhtn_codec::cbor::{Item, as_uint, map_get, parse_all};
    let item = parse_all(bytes).ok()?;
    let Item::Map(m) = &item else {
        return None;
    };
    let kind = map_get(m, 3).and_then(as_uint)?;
    if kind != rhtn_archive::profile::KIND_OWN {
        return None;
    }
    let bytes32 = |k: u64| -> Option<[u8; 32]> {
        match map_get(m, k) {
            Some(Item::Bytes(r)) if r.len() == 32 => bytes[r.clone()].try_into().ok(),
            _ => None,
        }
    };
    let subject = bytes32(1)?;
    let subnet = bytes32(2)?;
    let alias = match map_get(m, 4) {
        Some(Item::Text(r)) => std::str::from_utf8(&bytes[r.clone()]).ok()?.to_string(),
        _ => return None,
    };
    if alias.is_empty() || alias.len() > rhtn_codec::bounds::PROFILE_ALIAS_BYTES {
        return None;
    }
    let image = match map_get(m, 5) {
        None => None,
        Some(Item::Array(a)) if a.len() == 2 => {
            let format = as_uint(&a[0])?;
            let Item::Bytes(r) = &a[1] else {
                return None;
            };
            let img = bytes[r.clone()].to_vec();
            if !(1..=3).contains(&format)
                || img.is_empty()
                || img.len() > rhtn_codec::bounds::PROFILE_IMAGE_BYTES
            {
                return None;
            }
            Some((format, img))
        }
        Some(_) => return None,
    };
    let published_at = map_get(m, 6).and_then(as_uint)?;
    Some(rhtn_archive::profile::Profile {
        subject,
        subnet,
        kind,
        alias,
        image,
        published_at,
        encryption_key: None,
        bytes: bytes.to_vec(),
    })
}

impl Client {
    /// A fresh nonce. `pub(crate)` so the model module can give a horizon
    /// assertion one from the same source [2026-11-04].
    pub(crate) fn nonce(&self) -> [u8; 16] {
        let mut n = [0u8; 16];
        self.device.random.fill(&mut n);
        n
    }

    /// Attach to `serving` (design §14.1.2): the profiles published, the
    /// horizon asserted, and the node keys of the whole population
    /// prefetched as one sweep (`light-client-requirements.md` §3).
    pub fn attach(&mut self, serving: Keyhash, population: &[Keyhash]) -> Vec<Msg> {
        self.asked_profiles.clear();
        self.note_attachment(serving);
        if let Some(id) = self.known.iter().find(|k| k.keyhash == serving).cloned() {
            self.contact(&id, crate::contacts::How::Infra, true);
        }
        let mut out = Vec::new();
        // the profiles this client holds for the subnet it acts in, as
        // its bundle is: at attach and whenever they change
        // (`light-client-requirements.md` §4.4) — and where it holds none
        // for that subnet, the default name becomes one now. Any earlier
        // queued `PublishProfile` in `outbox` is superseded by the freshly
        // re-signed batch below.
        self.outbox.retain(|m| !matches!(m, Msg::PublishProfile(_)));
        if let Err(e) = self.default_profile_if_absent() {
            tracing::warn!(target: "cer", ?e, "the default alias could not be published");
        }
        out.extend(self.refreshed_profiles());
        // **and what this client's own horizon is** (`wire-format.md`
        // §7.12): a node cannot be taught by a replay it has no reach to
        // judge, and a subnet formed with no node can reach one no other
        // way. One row per member this client issued an adoption for, at
        // every attach, so a node that was restarted or replaced is told
        // again without anybody being asked.
        out.extend(self.horizon_assertions());
        // and ask after everybody's, the session being the first chance
        out.extend(self.profile_requests());
        out.extend(self.sweep(population));
        self.refresh_card();
        out
    }

    /// **The card this device carries on a first message** [author,
    /// 2026-10-30, 2026-11-25]: its introduction, and the anchor its
    /// locator names with where that anchor answers, where it holds a
    /// position to be found at and that anchor's record. Refreshed at
    /// attach and whenever its positions move, so a stranger it writes to
    /// first can attribute the message and answer from the message alone:
    /// *"cold calls are expected behavior from any user holding your
    /// card."* **Its introduction alone where it holds no record of where
    /// its anchor answers**, which attributes the message and leaves the
    /// answer to whatever the recipient can find of that anchor; none
    /// where it has no position at all.
    pub fn refresh_card(&mut self) {
        self.payload.card = self.own_card().or_else(|_| self.own_introduction()).ok();
    }

    /// **A cold call's card** (`wire-format.md` §7.8.1): what a stranger's
    /// first message carried inside the seal. Its anchor is taken first,
    /// as a scanned card's is, so there is somewhere to start the walk to
    /// the sender from; then its introduction, as [`take_cold_introduction`]
    /// takes one. An anchor record this client will not hold — an older
    /// one than it has — costs the introduction nothing. What is no card
    /// is taken as the introduction it may be.
    ///
    /// [`take_cold_introduction`]: Client::take_cold_introduction
    pub fn take_cold_card(&mut self, from: &Keyhash, bytes: &[u8]) -> bool {
        let Ok(card) = rhtn_archive::locator::Card::parse(bytes) else {
            return self.take_cold_introduction(from, bytes);
        };
        if card.introduction.identity.keyhash != *from {
            tracing::warn!(target: "pay", from = %id8(from), "pay.cold_call.not_theirs");
            return false;
        }
        let _ = self.take_card_anchor(&card);
        let introduction = rhtn_archive::locator::introduction(
            &card.introduction.material,
            &card.introduction.encryption_key,
            &card.introduction.locator.bytes,
        );
        self.take_cold_introduction(from, &introduction)
    }

    /// **A cold call** [author, 2026-10-30: anyone with a locator can
    /// cold-call its user; whether to accept is the recipient's policy,
    /// defaulting to yes]: the introduction a stranger's first message
    /// carried, taken where its material hashes to the keyhash the
    /// channel names, so the binding and the message after it are
    /// attributable. Nothing where the sender is already held. The
    /// policy is the default and nothing else yet; a query the subject
    /// consented to is taken by the same rule, since the consent names
    /// the selector and the subject is a prior counterparty.
    pub fn take_cold_introduction(&mut self, from: &Keyhash, bytes: &[u8]) -> bool {
        let Ok(intro) = rhtn_archive::locator::Introduction::parse(bytes) else {
            return false;
        };
        if intro.identity.keyhash != *from {
            tracing::warn!(target: "pay", from = %id8(from), "pay.cold_call.not_theirs");
            return false;
        }
        // **a party this client knows and cannot place takes the locator
        // alone** [2026-11-15]: the material is pinned already, and what a
        // first message from them needs placed is where they sit, for the
        // bundle fetch (PAY-021) and for the answer.  A witness started
        // knowing a participant's material held no locator for it, dropped
        // the introduction whole, and could ask nobody for the bundle.
        if self.known.iter().any(|k| k.keyhash == *from) {
            let held = |c: &Self| c.store.contacts.get(from).and_then(|c| c.locator.clone());
            let before = held(self);
            let placed = self.hold_locator(from, &intro.locator.bytes, false);
            // **the key after the locator**: holding the locator is what makes
            // the contact a key is kept on, so a party known by its material
            // and held as no contact yet keeps the key it introduced itself
            // with, and can be answered
            if placed.is_ok() {
                self.hold_encryption_key(from, &intro.encryption_key);
            }
            return match placed {
                // taken where it placed the party anew; a locator already
                // held, or an older one, is nothing taken
                Ok(()) if held(self) != before => {
                    tracing::info!(target: "pay", from = %id8(from), "pay.cold_call.placed");
                    true
                }
                Ok(()) => false,
                Err(e) => {
                    tracing::warn!(target: "pay", from = %id8(from), why = ?e, "pay.cold_call.refused");
                    false
                }
            };
        }
        match self.take_introduction(bytes) {
            Ok(_) => {
                tracing::info!(target: "pay", from = %id8(from), "pay.cold_call");
                true
            }
            Err(e) => {
                tracing::warn!(target: "pay", from = %id8(from), why = %e, "pay.cold_call.refused");
                false
            }
        }
    }

    /// This client's own profile for the subnet it acts in, and the
    /// subnet's where it set one, **re-signed at a higher counter** for
    /// this attach (`light-client-requirements.md` §4.4: *at attach and
    /// whenever it changes, each one at a higher counter than the last*).
    /// The stored bytes resent unchanged were refused by the node as not
    /// later than what it held (`infra-client-requirements.md` §6.2), and
    /// a refusal fails the attach — found on the bench 2026-10-29, two
    /// phones detached by their own names.
    /// The profiles this identity holds, re-signed and published again —
    /// **for every address it has** [review, 2026-11-13: `subnet()` answered
    /// with the first alone, which left an identity in two subnets nameless
    /// in the second].
    pub(super) fn refreshed_profiles(&mut self) -> Vec<Msg> {
        let me = self.keyhash();
        let mut out = Vec::new();
        for subnet in self.subnets() {
            let held: Vec<(u64, rhtn_archive::profile::Profile)> = self
                .store
                .profiles
                .get(&subnet)
                .and_then(|b| parse_own_profile(b).map(|p| (rhtn_archive::profile::KIND_OWN, p)))
                .into_iter()
                .chain(self.store.subnet_profiles.get(&subnet).and_then(|b| {
                    rhtn_archive::profile::Profile::parse(b)
                        .ok()
                        .map(|p| (rhtn_archive::profile::KIND_SUBNET, p))
                }))
                .filter(|(_, p)| p.subject == me)
                .collect();
            for (kind, p) in held {
                match self.publish_profile(subnet, kind, &p.alias, p.image.clone()) {
                    Ok(msgs) => out.extend(msgs),
                    Err(e) => {
                        tracing::warn!(target: "cer", ?e, kind, "a held profile could not be re-signed")
                    }
                }
            }
        }
        out
    }

    /// **What changed since the last call**, and nothing after it: a reader
    /// keeping a copy of the nouns refreshes these and no others.
    pub fn take_changed(&mut self) -> Vec<rhtn_model::Noun> {
        std::mem::take(&mut self.changed).into_iter().collect()
    }

    /// The name this client publishes wherever it set none for the subnet
    /// itself (`ClientStore::default_alias`).
    pub fn default_alias(&self) -> Option<&str> {
        self.store.default_alias.as_deref()
    }

    /// Set the default name [author, 2026-10-27], bounded as any alias is,
    /// and publish it at once to every subnet this client acts in that holds
    /// no profile yet or still carries the previous default name (preserving
    /// any chosen avatar).  **An override stays an override**: a subnet the
    /// person named differently is not renamed by this.
    pub fn set_default_alias(&mut self, alias: &str) -> Result<Vec<Msg>, Abort> {
        self.changed.insert(rhtn_model::Noun::Profiles);
        if alias.is_empty() || alias.len() > rhtn_codec::bounds::PROFILE_ALIAS_BYTES {
            return Err(Abort::Malformed("an alias is 1 to 64 bytes".into()));
        }
        let prev = self.store.default_alias.replace(alias.to_string());
        let me = self.keyhash();
        let mut out = Vec::new();
        for subnet in self.subnets() {
            match self
                .store
                .profiles
                .get(&subnet)
                .and_then(|b| parse_own_profile(b))
            {
                None => {
                    tracing::info!(target: "cer", subnet = %hex8(&subnet), "cer.profile.default");
                    out.extend(self.publish_profile(subnet, 0, alias, None)?);
                }
                Some(p) => {
                    if let Some(old) = prev.as_deref()
                        && p.subject == me
                        && p.alias == old
                    {
                        tracing::info!(
                            target: "cer",
                            subnet = %hex8(&subnet),
                            "cer.profile.default.updated"
                        );
                        out.extend(self.publish_profile(subnet, 0, alias, p.image)?);
                    }
                }
            }
        }
        Ok(out)
    }

    /// Drain any pending `Msg::PublishProfile` messages queued in the outbox
    /// (for example after a delayed placement established a new subnet),
    /// leaving all other outbox messages untouched.
    pub fn take_pending_profile_publications(&mut self) -> Vec<Msg> {
        let (profiles, rest): (Vec<Msg>, Vec<Msg>) = std::mem::take(&mut self.outbox)
            .into_iter()
            .partition(|m| matches!(m, Msg::PublishProfile(_)));
        self.outbox = rest;
        profiles
    }

    /// Where this client acts in a subnet and holds no profile of its own
    /// there, the default name is made one.  Nothing where there is no
    /// subnet, no default, or a name already held.
    /// The default alias published as this identity's profile **in every
    /// subnet it has an address in and no profile for yet** [review,
    /// 2026-11-13: the first subnet alone before].
    pub(super) fn default_profile_if_absent(&mut self) -> Result<Vec<Msg>, Abort> {
        let Some(alias) = self.store.default_alias.clone() else {
            return Ok(Vec::new());
        };
        let mut out = Vec::new();
        for subnet in self.subnets() {
            if self
                .store
                .profiles
                .get(&subnet)
                .and_then(|b| parse_own_profile(b))
                .is_some()
            {
                continue;
            }
            tracing::info!(target: "cer", subnet = %hex8(&subnet), "cer.profile.default");
            out.extend(self.publish_profile(subnet, 0, &alias, None)?);
        }
        Ok(out)
    }

    /// Publish an alias and, if the person chooses, an image, for
    /// `subnet` — this client's own (kind 0) or the subnet's (kind 1,
    /// the root's by convention, design §12.8) — signed now and handed to
    /// the serving node (`wire-format.md` §7.11;
    /// `light-client-requirements.md` §4.4).  **Into no transaction**: the
    /// profile is held beside the records, never among them.
    pub fn publish_profile(
        &mut self,
        subnet: Txid,
        kind: u64,
        alias: &str,
        image: Option<(u64, Vec<u8>)>,
    ) -> Result<Vec<Msg>, Abort> {
        self.changed.insert(rhtn_model::Noun::Profiles);
        self.changed.insert(rhtn_model::Noun::Subnets);
        if alias.is_empty() || alias.len() > rhtn_codec::bounds::PROFILE_ALIAS_BYTES {
            return Err(Abort::Malformed("an alias is 1 to 64 bytes".into()));
        }
        if image.as_ref().is_some_and(|(f, b)| {
            !(1..=3).contains(f)
                || b.is_empty()
                || b.len() > rhtn_codec::bounds::PROFILE_IMAGE_BYTES
        }) {
            return Err(Abort::Malformed(
                "an image is a format the wire names and at most 64 KiB".into(),
            ));
        }
        if kind > 1 {
            return Err(Abort::Malformed(
                "a profile is the subject's own or the subnet's".into(),
            ));
        }
        let now = self.now_s();
        // later than whatever this client published before, so a node
        // holding the earlier one replaces it
        let last = match kind {
            0 => self
                .store
                .profiles
                .get(&subnet)
                .and_then(|b| parse_own_profile(b)),
            _ => self
                .store
                .subnet_profiles
                .get(&subnet)
                .and_then(|b| rhtn_archive::profile::Profile::parse(b).ok()),
        }
        .map(|p| p.published_at)
        .unwrap_or(0);
        let at = now.max(last + 1);
        // §7.11: display profiles (`KIND_OWN` and `KIND_SUBNET`) carry alias
        // and optional avatar without field 8 so contacts outside two hops
        // still learn names and images; when publishing `KIND_OWN`, also
        // publish the separate 2-hop `KIND_ENCRYPTION_KEY` (kind 2) object.
        let bytes = rhtn_archive::profile::Profile::build(
            self.signer()?,
            &subnet,
            kind,
            alias,
            image.as_ref().map(|(f, b)| (*f, b.as_slice())),
            at,
        );
        match kind {
            0 => self.store.profiles.insert(subnet, bytes.clone()),
            _ => self.store.subnet_profiles.insert(subnet, bytes.clone()),
        };
        let mut out = vec![Msg::PublishProfile(bytes)];
        if kind == rhtn_archive::profile::KIND_OWN {
            let ek = self.own_encryption_key()?;
            let ek_bytes = rhtn_archive::profile::Profile::build_encryption_key(
                self.signer()?,
                &subnet,
                at,
                &ek,
            );
            out.push(Msg::PublishProfile(ek_bytes));
        }
        Ok(out)
    }

    /// Fetch the profile `subject` published for `subnet`, or the
    /// subnet's own where `kind` is 1 (`wire-format.md` §7.11).
    pub fn request_profile(&self, subject: Keyhash, subnet: Txid, kind: u64) -> Msg {
        Msg::ProfileRequest(
            rhtn_archive::profile::ProfileRequest {
                subject,
                subnet,
                kind,
                nonce: self.nonce(),
            }
            .encode(),
        )
    }

    /// `(contact, subnet)` pairs whose `KIND_OWN` profile this client can
    /// fetch: contacts with a locator naming a subnet, parties in this
    /// client's own adoption records, and open members of its trust horizon
    /// (`light-client-requirements.md` §4.3) [author, 2026-11-30].
    fn profile_target_pairs(&self) -> std::collections::BTreeSet<(Keyhash, Txid)> {
        let me = self.keyhash();
        let mut asked: std::collections::BTreeSet<(Keyhash, Txid)> =
            std::collections::BTreeSet::new();
        for (k, c) in &self.store.contacts {
            if let Some(subnet) = c
                .locator
                .as_deref()
                .and_then(|b| rhtn_archive::locator::SignedLocator::parse(b).ok())
                .and_then(|l| l.locator.subnet)
            {
                asked.insert((*k, subnet));
            }
        }
        for rec in self.archive.records() {
            if rec.tx_type != TYPE_ADOPTION {
                continue;
            }
            let Some(l) = rec.locator() else { continue };
            // a root's first adoption names no subnet and is the subnet
            // (design §13.8)
            let subnet = l.subnet.unwrap_or(rec.txid);
            for party in [rec.field_hash(1), rec.field_hash(2)].into_iter().flatten() {
                if self.store.contacts.contains_key(&party) {
                    asked.insert((party, subnet));
                }
            }
        }
        // Horizon bindings: a member learned via TopologyPush holds no
        // SignedLocator and is in none of this client's own archive records,
        // so map each of our subnets' anchors to every subnet id under it
        // and ask for every open binding under that anchor.
        let mut anchor_to_subnets: std::collections::BTreeMap<Keyhash, Vec<Txid>> =
            std::collections::BTreeMap::new();
        for s in self.subnets() {
            if let Some(anchor) = self
                .position_in(&s)
                .map(|p| p.anchor)
                .or_else(|| self.archive.get(&s).and_then(|r| r.field_hash(2)))
            {
                let list = anchor_to_subnets.entry(anchor).or_default();
                if !list.contains(&s) {
                    list.push(s);
                }
            }
        }
        for b in self.horizon.table.bindings().iter().filter(|b| b.open()) {
            let Some(anchor) = b.anchor else { continue };
            let Some(subnets) = anchor_to_subnets.get(&anchor) else {
                continue;
            };
            for &subnet in subnets {
                for party in [b.node, b.patron] {
                    if party != me && self.store.contacts.contains_key(&party) {
                        asked.insert((party, subnet));
                    }
                }
            }
        }
        asked
    }

    /// The fetches for every contact's own profile in the subnet its
    /// locator or horizon placement names: what a client asks after it takes
    /// a locator or attaches (`light-client-requirements.md` §4.3).
    pub fn profile_requests(&mut self) -> Vec<Msg> {
        let now = self.now_s();
        let asked = self.profile_target_pairs();
        for &(k, subnet) in &asked {
            self.asked_profiles.insert((k, subnet), now);
        }
        let contacts = asked.into_iter().flat_map(|(k, subnet)| {
            let needs_ek = self
                .store
                .contacts
                .get(&k)
                .is_some_and(|c| c.encryption_key.is_none());
            let own = self.request_profile(k, subnet, rhtn_archive::profile::KIND_OWN);
            let ek = needs_ek.then(|| {
                self.request_profile(k, subnet, rhtn_archive::profile::KIND_ENCRYPTION_KEY)
            });
            std::iter::once(own).chain(ek)
        });
        // **and each held subnet's own profile** (kind 1), asked of its
        // root — the patron named in the anchoring record this client
        // holds (design §13.8) — so a subnet is shown by the name its
        // root gave it rather than by eight hex characters
        // **the root is the anchor of this client's own position there**
        // (`wire-format.md` §2.1): a subordinate holds its own adoption
        // and not the subnet's anchoring record, so the record's patron
        // is only the root's own way of knowing [found on the bench
        // 2026-10-29: a subnet named by its root, its newest member still
        // showing the hash]
        let subnets = self.subnets().into_iter().filter_map(|s| {
            let root = self
                .position_in(&s)
                .map(|p| p.anchor)
                .or_else(|| self.archive.get(&s)?.field_hash(2))?;
            Some(self.request_profile(root, s, rhtn_archive::profile::KIND_SUBNET))
        });
        let out: Vec<Msg> = contacts.chain(subnets).collect();
        // how many were asked, and of how many contacts: a contact whose
        // locator names no subnet is one nothing can be asked about
        tracing::info!(
            target: "cer",
            requests = out.len(),
            contacts = self.store.contacts.len(),
            "cer.profile.requests"
        );
        out
    }

    /// Minimum seconds between automatic retries of `missing_profile_requests`
    /// for the same `(contact, subnet)` when a peer's profile was not yet
    /// published on the first ask.
    pub const PROFILE_RETRY_COOLDOWN_S: u64 = 30;

    /// Targeted profile fetches for contacts that still lack either an alias
    /// or an `EncryptionKey` and have not been asked within
    /// [`Self::PROFILE_RETRY_COOLDOWN_S`] — triggered when `TopologyPush` adds
    /// a new trust-horizon member after the initial attach sweep
    /// (`light-client-requirements.md` §4.3).
    pub fn missing_profile_requests(&mut self) -> Vec<Msg> {
        let now = self.now_s();
        let pairs: Vec<(Keyhash, Txid)> = self
            .profile_target_pairs()
            .into_iter()
            .filter(|(k, subnet)| {
                let cooling = self
                    .asked_profiles
                    .get(&(*k, *subnet))
                    .is_some_and(|&at| now.saturating_sub(at) < Self::PROFILE_RETRY_COOLDOWN_S);
                !cooling
                    && self
                        .store
                        .contacts
                        .get(k)
                        .is_some_and(|c| c.alias.is_none() || c.encryption_key.is_none())
            })
            .collect();
        for &(k, subnet) in &pairs {
            self.asked_profiles.insert((k, subnet), now);
        }
        pairs
            .into_iter()
            .flat_map(|(k, subnet)| {
                let (need_alias, need_ek) =
                    self.store.contacts.get(&k).map_or((false, false), |c| {
                        (c.alias.is_none(), c.encryption_key.is_none())
                    });
                let own = need_alias
                    .then(|| self.request_profile(k, subnet, rhtn_archive::profile::KIND_OWN));
                let ek = need_ek.then(|| {
                    self.request_profile(k, subnet, rhtn_archive::profile::KIND_ENCRYPTION_KEY)
                });
                own.into_iter().chain(ek)
            })
            .collect()
    }

    /// Take a `ProfileReply`: a profile is verified under the subject it
    /// names, which must be a party this client knows, and kept beside the
    /// contact (its own) or by subnet (the subnet's) where it is later
    /// than what is held.  **Never shown unverified**, and the keyhash
    /// stands in where nothing came (`light-client-requirements.md` §4.3).
    /// Where a `KIND_OWN` profile carries field 8 (`EncryptionKey`, §2.5),
    /// its hybrid signature is verified under the subject's pinned identity
    /// and kept beside the contact so direct messages can be sealed to it.
    pub fn take_profile_reply(&mut self, bytes: &[u8]) -> Result<bool, String> {
        // a profile taken names a contact or a subnet: both readers redraw
        self.changed.insert(rhtn_model::Noun::Profiles);
        self.changed.insert(rhtn_model::Noun::Contacts);
        self.changed.insert(rhtn_model::Noun::Subnets);
        let reply = rhtn_archive::profile::ProfileReply::decode(bytes)?;
        let Some(p) = reply.profile else {
            return Ok(false);
        };
        let profile = rhtn_archive::profile::Profile::parse(&p)?;
        profile.verify(&self.known)?;
        let verified_ek = match (&profile.encryption_key, profile.kind) {
            (Some(ek), rhtn_archive::profile::KIND_ENCRYPTION_KEY) => {
                let checked = rhtn_crypto::verify::encryption_key(&self.known[..], ek)
                    .map_err(|e| e.to_string())?;
                if checked.keyhash != profile.subject {
                    return Err("profile encryption key names another subject".into());
                }
                Some(ek.clone())
            }
            (None, rhtn_archive::profile::KIND_ENCRYPTION_KEY) => {
                return Err("an encryption-key object requires field 8 EncryptionKey".into());
            }
            (Some(_), _) => {
                return Err("a display profile carries no encryption key".into());
            }
            (None, _) => None,
        };
        let taken = match profile.kind {
            rhtn_archive::profile::KIND_OWN => {
                match self.store.contacts.get_mut(&profile.subject) {
                    Some(c) => c.take_profile(&profile),
                    None => return Err("a profile of a party that is not a contact".into()),
                }
            }
            rhtn_archive::profile::KIND_ENCRYPTION_KEY => {
                if !self.store.contacts.contains_key(&profile.subject) {
                    return Err("an encryption key of a party that is not a contact".into());
                }
                let Some(ek) = verified_ek else {
                    return Ok(false);
                };
                let had = self
                    .store
                    .contacts
                    .get(&profile.subject)
                    .and_then(|c| c.encryption_key.as_deref())
                    == Some(ek.as_slice());
                self.hold_encryption_key(&profile.subject, &ek);
                !had
            }
            _ => {
                let later = self
                    .store
                    .subnet_profiles
                    .get(&profile.subnet)
                    .and_then(|b| rhtn_archive::profile::Profile::parse(b).ok())
                    .is_none_or(|held| held.published_at < profile.published_at);
                if later {
                    self.store.subnet_profiles.insert(profile.subnet, p);
                }
                later
            }
        };
        if taken {
            tracing::info!(target: "cer", subject = %hex8(&profile.subject), kind = profile.kind, "cer.profile");
        }
        Ok(taken)
    }

    /// What a contact is shown as: the alias it published for the subnet
    /// its locator is in, or its keyhash where none has reached this
    /// client (`light-client-requirements.md` §4.3).
    #[must_use]
    pub fn contact_label(&self, who: &Keyhash) -> String {
        self.store
            .contacts
            .get(who)
            .and_then(|c| c.alias.clone())
            .unwrap_or_else(|| hex8(who))
    }

    /// The alias this client published for itself in `subnet`, where it
    /// has: what an invitation carries as this device's claim
    /// (`light-client-requirements.md` §7).
    #[must_use]
    pub fn own_alias(&self, subnet: &Txid) -> Option<String> {
        self.store
            .profiles
            .get(subnet)
            .and_then(|b| parse_own_profile(b))
            .map(|p| p.alias)
    }

    /// What a subnet is shown as: its alias where its profile is held.
    #[must_use]
    pub fn subnet_alias(&self, subnet: &Txid) -> Option<String> {
        self.store
            .subnet_profiles
            .get(subnet)
            .and_then(|b| rhtn_archive::profile::Profile::parse(b).ok())
            .map(|p| p.alias)
    }

    /// **Prefetch the population's node keys** (`light-client-requirements.md`
    /// §3), which `attach` does once: a sweep fetched uniformly carries no
    /// information about whom this client means to write to (design
    /// §14.2.4.5). The courier asks each recipient's node, a batch where a
    /// node serves several and a single request where it serves one
    /// (`wire-format.md` §7.8), under a key minted for the connection.
    /// Only those this client holds an encryption key for are asked about,
    /// since nobody else can be written to; this client is dropped.
    pub fn sweep(&mut self, population: &[Keyhash]) -> Vec<Msg> {
        self.swept = (population.to_vec(), self.now_s());
        let me = self.keyhash();
        let recipients: Vec<Keyhash> = population
            .iter()
            .copied()
            .filter(|k| *k != me)
            .filter(|k| {
                self.store
                    .contacts
                    .get(k)
                    .is_some_and(|c| c.encryption_key.is_some())
            })
            .collect();
        if recipients.is_empty() {
            Vec::new()
        } else {
            vec![Msg::NodeKeyRequest(recipients)]
        }
    }

    /// **What this client teaches the node it attaches to**
    /// (`wire-format.md` §10.1.1: a client's floods enter and leave
    /// through the node that serves it).
    ///
    /// **Why a client replays at all** [author, 2026-11-01]: a node
    /// replays what it holds to a client that attaches, and to the patron
    /// it attaches to, and nothing replayed the other way — so a node
    /// enrolled into a subnet that already existed held none of it, could
    /// materialise no role row for a member it had never heard of, and
    /// the topology did not survive a change of hosting. It does now:
    /// every party hands the node the acts it was party to, and the union
    /// of its members' archives is the subnet.
    ///
    /// **Its own acts and nothing else.** What a client keeps of a
    /// transaction it was no party to is that it took it and the shape it
    /// produced (`infra-client-requirements.md` §4.3), not the body, so
    /// there is nothing else it could honestly replay — and nothing it
    /// needs to: the party that was there holds the body and hands it
    /// over when it attaches. A node drops whatever falls outside its own
    /// store reach, exactly as it does from a patron.
    pub fn replay_frames(&self) -> Vec<Vec<u8>> {
        use rhtn_archive::topology::encode_push;
        // kind 0, a transaction: what a key's own archive holds
        self.archive
            .records()
            .map(|r| encode_push(0, &r.bytes))
            .collect()
    }

    /// **The request for a resource's icon**: `GET` [`ICON_PATH`], composed
    /// as the shells compose a page's, and answered by the node itself.
    #[must_use]
    pub fn icon_request(&self, node: Keyhash, resource: Keyhash) -> Msg {
        self.request_resource(
            node,
            resource,
            format!("GET {ICON_PATH} HTTP/1.1\r\nhost: resource\r\n\r\n").into_bytes(),
        )
    }

    /// **Ask a resource for something** (`wire-format.md` §11.1): the
    /// request goes to the node hosting it, which parses and re-serialises
    /// the application message and evaluates the asker's reach before the
    /// resource ever sees it (§11.2). The message is the application's
    /// own — an HTTP/1.1 request — and nothing here reads it.
    ///
    /// **The node asked is the one that served the entry.** A catalog
    /// entry names its resource and the node that answered for it
    /// (§6.1), and a resource is reached through its host and not
    /// directly.
    pub fn request_resource(&self, node: Keyhash, resource: Keyhash, message: Vec<u8>) -> Msg {
        Msg::ResourceRequest {
            node,
            bytes: rhtn_archive::catalog::ResourceRequest { resource, message }.encode(),
        }
    }

    /// Take a `ResourceResponse`: the status and the application's answer
    /// where one was delivered. **Held nowhere** — a resource's answer is
    /// the application's business and no part of this client's state.
    pub fn take_resource_response(&self, bytes: &[u8]) -> Result<(u64, Option<Vec<u8>>), String> {
        let r = rhtn_archive::catalog::ResourceResponse::decode(bytes)?;
        tracing::info!(target: "cer", status = r.status, "cer.resource");
        Ok((r.status, r.body))
    }

    /// **Take a resource's ask** (`crate::utility`): read once, held under
    /// a number for the person to answer, bounded at [`utility::PENDING`]
    /// with the oldest let go.  The resource and node are the ones the
    /// answer goes back to, and no ask can name others.
    pub fn take_utility_ask(
        &mut self,
        node: Keyhash,
        resource: Keyhash,
        body: &[u8],
    ) -> Result<(u64, utility::Ask), utility::Malformed> {
        let ask = utility::parse(body)?;
        while self.asks.len() >= utility::PENDING {
            let oldest = *self.asks.keys().next().expect("non-empty");
            self.asks.remove(&oldest);
        }
        self.asked += 1;
        let id = self.asked;
        tracing::info!(target: "cer", id, utility = ask.utility.name(), resource = %id8(&resource), "cer.ask");
        self.asks.insert(
            id,
            PendingAsk {
                node,
                resource,
                ask: ask.clone(),
                at: self.device.clock.now_ms(),
            },
        );
        Ok((id, ask))
    }

    /// The asks the person has not answered.
    pub fn pending_asks(&self) -> impl Iterator<Item = (u64, &PendingAsk)> {
        self.asks.iter().map(|(k, v)| (*k, v))
    }

    /// **Answer an ask**: the outcome checked against what was asked, the
    /// claim made where the utility signs — under the application key for
    /// that one audience, the secret minted here at first need — and the
    /// one request composed and addressed to the resource that asked,
    /// through the node that served it.  The ask is spent whatever the
    /// outcome: a second answer to one question is not a thing.
    pub fn answer_utility(&mut self, id: u64, outcome: utility::Outcome) -> Result<Msg, String> {
        let pending = self.asks.remove(&id).ok_or("no such ask is waiting")?;
        utility::fits(&pending.ask, &outcome).map_err(|m| m.say())?;
        let at = self.device.clock.now_ms();
        let signed =
            if pending.ask.utility.signs() && !matches!(outcome, utility::Outcome::Declined(_)) {
                let digest = utility::claimed(&pending.ask, &outcome).ok_or("nothing to claim")?;
                let secret = self.application_secret.get_or_insert_with(|| {
                    let mut s = Zeroizing::new([0u8; 32]);
                    self.device.random.fill(&mut s[..]);
                    s
                });
                let c = utility::claim(
                    secret,
                    &pending.resource,
                    pending.ask.utility,
                    &pending.ask.token,
                    &digest,
                    at,
                );
                Some((digest, c))
            } else {
                None
            };
        let mut request = None;
        for _ in 0..4 {
            let mut r = [0u8; 12];
            self.device.random.fill(&mut r);
            match utility::return_request(
                &pending.ask,
                &outcome,
                at,
                signed.as_ref().map(|(d, c)| (d, c)),
                &utility::boundary(&r),
            ) {
                Ok(bytes) => {
                    request = Some(bytes);
                    break;
                }
                Err(utility::Compose::Boundary) => continue,
                Err(utility::Compose::TooLarge) => {
                    return Err("the answer exceeds the message bound".into());
                }
            }
        }
        let bytes = request.ok_or("no boundary could be drawn")?;
        tracing::info!(
            target: "cer",
            id,
            utility = pending.ask.utility.name(),
            given = !matches!(outcome, utility::Outcome::Declined(_)),
            claimed = signed.is_some(),
            bytes = bytes.len(),
            "cer.ask.answered"
        );
        Ok(self.request_resource(pending.node, pending.resource, bytes))
    }

    /// Browse the catalog of `node`, one of the nodes this client holds a
    /// session with (`wire-format.md` §6.4): the first, unfiltered query
    /// of a sweep. **The sweep names its node** [restructure step 1,
    /// 2026-11-14]: a client holds a session per address and there is no
    /// "the serving node" to mean; a node not attached has nobody to ask.
    ///
    /// **A sweep, not a request**, because one reply is bounded at 111
    /// entries and names the type to ask for next. Each reply is taken by
    /// [`Client::take_catalog_reply`], which posts the continuation until
    /// the node's portion is complete or the hint repeats.
    pub fn browse_at(&mut self, node: Keyhash) -> Vec<Msg> {
        if !self.payload.attachments.contains(&node) {
            return Vec::new();
        }
        let mut sweep = crate::catalog::Sweep::default();
        let q = sweep.query(None, self.nonce());
        self.browsing = Some((node, sweep));
        // **and the page beside it** [author, 2026-11-23]: what is granted
        // here whether or not an entry was registered for it
        // (`wire-format.md` §6.9)
        let nonce = self.nonce();
        self.catalog.paging.insert(node, nonce);
        vec![
            Msg::CatalogQuery(q.encode()),
            Msg::CatalogPage {
                node,
                bytes: rhtn_archive::catalog::CatalogPageRequest { nonce }.encode(),
            },
        ]
    }

    /// **Take `node`'s catalog page** (`wire-format.md` §6.9): it replaces
    /// what that node's portion held of its page, whole. **A page this
    /// client did not ask that node for is not taken**: the echoed nonce
    /// ties the two, as a catalog reply's does.
    pub fn take_catalog_page(&mut self, node: Keyhash, bytes: &[u8]) -> Result<usize, String> {
        let page = rhtn_archive::catalog::CatalogPage::decode(bytes)?;
        if self.catalog.paging.get(&node) != Some(&page.nonce) {
            return Err("a page this client did not ask that node for".into());
        }
        self.catalog.paging.remove(&node);
        self.changed.insert(rhtn_model::Noun::Resources);
        let n = page.items.len();
        self.catalog.portion(node).page = page.items.into_iter().map(|i| (i.resource, i)).collect();
        Ok(n)
    }

    /// **The resources at `node` whose icon has not been asked for**: every
    /// one its portion holds, by entry or by page, that [`Client::icons`]
    /// has no answer for.
    #[must_use]
    pub fn icons_wanted(&self, node: Keyhash) -> Vec<Keyhash> {
        let Some(p) = self.catalog.portions.get(&node) else {
            return Vec::new();
        };
        let mut out: Vec<Keyhash> = p
            .entries
            .values()
            .filter_map(|b| rhtn_archive::catalog::CatalogEntry::parse(b).ok())
            .map(|e| e.resource)
            .chain(p.page.keys().copied())
            .filter(|r| !self.icons.contains_key(r))
            .collect();
        out.sort_unstable();
        out.dedup();
        out
    }

    /// **Take what the node answered at [`ICON_PATH`]**, delivered: the
    /// resource's icon where the answer is 200 with a declared PNG, JPEG or WebP of at
    /// most 64 KiB — the profile image's formats and bound — and none
    /// otherwise, which is kept too, so it is not asked again this run.
    /// **Nothing is sniffed**: the declared type decides (§8).
    pub fn take_icon(&mut self, resource: Keyhash, message: Option<&[u8]>) {
        use rhtn_archive::profile::{IMAGE_JPEG, IMAGE_PNG, IMAGE_WEBP};
        let icon = message
            .and_then(|m| crate::resource::answer(m).ok())
            .filter(|a| a.http_status == 200)
            .and_then(|a| {
                let tag = match a.media.as_deref()? {
                    "image/png" => IMAGE_PNG,
                    "image/jpeg" => IMAGE_JPEG,
                    "image/webp" => IMAGE_WEBP,
                    _ => return None,
                };
                (1..=rhtn_codec::bounds::PROFILE_IMAGE_BYTES)
                    .contains(&a.body.len())
                    .then_some((tag, a.body))
            });
        tracing::info!(target: "cer", resource = %id8(&resource), icon = icon.is_some(), "cer.icon");
        self.icons.insert(resource, icon);
        self.changed.insert(rhtn_model::Noun::Resources);
    }

    /// The node the sweep under way is reading, which is where its
    /// queries go.
    pub fn browsing_at(&self) -> Option<Keyhash> {
        self.browsing.as_ref().map(|(n, _)| *n)
    }

    /// Take a `CatalogReply` from the serving node: entries are verified
    /// under their owners and kept in this client's portion for that node,
    /// and the continuation is followed once per type.
    ///
    /// **A reply this sweep did not ask for is not taken** — §6.4's echoed
    /// nonce is what ties the two, and an entry out of a reply that cannot
    /// be attributed is an entry from nowhere.
    pub fn take_catalog_reply(
        &mut self,
        bytes: &[u8],
    ) -> Result<(crate::catalog::Step, Vec<Msg>), String> {
        self.changed.insert(rhtn_model::Noun::Resources);
        let reply = rhtn_archive::catalog::CatalogReply::decode(bytes)?;
        let Some((node, mut sweep)) = self.browsing.take() else {
            return Err("no sweep is under way".into());
        };
        let step = sweep.take(
            &self.known,
            self.catalog.portion(node),
            &reply,
            rhtn_codec::bounds::CATALOG_REPLY_ENTRIES,
        );
        let out = match &step {
            crate::catalog::Step::Again(t) => {
                let q = sweep.query(Some(t.clone()), self.nonce());
                vec![Msg::CatalogQuery(q.encode())]
            }
            _ => Vec::new(),
        };
        // a sweep that asked again is still under way; one that is done,
        // truncated, or answered under a nonce it did not send is not
        if matches!(
            step,
            crate::catalog::Step::Again(_) | crate::catalog::Step::WrongNonce
        ) {
            self.browsing = Some((node, sweep));
        }
        Ok((step, out))
    }

    /// Ask `subject` for its own archive from `head`, at most `max`
    /// records (`wire-format.md` §7.9).
    ///
    /// **The subject is asked, not its infrastructure**
    /// (`light-client-requirements.md` §2): the subject holds their
    /// archive, so a patron evaluating you fetches from you, and this is
    /// peer-to-peer payload rather than something a node serves on your
    /// behalf.  One fetch outstanding per subject; the nonce is what ties
    /// the answer to it (design §15: an attestation delivery carries the
    /// nonce the evaluator generated).
    pub fn fetch_archive(
        &mut self,
        subject: Keyhash,
        head: Option<Txid>,
        max: u64,
    ) -> Result<Vec<Msg>, PayloadError> {
        let nonce = self.nonce();
        let req = rhtn_archive::chain::ArchiveRequest {
            subject,
            frontier: head.into_iter().collect(),
            max_records: max,
            stop_before: None,
            nonce,
        };
        self.fetching.insert(
            subject,
            Fetch {
                nonce,
                frontier: head.into_iter().collect(),
                bounds: BTreeMap::new(),
                max,
            },
        );
        self.send_payload(subject, payload::KIND_ARCHIVE_REQUEST, &req.encode())
    }

    /// Answer a fetch from my own archive, and nobody else's.
    ///
    /// **A subject that cannot be asked cannot be evaluated**, which is
    /// what §2's obligation is for: the reply goes back on the same
    /// peer-to-peer channel the request came in on.  `Archive::serve`
    /// refuses any subject but this client's own key, so a request naming
    /// somebody else answers empty — which says nothing about that
    /// archive.
    pub(super) fn serve_archive(&mut self, from: Keyhash, bytes: &[u8]) -> Dispatched {
        let Ok(req) = rhtn_archive::chain::ArchiveRequest::decode(bytes) else {
            return Dispatched::Served {
                records: 0,
                more: false,
            };
        };
        let mut reply = self.archive.serve(&req);
        // a presence record arrives in the presented form (`wire-format.md`
        // §7.9): the envelope and its six slots, nothing revealed unless
        // the holder chooses to, which is what this path is for.  One whose
        // disclosure set this holder does not have goes as the envelope,
        // there being nothing to present it with
        for raw in reply.records.iter_mut() {
            if let Ok(rec) = Record::parse(raw)
                && rec.tx_type == rhtn_archive::tx::TYPE_PRESENCE
                && let Some(set) = self.store.disclosures.get(&rec.txid)
            {
                *raw = crate::record::present(raw, set, &[]);
            }
        }
        let (records, more) = (reply.records.len(), reply.more);
        if let Ok(msgs) = self.send_payload(from, payload::KIND_ARCHIVE_REPLY, &reply.encode()) {
            self.outbox.extend(msgs);
        }
        Dispatched::Served { records, more }
    }

    /// Take a fetch's reply: the nonce ties it to the request, and the
    /// chain is verified here rather than trusted.
    ///
    /// **A holder cannot be trusted to have walked correctly**
    /// (`light-client-requirements.md` §2): each record's back-pointers
    /// must reach the record after it and the first must be the head that
    /// was asked for.  What verifies is kept — presence records into the
    /// evidence store, where an adoption naming one can be evaluated
    /// against it (design §15: attestation is fetched on demand).
    pub(super) fn take_archive_reply(
        &mut self,
        from: Keyhash,
        bytes: &[u8],
    ) -> Result<usize, String> {
        use rhtn_archive::walk::{BatchEnd, verify_batch_bounded};
        let reply = rhtn_archive::chain::ArchiveReply::decode(bytes)?;
        let Some(fetch) = self.fetching.get(&from).cloned() else {
            return Err("no fetch outstanding with this party".into());
        };
        if reply.nonce != fetch.nonce {
            return Err("reply does not carry the nonce of the fetch".into());
        }
        // **the batch is verified as the DAG it is** (`wire-format.md`
        // §7.9): every record reachable from the frontier, on every branch
        // of a merge, with the chronology an earlier page established
        // carried into this one.  A head this client did not name
        // constrains the first record not at all, the holder's-newest case
        let v = verify_batch_bounded(&from, &fetch.frontier, &fetch.bounds, &reply, &self.known);
        // **nothing lands until the whole batch stands.**  A reply whose
        // verified prefix is followed by a record the frontier does not
        // name is a refused reply, and a refused reply leaves no durable
        // state behind it (`wire-format.md` §7.9)
        for (rec, (_, status)) in v.verified.iter().zip(v.signatures.iter()) {
            if !matches!(status, rhtn_archive::record::SigStatus::Verified) {
                self.fetching.remove(&from);
                return Err(format!("record {} does not verify", hex8(&rec.txid)));
            }
        }
        if let BatchEnd::Mismatch { why, .. } = &v.end {
            self.fetching.remove(&from);
            return Err(format!("the batch does not verify: {why}"));
        }
        let mut kept = 0;
        for rec in &v.verified {
            self.store.records.insert(rec.txid, rec.bytes.clone());
            kept += 1;
        }
        // more remain: the reply's frontier is what this page named and did
        // not return, and the next request asks for exactly that, under a
        // fresh nonce and the bounds this page owes
        match (&v.end, reply.more) {
            (BatchEnd::Unfetched { continue_from, .. }, true) => {
                let frontier = if reply.frontier.is_empty() {
                    vec![*continue_from]
                } else {
                    reply.frontier.clone()
                };
                let nonce = self.nonce();
                let req = rhtn_archive::chain::ArchiveRequest {
                    subject: from,
                    frontier: frontier.clone(),
                    max_records: fetch.max,
                    stop_before: None,
                    nonce,
                };
                self.fetching.insert(
                    from,
                    Fetch {
                        nonce,
                        frontier,
                        bounds: v.bounds.clone(),
                        max: fetch.max,
                    },
                );
                if let Ok(msgs) =
                    self.send_payload(from, payload::KIND_ARCHIVE_REQUEST, &req.encode())
                {
                    self.outbox.extend(msgs);
                }
            }
            _ => {
                self.fetching.remove(&from);
            }
        }
        Ok(kept)
    }

    /// Routine maintenance: a witness's matured signature, what the
    /// outbox holds, what went unanswered, and a node key for whatever
    /// still waits on one.
    pub fn maintain(&mut self) -> Vec<Msg> {
        let now = self.now_s();
        // **a witness's window maturing is an event with nothing to
        // announce it** [author, 2026-10-21]: the body was shown and held,
        // the proposer has sent what it had, and only this clock moves.
        // Signed before the outbox is taken, so the leg goes up with it
        self.sign_matured();
        // anything made since the last carry goes up with the routine
        // traffic, so a record whose own carry was missed is not stranded
        let mut out = self.outbox();
        out.extend(self.resend_unanswered(now));
        out.extend(self.retry_node_keys(now));
        out.extend(self.sweep_again(now));
        out
    }

    /// How often the swept population's node keys are fetched again, in
    /// seconds: a node's rotation as shipped (design §14.2.4.3), which a
    /// node may set otherwise and which this client cannot see.
    pub const NODE_KEY_SWEEP_S: u64 = 86_400;

    /// **The last attach's population swept again**, once its sweep is
    /// [`Self::NODE_KEY_SWEEP_S`] old.
    pub(super) fn sweep_again(&mut self, now: u64) -> Vec<Msg> {
        let (population, at) = &self.swept;
        if population.is_empty() || now.saturating_sub(*at) < Self::NODE_KEY_SWEEP_S {
            return Vec::new();
        }
        let population = population.clone();
        self.sweep(&population)
    }

    /// The interval before a node key a message waits on is first asked
    /// for again, in seconds; it doubles after each ask.
    pub const NODE_KEY_RETRY_FIRST_S: u64 = 10;
    /// The longest that interval grows to, in seconds.
    pub const NODE_KEY_RETRY_CEILING_S: u64 = 15 * 60;

    /// **A message waiting on a node key is retried, less often the longer
    /// it waits** [author, 2026-11-23]: a fetch nobody answered leaves it
    /// here, and nothing else asks again until the next send to the same
    /// recipient. First due [`Self::NODE_KEY_RETRY_FIRST_S`] after it is
    /// seen waiting, then at doubling intervals up to
    /// [`Self::NODE_KEY_RETRY_CEILING_S`]; a recipient nothing waits for
    /// any more is forgotten.
    pub(super) fn retry_node_keys(&mut self, now: u64) -> Vec<Msg> {
        let waiting: BTreeSet<Keyhash> = self
            .payload
            .pending
            .iter()
            .filter(|(_, w)| !w.is_empty())
            .map(|(to, _)| *to)
            .collect();
        self.key_retry.retain(|to, _| waiting.contains(to));
        let mut again = Vec::new();
        for to in waiting {
            match self.key_retry.get_mut(&to) {
                None => {
                    let first = Self::NODE_KEY_RETRY_FIRST_S;
                    self.key_retry.insert(to, (now + first, first));
                }
                Some((due, interval)) if now >= *due => {
                    *interval = (*interval * 2).min(Self::NODE_KEY_RETRY_CEILING_S);
                    *due = now + *interval;
                    again.push(to);
                }
                Some(_) => {}
            }
        }
        if again.is_empty() {
            Vec::new()
        } else {
            vec![Msg::NodeKeyRequest(again)]
        }
    }

    /// Everything addressing `to` needs that this client can answer from
    /// its own state (`wire-format.md` §7.7.2): who serves it, and — only
    /// where that is not held — the infrastructure a resolution could be
    /// asked of.
    ///
    /// **The identities are added here**, because the horizon holds
    /// positions and addresses and this holds the key material that binds
    /// a dial (`wire-format.md` §9.1).  A node whose identity this client
    /// does not hold is still named: a resolution reply may carry its
    /// material, which is what §7.7.3's optional field is for.
    pub fn reach_for(&self, to: &Keyhash) -> Reach {
        self.reach_with(to, self.upstream_preferred(to))
    }

    /// **The last subnet a message of theirs came by, where they still
    /// have an address there** [author, 2026-11-11]; the walk across every
    /// address otherwise.
    pub(super) fn upstream_preferred(&self, to: &Keyhash) -> Upstream {
        match self.payload.last_from.get(to) {
            Some(anchor) => match self.horizon.upstream_of_in(to, anchor) {
                Upstream::Unknown => self.horizon.upstream_of(to),
                u => u,
            },
            None => self.horizon.upstream_of(to),
        }
    }

    /// **Every address the peer is known at, reached** — a first message
    /// *"floods every subnet known for that recipient"* [author,
    /// 2026-11-11]; once a message of theirs has arrived, the one it came
    /// by. One entry per distinct node, since two addresses served by one
    /// node are one carry.
    pub fn reaches_for(&self, to: &Keyhash) -> Vec<Reach> {
        if self.payload.last_from.contains_key(to) {
            return vec![self.reach_for(to)];
        }
        let found = self.horizon.upstreams_of(to);
        if found.is_empty() {
            return vec![self.reach_for(to)];
        }
        let mut nodes = std::collections::BTreeSet::new();
        found
            .into_iter()
            .filter_map(|(_, u)| {
                if let Upstream::Known { node, .. } = &u
                    && !nodes.insert(*node)
                {
                    return None;
                }
                Some(self.reach_with(to, u))
            })
            .collect()
    }

    /// **A message from `from` arrived on the attachment to `via`**: the
    /// subnet that node serves this client under is where the next message
    /// to them goes [author, 2026-11-11]. Where one node serves several of
    /// this client's addresses, the one `from` has a place in breaks the
    /// tie, the first otherwise; a node serving none of them records
    /// nothing.
    pub fn record_arrival(&mut self, from: Keyhash, via: &Keyhash) {
        tracing::debug!(target: "pay", from = %id8(&from), via = %id8(via), "pay.arrival");
        let anchors: Vec<Keyhash> = self
            .payload
            .serving_at
            .iter()
            .filter(|(_, n)| *n == via)
            .map(|(a, _)| *a)
            .collect();
        let chosen = match anchors.as_slice() {
            [] => return,
            [one] => *one,
            many => {
                let theirs: Vec<Keyhash> = self
                    .horizon
                    .places_of(&from)
                    .iter()
                    .map(|p| p.anchor)
                    .collect();
                many.iter()
                    .copied()
                    .find(|a| theirs.contains(a))
                    .unwrap_or(many[0])
            }
        };
        self.payload.last_from.insert(from, chosen);
    }

    /// **This client's address under `anchor` is served by `node`** — a tab
    /// opened [author, 2026-11-11], written where an invitation into that
    /// subnet named the node, or where the one position this client holds
    /// is attached through.
    pub fn serve_at(&mut self, anchor: Keyhash, node: Keyhash) {
        self.payload.serving_at.insert(anchor, node);
        self.payload.attachments.insert(node);
    }

    /// **The session with `node` landed at `addresses`**: what the adaptors
    /// say once an attach succeeds, so [`Client::reach_for`] can name the
    /// serving node as a party to ask where nothing nearer the target is
    /// held (`wire-format.md` §7.7.1).
    pub fn attached_through(&mut self, node: Keyhash, addresses: Vec<String>) {
        self.attached_through.insert(node, addresses);
    }

    /// **What `node` said placed this identity**, at attach
    /// (`wire-format.md` §8.2 field 7, design §23.3): the adoption both
    /// signed, or nothing. Kept where it is an adoption of this identity
    /// by that node and its signatures verify, so the node is believed
    /// about nothing its signers did not sign; nothing said drops what
    /// was held from it, a party that left being no longer there. Either
    /// way the positions are folded again. Err names why a placement was
    /// not kept, and what was held stays.
    ///
    /// **And under a patron that runs no node, from the node serving this
    /// identity** [author, 2026-11-25]: `serving` is that node having
    /// answered the attach as the one this identity is served by, and an
    /// adoption naming another patron is taken from no other. It is kept
    /// once both signatures verify, which waits where the patron's
    /// material has not come ([`Client::take_propagated`]). Such a one is
    /// dropped when the node says nothing and no longer answers as
    /// serving; while it does, its silence says nothing.
    pub fn placed_by(
        &mut self,
        node: Keyhash,
        placement: Option<Vec<u8>>,
        serving: bool,
    ) -> Result<(), String> {
        let Some(bytes) = placement else {
            self.placement_waiting.remove(&node);
            let above = self
                .store
                .placements
                .get(&node)
                .is_some_and(|b| placing_patron(b) != Some(node));
            if above && serving {
                return Ok(());
            }
            if self.store.placements.remove(&node).is_some() {
                self.adopt_own_positions();
            }
            return Ok(());
        };
        let rec = Record::parse(&bytes).map_err(|e| e.to_string())?;
        let patron = rec.field_hash(2);
        if rec.tx_type != TYPE_ADOPTION
            || rec.field_hash(1) != Some(self.keyhash())
            || !(patron == Some(node) || (serving && patron.is_some()))
        {
            return Err(
                "not an adoption of this identity by that node, or under it by a node serving it"
                    .into(),
            );
        }
        match verify::envelope(&self.known, &bytes) {
            Ok(_) => {}
            Err(verify::Failure::MissingKey(_)) if patron != Some(node) => {
                tracing::info!(target: "attach", node = %crate::diag::id8(&node), "attach.placement_waits");
                self.placement_waiting.insert(node, bytes);
                return Ok(());
            }
            Err(e) => return Err(e.to_string()),
        }
        self.placement_waiting.remove(&node);
        if self.store.placements.get(&node) != Some(&bytes) {
            self.store.placements.insert(node, bytes);
            self.adopt_own_positions();
            match self.default_profile_if_absent() {
                Ok(msgs) => self.outbox.extend(msgs),
                Err(e) => {
                    tracing::warn!(target: "cer", ?e, "the default alias could not be published")
                }
            }
        }
        Ok(())
    }

    /// **A node agreed to**: an invitation taken, an instance enrolled or
    /// launched. Kept with the addresses the agreement named, which is
    /// what the next start attaches to [review, 2026-11-13].
    pub fn agree_to(&mut self, node: Keyhash, addresses: Vec<String>) {
        self.payload.agreed.insert(node, addresses);
    }

    /// An agreement withdrawn: the node is not attached to at the next start.
    pub fn disagree(&mut self, node: &Keyhash) {
        self.payload.agreed.remove(node);
        self.forget_carried(node);
    }

    /// **The material a meeting carried for `node` goes with the last of
    /// the invitation and the agreement** ([`PayloadState::carried`]).
    pub(crate) fn forget_carried(&mut self, node: &Keyhash) {
        if !self.payload.agreed.contains_key(node) && !self.payload.relocations.contains_key(node) {
            self.payload.carried.remove(node);
        }
    }

    /// Every node agreed to, with its addresses, in key order.
    pub fn agreed(&self) -> Vec<(Keyhash, Vec<String>)> {
        self.payload
            .agreed
            .iter()
            .map(|(n, a)| (*n, a.clone()))
            .collect()
    }

    /// **Every infrastructure instance this identity administers**, in key
    /// order (`ClientStore::operator_instances`), omitting bare pre-enrolment
    /// host-key stubs that have not been remembered as an instance yet.
    pub fn operator_instances(&self) -> Vec<rhtn_model::OperatorInstance> {
        self.store
            .operator_instances
            .values()
            .filter(|i| {
                !i.label.is_empty()
                    || !i.provider.is_empty()
                    || i.subnet.is_some()
                    || !i.endpoint.is_empty()
                    || i.unassigned
            })
            .cloned()
            .collect()
    }

    /// Locate the existing key in `store.operator_instances` for `at`,
    /// matching `at` verbatim first and falling back to host-part equality
    /// (`"1.2.3.4"` ↔ `"1.2.3.4:7449"`).
    ///
    /// **Why host-part fallback is required** [bench, 2026-11-30]: a launched
    /// instance's surface is keyed by bare IP (`"1.2.3.4"`), whereas older
    /// records and typed enrolments may carry `:7449`, and `host_key` /
    /// `agreed` lookups may supply either form. Resolving both to the same
    /// row prevents duplicate rows and missed host-key pins.
    fn find_operator_instance_key(&self, at: &str) -> Option<String> {
        if self.store.operator_instances.contains_key(at) {
            return Some(at.to_string());
        }
        let target = host_part(at);
        if target.is_empty() {
            return None;
        }
        self.store
            .operator_instances
            .keys()
            .find(|k| host_part(k) == target)
            .cloned()
    }

    /// **Record or update one operator instance row**, preserving any pinned
    /// `host_key`, pending `token`, or `visited_ms` already held for `at`
    /// (or a host-matching key) where the incoming record leaves them unset.
    pub fn remember_operator_instance(&mut self, mut instance: rhtn_model::OperatorInstance) {
        if let Some(prev_key) = self.find_operator_instance_key(&instance.at)
            && let Some(prev) = self.store.operator_instances.remove(&prev_key)
        {
            if instance.host_key.is_none() {
                instance.host_key = prev.host_key;
            }
            if instance.token.is_none() {
                instance.token = prev.token;
            }
            if instance.visited_ms == 0 {
                instance.visited_ms = prev.visited_ms;
            }
        }
        self.store
            .operator_instances
            .insert(instance.at.clone(), instance);
    }

    /// Pinned SSH host key line for `at`, if any.
    pub fn operator_host_key(&self, at: &str) -> Option<&str> {
        let key = self.find_operator_instance_key(at)?;
        self.store
            .operator_instances
            .get(&key)
            .and_then(|i| i.host_key.as_deref())
    }

    /// Pin the SSH host key line for `at` inside the instance's single row.
    pub fn pin_operator_host_key(&mut self, at: &str, host_key: String) {
        let key = self
            .find_operator_instance_key(at)
            .unwrap_or_else(|| at.to_string());
        let entry = self
            .store
            .operator_instances
            .entry(key.clone())
            .or_insert_with(|| rhtn_model::OperatorInstance {
                at: key,
                ..Default::default()
            });
        entry.host_key = Some(host_key);
    }

    /// Pending enrolment token for `at`, if any.
    pub fn operator_token(&self, at: &str) -> Option<&str> {
        let key = self.find_operator_instance_key(at)?;
        self.store
            .operator_instances
            .get(&key)
            .and_then(|i| i.token.as_deref())
    }

    /// Set or clear the pending enrolment token on `at`'s row.
    pub fn set_operator_token(&mut self, at: &str, token: Option<String>) {
        if let Some(tok) = token {
            let key = self
                .find_operator_instance_key(at)
                .unwrap_or_else(|| at.to_string());
            let entry = self
                .store
                .operator_instances
                .entry(key.clone())
                .or_insert_with(|| rhtn_model::OperatorInstance {
                    at: key,
                    ..Default::default()
                });
            entry.token = Some(tok);
        } else if let Some(key) = self.find_operator_instance_key(at)
            && let Some(entry) = self.store.operator_instances.get_mut(&key)
        {
            entry.token = None;
        }
    }

    /// Last upkeep visit timestamp (ms since epoch) for `at`, or `0`.
    pub fn operator_visited(&self, at: &str) -> u64 {
        let Some(key) = self.find_operator_instance_key(at) else {
            return 0;
        };
        self.store
            .operator_instances
            .get(&key)
            .map_or(0, |i| i.visited_ms)
    }

    /// Record the last upkeep visit timestamp (ms since epoch) on `at`'s row.
    pub fn set_operator_visited(&mut self, at: &str, visited_ms: u64) {
        if let Some(key) = self.find_operator_instance_key(at)
            && let Some(entry) = self.store.operator_instances.get_mut(&key)
        {
            entry.visited_ms = visited_ms;
        }
    }

    /// Record the installed package-runner version on `at`'s row.
    pub fn set_operator_runner(&mut self, at: &str, runner: u32) {
        if let Some(key) = self.find_operator_instance_key(at)
            && let Some(entry) = self.store.operator_instances.get_mut(&key)
        {
            entry.runner = runner;
        }
    }

    /// **Atomically remove every local trace of a destroyed or forgotten
    /// droplet** [bench, 2026-11-30]:
    ///
    /// 1. Removes `at`'s row (and any other row matching its host) from
    ///    `ClientStore::operator_instances` (deleting its subnet link, label,
    ///    provider/remote_id, endpoint, SSH host-key pin, pending enrolment
    ///    token, runner version, and upkeep timestamp together).
    /// 2. Drops any `invited` entries pointing at that host.
    /// 3. If this identity's own serving-node agreement (`payload.agreed[me]`)
    ///    points at that host, withdraws it (`self.disagree(&me)`) so nothing
    ///    can re-dial a destroyed IP.
    ///
    /// Returns `true` when `self.disagree(&me)` fired so the caller can also
    /// detach any live QUIC session to `me`.
    pub fn forget_operator_instance(&mut self, at: &str) -> bool {
        let removed = self
            .find_operator_instance_key(at)
            .and_then(|k| self.store.operator_instances.remove(&k));
        let host = host_part(at).to_string();
        let ep_host = removed
            .as_ref()
            .filter(|i| !i.endpoint.is_empty())
            .map(|i| host_part(&i.endpoint).to_string());
        let matches = |addr: &str| {
            let h = host_part(addr);
            (!host.is_empty() && h == host)
                || ep_host
                    .as_deref()
                    .is_some_and(|eh| !eh.is_empty() && h == eh)
        };
        self.store.operator_instances.retain(|k, _| !matches(k));
        self.store.invited.retain(|_, v| !matches(v));
        let me = self.keyhash();
        let agreed_matches = self
            .payload
            .agreed
            .get(&me)
            .is_some_and(|addrs| addrs.iter().any(|a| matches(a)));
        if agreed_matches {
            self.disagree(&me);
            true
        } else {
            false
        }
    }

    /// Last node address `who` was invited to, if any.
    pub fn invited_to(&self, who: &Keyhash) -> Option<&str> {
        self.store.invited.get(who).map(String::as_str)
    }

    /// Record that `who` has been invited to `at`.
    pub fn remember_invited(&mut self, who: Keyhash, at: String) {
        self.store.invited.insert(who, at);
    }

    /// **The addresses to dial a node at**: the ones given, no address
    /// twice, and **none for a node this client may not use**
    /// ([`Client::node_usable`]).
    ///
    /// **Not where the horizon says it answers now** [author, 2026-11-16:
    /// "Verify, then wait"]: a node is served from at an address the
    /// person agreed to, and a move reaches them as an invitation they
    /// accept ([`crate::relocation`]). An endpoint record at a new address
    /// moved the dial before this, unasked.
    pub fn dial_order(&self, node: &Keyhash, agreed: &[String]) -> Vec<String> {
        if !self.node_usable(node) {
            return Vec::new();
        }
        let mut out: Vec<String> = Vec::new();
        for a in agreed {
            if !out.contains(a) {
                out.push(a.clone());
            }
        }
        out
    }

    /// Every node this client is attached to.
    pub fn attachments(&self) -> Vec<Keyhash> {
        self.payload.attachments.iter().copied().collect()
    }

    /// Each address's serving node, as `(anchor, node)`.
    pub fn serving_at(&self) -> Vec<(Keyhash, Keyhash)> {
        self.payload
            .serving_at
            .iter()
            .map(|(a, n)| (*a, *n))
            .collect()
    }

    /// **The node above `node`, ready to dial** (design §14.1.2) [author,
    /// 2026-11-17]: the horizon's [`crate::horizon::Horizon::above`], with
    /// the key material that binds it where this client holds the
    /// identity. What a failover tries once the serving node's siblings
    /// have not answered.
    pub fn node_above(&self, node: &Keyhash) -> Option<Upstream> {
        let (above, endpoints) = self.horizon.above(node)?;
        let key_material = self
            .known
            .iter()
            .find(|i| i.keyhash == above)
            .map(|i| i.key_material());
        Some(Upstream::Known {
            node: above,
            endpoints,
            key_material,
        })
    }

    /// The anchor of the subnet the last message from `peer` came by.
    pub fn last_from(&self, peer: &Keyhash) -> Option<Keyhash> {
        self.payload.last_from.get(peer).copied()
    }

    pub(super) fn reach_with(&self, to: &Keyhash, found: Upstream) -> Reach {
        let binds = |node: &Keyhash| {
            self.known
                .iter()
                .find(|i| i.keyhash == *node)
                .map(|i| i.key_material())
        };
        let upstream = match found {
            Upstream::Known {
                node,
                endpoints,
                key_material: _,
            } => {
                let key_material = binds(&node);
                Upstream::Known {
                    node,
                    endpoints,
                    key_material,
                }
            }
            // **a contact's locator is a position to route by**
            // (`light-client-requirements.md` §4.3; design §12.3 Case 1):
            // where the horizon holds nothing of the party, what they or
            // an introducer last said of where they sit is what a
            // resolution is made of
            Upstream::Unknown => match self
                .store
                .contacts
                .get(to)
                .and_then(|c| c.locator.as_deref())
                .and_then(|sl| rhtn_archive::locator::SignedLocator::parse(sl).ok())
            {
                Some(sl) => Upstream::Position {
                    anchor: sl.locator.anchor,
                    path: sl.locator.path,
                    nibbles: sl.locator.nibbles,
                },
                None => Upstream::Unknown,
            },
            other => other,
        };
        // only a bare position needs somebody asked, and nothing is
        // prepared for the other two cases
        let ask: Vec<Askable> = match &upstream {
            Upstream::Position { anchor, .. } => {
                let mut out: Vec<Askable> = self
                    .horizon
                    .reachable_infra()
                    .into_iter()
                    .map(|(node, endpoints)| Askable {
                        key_material: binds(&node),
                        node,
                        endpoints,
                    })
                    .collect();
                // **the anchor's own address, where the contacts hold one**
                // (design §12.3 Case 1 step 2: "Bob looks up `anchor` in
                // his local table for an address to start from — his
                // contacts"). The horizon keeps endpoints for its own
                // neighbourhood alone, so an anchor further off is here or
                // nowhere, and a client with no node of its own has only
                // this [2026-10-13]. First, because it is the step the
                // design starts the walk at.
                if let Some(c) = self.store.contacts.get(anchor)
                    && !out.iter().any(|a| a.node == *anchor)
                {
                    // what it published first, then what a referral said
                    // of it: signed before asserted
                    let published = c
                        .endpoint_record
                        .as_deref()
                        .and_then(|b| rhtn_archive::endpoint::EndpointRecord::parse(b).ok())
                        .map(|r| r.endpoints)
                        .unwrap_or_default();
                    let endpoints: Vec<Vec<u8>> = published
                        .into_iter()
                        .chain(c.heard.iter().cloned())
                        .collect();
                    if !endpoints.is_empty() {
                        out.insert(
                            0,
                            Askable {
                                node: *anchor,
                                endpoints,
                                key_material: binds(anchor),
                            },
                        );
                    }
                }
                // **and the nodes serving this client, last** (`wire-format.md`
                // §7.7.1): the serving node is "the one socket a light
                // client certainly has, not the only one it may use", and a
                // node holding the anchor in its table resolves on the
                // client's behalf where the client holds no address nearer
                // the target.  Where the horizon named it already it is in
                // place; otherwise at the dial addresses this client agreed
                // to, in the order it dials them
                for node in self.payload.attachments.iter() {
                    if out.iter().any(|a| a.node == *node) {
                        continue;
                    }
                    let mut held: Vec<String> =
                        self.attached_through.get(node).cloned().unwrap_or_default();
                    for a in self.payload.agreed.get(node).into_iter().flatten() {
                        if !held.contains(a) {
                            held.push(a.clone());
                        }
                    }
                    let endpoints: Vec<Vec<u8>> = self
                        .dial_order(node, &held)
                        .iter()
                        .filter_map(|a| point_bytes(a))
                        .collect();
                    if !endpoints.is_empty() {
                        out.push(Askable {
                            node: *node,
                            endpoints,
                            key_material: binds(node),
                        });
                    }
                }
                out
            }
            _ => Vec::new(),
        };
        Reach { upstream, ask }
    }

    /// **Send `bytes` of `kind` to `to`** (design §12.6.3, §14.2.2): a
    /// direct message — application payload, kind 0 — always passes the
    /// recipient's node, sealed to the person and to the node's key for
    /// them; anything else takes the direct path where one is held, and is
    /// sealed for the node where none is. Refused where no encryption key
    /// is held for `to`: **a recipient is a contact or is not written to**
    /// [author, 2026-11-20].
    pub fn send_payload(
        &mut self,
        to: Keyhash,
        kind: u64,
        bytes: &[u8],
    ) -> Result<Vec<Msg>, PayloadError> {
        let plain = payload::wrap(kind, bytes);
        let direct = kind != payload::KIND_APPLICATION && self.device.direct.reachable(&to);
        tracing::debug!(
            target: "pay",
            kind = crate::diag::kind_name(kind),
            to = %id8(&to),
            bytes = bytes.len(),
            path = if direct { "direct" } else { "sealed" },
            "pay.send"
        );
        if direct {
            return Ok(vec![Msg::Payload { to, bytes: plain }]);
        }
        self.reseal(to, plain)
    }

    /// **Seal `plain` for `to`'s node**, or hold it until a node key is: a
    /// message the direct path could not carry, or one refused for a stale
    /// node key, comes back here. What waits for a key goes in the order it
    /// waited.
    pub fn reseal(&mut self, to: Keyhash, plain: Vec<u8>) -> Result<Vec<Msg>, PayloadError> {
        if self.encryption_key_of(&to).is_none() {
            return Err(PayloadError::NoEncryptionKey);
        }
        if self.payload.secret.is_none() {
            return Err(PayloadError::NoSecret);
        }
        let waiting = !self.payload.pending.get(&to).is_none_or(Vec::is_empty);
        self.payload.pending.entry(to).or_default().push(plain);
        if waiting || !self.payload.node_keys.contains_key(&to) {
            // one fetch for whatever waits: asked again at each send, since
            // a fetch that met nobody leaves nothing else to ask it
            return Ok(vec![Msg::NodeKeyRequest(vec![to])]);
        }
        self.seal_waiting(&to)
    }

    /// The node key held for `to` is stale: a submission sealed to it was
    /// refused (`wire-format.md` §7.8). Dropped, so the next fetch is of
    /// the newest.
    pub fn node_key_refused(&mut self, to: &Keyhash) {
        self.payload.node_keys.remove(to);
    }

    /// Everything waiting for `to`, sealed under the node key held for it.
    pub(super) fn seal_waiting(&mut self, to: &Keyhash) -> Result<Vec<Msg>, PayloadError> {
        let Some(node_key) = self.payload.node_keys.get(to).cloned() else {
            return Ok(Vec::new());
        };
        let their = self
            .encryption_key_of(to)
            .ok_or(PayloadError::NoEncryptionKey)?;
        let waiting = self.payload.pending.remove(to).unwrap_or_default();
        let me = self.keyhash();
        let alias = self.seal_alias();
        // a client that has never attached and whose positions never
        // moved has refreshed nothing: what it can say of itself is
        // composed here, so its first message is attributed too
        if self.payload.card.is_none() {
            self.refresh_card();
        }
        let card = (!self.payload.heard_from.contains(to))
            .then(|| self.payload.card.clone())
            .flatten();
        let random = self.device.random.clone();
        let mut fresh = |out: &mut [u8]| random.fill(out);
        let secret = self.payload.secret.as_ref().ok_or(PayloadError::NoSecret)?;
        let from = payload::Sender {
            keyhash: &me,
            secret,
            alias: &alias,
            card: card.as_deref(),
        };
        let mut out = Vec::with_capacity(waiting.len());
        for plain in waiting {
            let (kind, bytes) = payload::unwrap(&plain).map_err(PayloadError::Malformed)?;
            let sealed = payload::seal_to(&from, to, &their, &node_key, kind, &bytes, &mut fresh)?;
            out.push(Msg::Sealed {
                to: *to,
                sealed,
                plain,
            });
        }
        Ok(out)
    }

    /// **The node keys a node answered with** (`wire-format.md` §7.8), for
    /// the `recipients` it was asked about in that order: each verified
    /// under `node` and naming the recipient asked about and that node,
    /// held to seal with, and what was waiting for it sealed now.
    pub fn take_node_key_reply(
        &mut self,
        node: &Keyhash,
        recipients: &[Keyhash],
        reply: &[u8],
    ) -> Vec<Msg> {
        use rhtn_archive::node_key::{NodeKey, NodeKeyReply, decode_batch_reply};
        let replies = match recipients.len() {
            1 => NodeKeyReply::decode(reply).map(|r| vec![r]),
            _ => decode_batch_reply(reply),
        };
        let Ok(replies) = replies else {
            tracing::warn!(target: "pay", node = %id8(node), "pay.node_key.unreadable");
            return Vec::new();
        };
        let mut out = Vec::new();
        for (to, r) in recipients.iter().zip(replies) {
            let Ok(bytes) = r.outcome else { continue };
            let Ok(key) = NodeKey::parse(&bytes) else {
                continue;
            };
            let ids = Delegated {
                ids: &self.known,
                horizon: &self.horizon,
            };
            if key.fields.recipient != *to || key.fields.node != *node || key.verify(&ids).is_err()
            {
                tracing::warn!(target: "pay", to = %id8(to), node = %id8(node), "pay.node_key.refused");
                continue;
            }
            self.payload.node_keys.insert(
                *to,
                payload::NodeKeyHeld {
                    node: *node,
                    n: key.fields.n,
                    public: Box::new(key.fields.public),
                },
            );
            match self.seal_waiting(to) {
                Ok(m) => out.extend(m),
                Err(why) => tracing::warn!(target: "pay", to = %id8(to), %why, "pay.seal.refused"),
            }
        }
        out
    }

    /// The encryption key held for `who`, verified under its material.
    pub(super) fn encryption_key_of(
        &self,
        who: &Keyhash,
    ) -> Option<rhtn_crypto::verify::EncryptionKey> {
        let raw = self.store.contacts.get(who)?.encryption_key.as_deref()?;
        rhtn_crypto::verify::encryption_key(&self.known[..], raw).ok()
    }

    /// The alias a sealed message carries (`wire-format.md` §7.8.1),
    /// display only: the one this client published for a subnet it is in,
    /// or the start of its keyhash where it has published none.
    pub(super) fn seal_alias(&self) -> String {
        self.store
            .profiles
            .values()
            .find_map(|b| parse_own_profile(b))
            .map(|p| p.alias)
            .unwrap_or_else(|| hex8(&self.keyhash()))
    }

    /// **The identity's encryption secrets, handed over in a pairing**
    /// (`wire-format.md` §14.3.3): a device holding no seed opens what is
    /// sealed to the person, and authenticates what it sends, with these.
    pub fn take_encryption_secrets(&mut self, kem_seed: &[u8; 32], auth: &[u8; 32]) {
        self.payload.secret = Some(rhtn_crypto::seal::EncryptionSecret::from_secrets(
            kem_seed, auth,
        ));
        self.payload.secret_handed = true;
    }

    /// **The two secrets to hand a paired device** (`wire-format.md`
    /// §14.3.3): the X-Wing seed and the authentication key, on the device
    /// that holds them.
    pub fn encryption_secrets(&self) -> Option<([u8; 32], zeroize::Zeroizing<[u8; 32]>)> {
        let s = self.payload.secret.as_ref()?;
        Some((*s.kem_seed(), s.auth_secret()))
    }

    /// **A further node attached to** — a tab beside the one `attach` took
    /// as the session the single-session shell holds [author, 2026-11-11].
    /// What it publishes there: the profiles, so a peer in that subnet
    /// fetching from its node finds this client.
    pub fn attach_tab(&mut self, node: Keyhash) -> Vec<Msg> {
        self.asked_profiles.clear();
        self.note_attachment(node);
        if let Some(id) = self.known.iter().find(|k| k.keyhash == node).cloned() {
            self.contact(&id, crate::contacts::How::Infra, true);
        }
        self.outbox.retain(|m| !matches!(m, Msg::PublishProfile(_)));
        if let Err(e) = self.default_profile_if_absent() {
            tracing::warn!(target: "cer", ?e, "the default alias could not be published");
        }
        self.refreshed_profiles()
    }

    /// A tab's session failed over to a sibling: every address served by
    /// `from` is served by `to` now.
    pub fn moved_tab(&mut self, from: Keyhash, to: Keyhash) {
        self.payload.attachments.remove(&from);
        self.payload.attachments.insert(to);
        for n in self.payload.serving_at.values_mut() {
            if *n == from {
                *n = to;
            }
        }
    }

    /// A tab closed: the node leaves the set and serves no address here.
    pub fn detached_from(&mut self, node: &Keyhash) {
        self.payload.attachments.remove(node);
        self.payload.serving_at.retain(|_, n| n != node);
    }

    /// An attachment made: the node joins the set, and where this client
    /// holds exactly one position it is that address's node — the bench's
    /// shape, and a device joined to one subnet; several positions are told
    /// their node by the invitation that named it ([`Self::serve_at`]).
    pub(super) fn note_attachment(&mut self, serving: Keyhash) {
        self.payload.attachments.insert(serving);
        let mine: Vec<Keyhash> = self.positions.values().map(|l| l.anchor).collect();
        if let [anchor] = mine.as_slice() {
            self.payload.serving_at.insert(*anchor, serving);
        } else {
            for anchor in mine {
                if anchor == serving {
                    self.payload.serving_at.insert(anchor, serving);
                }
            }
        }
    }

    /// On the ceremony device: delegate to a transport key another device
    /// of mine minted, for one 48-hour window from `not_before`
    /// (`wire-format.md` §8.2).
    pub fn delegate(&self, key: &[u8; 32], not_before: u64) -> Result<Vec<u8>, Abort> {
        Ok(rhtn_crypto::delegation::issue(
            self.signer()?,
            key,
            not_before,
        ))
    }

    /// **Whether `credential` is a delegation this identity signed**, and
    /// what it delegates: the transport key and the window
    /// (`wire-format.md` §8.2). What a renewal checks before it signs the
    /// next run [author, 2026-11-28]: only over a key this identity has
    /// already signed for, from where that credential ends. Nothing where
    /// the bytes are not a delegation or the signature is not this
    /// identity's.
    #[must_use]
    pub fn own_delegation(&self, credential: &[u8]) -> Option<rhtn_crypto::verify::Delegation> {
        let d = verify::delegation(std::slice::from_ref(&self.public), credential).ok()?;
        (d.keyhash == self.keyhash()).then_some(d)
    }

    /// A run of `count` contiguous delegations from `start`: what an
    /// instance or a desktop is provisioned with
    /// (`infra-client-requirements.md` §7).
    pub fn delegate_run(
        &self,
        key: &[u8; 32],
        start: u64,
        count: usize,
    ) -> Result<Vec<Vec<u8>>, Abort> {
        Ok(rhtn_crypto::delegation::issue_run(
            self.signer()?,
            key,
            start,
            count,
        ))
    }

    /// **An endpoint record for an instance of this operator's**
    /// (`infra-client-requirements.md` §4.4): the signature is the
    /// operator's and the instance holds no seed to make its own, so this
    /// is a thing the client signs and hands over. `wire-format.md` §7.6
    /// publishes one for infrastructure only, which is what makes it the
    /// statement that its subject is infrastructure.
    /// The points arrive **already encoded**, which is what keeps this
    /// crate clear of the transport: what a point is belongs there, and
    /// signing a record over one does not need to know.
    pub fn endpoint_record(
        &self,
        points: &[Vec<u8>],
        seqno: rhtn_archive::tx::Seqno,
    ) -> Result<Vec<u8>, Abort> {
        Ok(rhtn_archive::endpoint::endpoint_record(
            self.signer()?,
            points,
            seqno,
        ))
    }

    /// **The series an endpoint record or anchor entry must carry for an
    /// instance serving `subnet`** (`wire-format.md` §7.6): the
    /// relationship line's own, since there is **one record per patron
    /// relationship** and a record's series "is unprovable in the other
    /// relationship's subnet". `None` names the subnet under this
    /// client's own key.
    ///
    /// Refused where this client holds no position there: an operator
    /// cannot claim an address in a subnet it is not in. **And refused for
    /// the line under its own key while that key roots no subnet**
    /// ([`Abort::Unassigned`]): an instance launched then is unassigned,
    /// and its records wait for the subnet its operator chooses.
    pub fn line_in(&self, subnet: Option<Txid>) -> Result<u32, Abort> {
        let pos = match subnet {
            Some(s) => self.position_in(&s).ok_or(Abort::NoRelationship(s))?,
            None if self.root_subnet.is_none() => return Err(Abort::Unassigned),
            None => self.own_position(),
        };
        Ok(pos.seqno.series)
    }

    /// An endpoint record for an instance serving `subnet`, on that
    /// line's series (`wire-format.md` §7.6).
    pub fn endpoint_record_in(
        &self,
        subnet: Option<Txid>,
        points: &[Vec<u8>],
        counter: u32,
    ) -> Result<Vec<u8>, Abort> {
        let seqno = rhtn_archive::tx::Seqno {
            series: self.line_in(subnet)?,
            counter,
        };
        self.endpoint_record(points, seqno)
    }

    /// An anchor entry for the same instance, on the same line.
    pub fn anchor_entry_in(
        &self,
        subnet: Option<Txid>,
        points: &[Vec<u8>],
        subtree_size: u64,
        counter: u32,
    ) -> Result<Vec<u8>, Abort> {
        let seqno = rhtn_archive::tx::Seqno {
            series: self.line_in(subnet)?,
            counter,
        };
        self.anchor_entry(points, subtree_size, seqno)
    }

    /// **An anchor entry for the same instance**, claiming a subtree of
    /// `subtree_size`, and signed by the same operator for the same
    /// reason.
    pub fn anchor_entry(
        &self,
        points: &[Vec<u8>],
        subtree_size: u64,
        seqno: rhtn_archive::tx::Seqno,
    ) -> Result<Vec<u8>, Abort> {
        Ok(rhtn_archive::endpoint::anchor_entry(
            self.signer()?,
            points,
            subtree_size,
            seqno,
        ))
    }

    /// **What arrived on the direct path from `from`** (`wire-format.md`
    /// §7.10.1): `[kind, bytes]` on a connection authenticated end to end
    /// by both parties' keys, so the transport's peer is the sender and
    /// nothing is opened.
    pub fn receive_payload(&mut self, from: Keyhash, bytes: &[u8]) -> Result<Dispatched, String> {
        let (kind, inner) = payload::unwrap(bytes)?;
        let out = self.dispatch(from, kind, inner);
        tracing::info!(
            target: "pay",
            from = %id8(&from),
            bytes = bytes.len(),
            dispatched = %crate::diag::dispatched(&out),
            "pay.receive.direct"
        );
        Ok(out)
    }

    /// **What `node` delivered** (`wire-format.md` §7.10): opened under this
    /// identity's encryption key and the node's half, refused where it was
    /// opened before, then attributed — **open, then attribute, then
    /// believe** (`light-client-requirements.md` §3). A body whose tag
    /// fails is discarded and shown as nothing; one from a sender this
    /// client holds no introduction for, and which carries none, is
    /// application payload shown unverified and nothing else. The queue
    /// position is collected either way, so the node is not asked for it
    /// again.
    ///
    /// The sender as the message names it, attributed or not, with what it
    /// came to.
    pub fn receive_relayed(
        &mut self,
        node: Keyhash,
        bytes: &[u8],
    ) -> Result<(Keyhash, Dispatched), String> {
        let out = self.receive_relayed_in(node, bytes);
        match &out {
            Ok((_, d)) => tracing::info!(
                target: "pay",
                node = %id8(&node),
                bytes = bytes.len(),
                dispatched = %crate::diag::dispatched(d),
                "pay.receive"
            ),
            Err(why) => tracing::warn!(
                target: "pay",
                node = %id8(&node),
                bytes = bytes.len(),
                %why,
                "pay.error"
            ),
        }
        out
    }

    pub(super) fn receive_relayed_in(
        &mut self,
        node: Keyhash,
        bytes: &[u8],
    ) -> Result<(Keyhash, Dispatched), String> {
        let relayed = rhtn_archive::submission::unrelayed(bytes).ok_or("not a relayed payload")?;
        // collected, whatever it turns out to be: the cursor says what this
        // device holds of the queue and is never moved backwards
        let cursor = self.payload.cursors.entry(node).or_insert(0);
        *cursor = (*cursor).max(relayed.position);
        let me = self.keyhash();
        let secret = self
            .payload
            .secret
            .as_ref()
            .ok_or_else(|| PayloadError::NoSecret.to_string())?;
        let (sealed, body) =
            payload::open_relayed(secret, &me, &node, &relayed).map_err(|e| e.to_string())?;
        if !self.payload.first_opening(&node, sealed.n, sealed.hash()) {
            return Err(PayloadError::Replayed.to_string());
        }
        let from = body.sender;
        // the sender's encryption key: the one held for it, or the one its
        // own card carries, which must name it and verify
        let carried = match &body.card {
            Some(card) => match rhtn_archive::locator::carried_introduction(card) {
                Ok(i) if i.identity.keyhash == from => Some(i),
                _ => return Err("the card carried is not the sender's".into()),
            },
            None => None,
        };
        let their = self
            .encryption_key_of(&from)
            .or_else(|| carried.as_ref().map(|i| i.encryption.clone()));
        let Some(their) = their else {
            // **unverified** [author, 2026-11-19]: shown under the alias,
            // never as the person, and only as application payload — a
            // protocol object from nobody attributable is nothing
            if body.kind != payload::KIND_APPLICATION {
                return Err("a protocol object from an unattributed sender".into());
            }
            return Ok((
                from,
                Dispatched::Unverified {
                    sender: from,
                    alias: body.alias,
                    kind: body.kind,
                    bytes: body.bytes,
                },
            ));
        };
        let secret = self.payload.secret.as_ref().expect("checked above");
        if !payload::tag_verifies(secret, &me, &their, &sealed, &body) {
            return Err(PayloadError::TagFailed.to_string());
        }
        // attributed: the card it carried is taken as a scanned one is,
        // and this client's own stops riding to a party that has written
        // back
        if let Some(card) = &body.card {
            self.take_cold_card(&from, card);
        }
        self.payload.heard_from.insert(from);
        Ok((from, self.dispatch(from, body.kind, body.bytes)))
    }

    /// One attributed message, by its kind (`wire-format.md` §7.10.1).
    pub(super) fn dispatch(&mut self, from: Keyhash, kind: u64, inner: Vec<u8>) -> Dispatched {
        match kind {
            payload::KIND_KEY_GRANT => Dispatched::Grant(self.take_grant(from, &inner)),
            payload::KIND_LATE_RESPONSE => {
                let consented = self.subject.consented_by_ceremony().clone();
                Dispatched::Late(record::take_late_response(
                    &mut self.store,
                    &self.known,
                    &inner,
                    &consented,
                ))
            }
            payload::KIND_CANDIDATES => {
                // the last address this party offered, kept for a dial with
                // no node to ask (`ClientStore::direct_hints`)
                self.store.direct_hints.insert(from, inner.clone());
                Dispatched::Candidates(inner)
            }
            // **a transfer, a patron's person proposing, the other's
            // agreeing and the node's signing** [author, 2026-11-28]: each
            // ask is held for the person it waits on, and what follows an
            // agreement runs here
            payload::KIND_TRANSFER_REQUEST => {
                Dispatched::Transfer(self.take_transfer_request(from, &inner))
            }
            payload::KIND_TRANSFER_GRANT => {
                Dispatched::Transfer(self.take_transfer_grant(from, &inner))
            }
            payload::KIND_TRANSFER_OFFER => {
                Dispatched::Transfer(self.take_transfer_offer(from, &inner))
            }
            payload::KIND_TRANSFER_ACCEPT => {
                Dispatched::Transfer(self.take_transfer_accept(from, &inner))
            }
            payload::KIND_TRANSFER_BODY => {
                Dispatched::Transfer(self.take_transfer_body(from, &inner))
            }
            payload::KIND_TRANSFER_RECORD => {
                Dispatched::Transfer(self.take_transfer_record(from, &inner))
            }
            // the record that makes a peer, from anybody it names
            payload::KIND_PEERING_RECORD => match self.take_peering_record(&from, &inner) {
                Ok(what) => Dispatched::Peer(what),
                Err(why) => Dispatched::Peer(format!("{}: {why}", hex8(&from))),
            },
            // **between peers** (design §6.3): each is taken from a peer
            // and from nobody else, since what a peer holds is the one
            // thing an acquaintance does not get
            payload::KIND_PEER_LOCATOR
            | payload::KIND_BACKUP_DEPOSIT
            | payload::KIND_BACKUP_REQUEST
            | payload::KIND_BACKUP_RETURN
                if !self.peers().contains(&from) =>
            {
                tracing::info!(target: "peer", from = %id8(&from), kind = crate::diag::kind_name(kind), "peer.refused.not_a_peer");
                Dispatched::Peer(format!(
                    "{} sent a peer's message and is not a peer",
                    hex8(&from)
                ))
            }
            payload::KIND_PEER_LOCATOR => match self
                .heard_peer(from)
                .hold_locator(&from, &inner, false)
            {
                Ok(()) => Dispatched::Peer(format!("{}'s current locator is held", hex8(&from))),
                Err(e) => Dispatched::Peer(format!("{}'s locator was refused: {e:?}", hex8(&from))),
            },
            payload::KIND_BACKUP_DEPOSIT => {
                self.heard_peer(from);
                let bytes = inner.len();
                self.store.held_for.insert(from, inner);
                tracing::info!(target: "peer", from = %id8(&from), bytes, "peer.held");
                Dispatched::Peer(format!(
                    "holding {bytes} bytes of backup for {}",
                    hex8(&from)
                ))
            }
            payload::KIND_BACKUP_REQUEST => {
                match self.heard_peer(from).store.held_for.get(&from).cloned() {
                    Some(blob) => {
                        let bytes = blob.len();
                        self.queue_to_peer(from, payload::KIND_BACKUP_RETURN, &blob);
                        tracing::info!(target: "peer", from = %id8(&from), bytes, "peer.returned");
                        Dispatched::Peer(format!(
                            "returned {bytes} bytes of backup to {}",
                            hex8(&from)
                        ))
                    }
                    None => Dispatched::Peer(format!(
                        "{} asked for a backup and none is held",
                        hex8(&from)
                    )),
                }
            }
            payload::KIND_BACKUP_RETURN => {
                match self.heard_peer(from).reconcile_from_peer(&inner) {
                    Ok(r) => Dispatched::Peer(format!(
                        "reconciled with {}: {} record(s), {} contact(s), {} other item(s) taken, {} refused",
                        hex8(&from),
                        r.records,
                        r.contacts,
                        r.other,
                        r.refused
                    )),
                    Err(e) => Dispatched::Peer(format!(
                        "the backup {} returned was not taken: {e}",
                        hex8(&from)
                    )),
                }
            }
            payload::KIND_RESPONSE_COPY => {
                Dispatched::ResponseCopy(self.take_response_copy(&inner))
            }
            payload::KIND_QUERY => Dispatched::Query {
                query: QueryRequest::decode(&inner)
                    .ok()
                    .map(|r| r.query.query_id()),
                outcome: self.take_query(from, &inner),
            },
            payload::KIND_RESPONSE => Dispatched::Response(self.take_response(&inner)),
            payload::KIND_ARCHIVE_REQUEST => self.serve_archive(from, &inner),
            payload::KIND_ARCHIVE_REPLY => {
                Dispatched::Fetched(self.take_archive_reply(from, &inner))
            }
            // the ceremony's conversation and its opening (`wire-format.md`
            // §7.10.1, kinds 9 to 18 and 20 to 25): into the ceremony's own
            // state, as a participant or a witness, with what the step owes
            // in answer put in the outbox.  Kind 19 arranges an adoption
            // and has its own row above
            k @ payload::KIND_CONSENT_REQUEST..=payload::KIND_RECORD
            | k @ payload::KIND_WITNESS_ENGAGEMENT..=payload::KIND_WITNESS_STANDDOWN => {
                Dispatched::Conversation(self.converse_in(from, k, &inner))
            }
            k => Dispatched::Application {
                kind: k,
                bytes: inner,
            },
        }
    }
}

/// The two participants in body order: ascending keyhash.
pub fn participants(a: Keyhash, b: Keyhash) -> [Keyhash; 2] {
    if a < b { [a, b] } else { [b, a] }
}

/// A conversation message as the end-to-end channel carries it
/// (`wire-format.md` §7.10.1): its kind and the bytes of its §7.10.2
/// structure.  `None` for a message that is not the conversation's, which
/// is every one the local exchanges (§14.3), the verifier path, the
/// serving node or the transport carry instead.
///
/// A proposal whose back-pointer lists do not match its signers is not one
/// this client built, and is `None` rather than a body with a signer's
/// list missing.
pub fn conversation_payload(msg: &Msg) -> Option<(u64, Vec<u8>)> {
    use crate::conversation::*;
    Some(match msg {
        Msg::ConsentRequest(q) => (payload::KIND_CONSENT_REQUEST, q.encode()),
        Msg::Consent { query_id, consent } => (
            payload::KIND_CONSENT_REPLY,
            ConsentReply {
                query_id: *query_id,
                consent: consent.clone(),
            }
            .encode(),
        ),
        Msg::WitnessRequest(r) => (payload::KIND_WITNESS_REQUEST, r.encode()),
        Msg::WitnessAnswer(bits) => (
            payload::KIND_WITNESS_ANSWER,
            WitnessAnswer { bits: *bits }.encode(),
        ),
        Msg::Responses(responses) => (
            payload::KIND_GATHERED_RESPONSES,
            GatheredResponses {
                responses: responses.clone(),
            }
            .encode(),
        ),
        Msg::BackPointers(txids) => (
            payload::KIND_BACK_POINTERS,
            BackPointers {
                txids: txids.clone(),
            }
            .encode(),
        ),
        Msg::Proposal(p) => {
            if p.back.len() != p.proposal.signers().len() {
                return None;
            }
            (
                payload::KIND_PROPOSED_BODY,
                ProposedBody {
                    body: p.proposal.body(&p.back),
                    // a presence record's proposal carries its set; the
                    // same kind arranging an adoption or a peering carries
                    // none (`wire-format.md` §7.10.2)
                    set: Some(p.set.clone()),
                }
                .encode(),
            )
        }
        Msg::Signed(reply) => (
            payload::KIND_SIGNING_REPLY,
            SigningReply {
                reply: reply.clone(),
            }
            .encode(),
        ),
        Msg::Record(envelope) => (payload::KIND_RECORD, envelope.clone()),
        Msg::Engagement(e) => (payload::KIND_WITNESS_ENGAGEMENT, e.encode()),
        Msg::Trace(t) => (payload::KIND_EXCHANGE_TRACE, t.encode()),
        Msg::WitnessSet(nominees) => (
            payload::KIND_WITNESS_SET,
            WitnessSet {
                nominees: nominees.clone(),
            }
            .encode(),
        ),
        Msg::WitnessKeep(kept) => (
            payload::KIND_WITNESS_KEEP,
            WitnessKeep { kept: kept.clone() }.encode(),
        ),
        Msg::Standdown(handle) => (
            payload::KIND_WITNESS_STANDDOWN,
            Standdown { handle: *handle }.encode(),
        ),
        _ => return None,
    })
}

/// The reverse: a kind and its bytes, read back as the message, or why
/// they do not read.  A body that does not decode is dropped by the
/// recipient that opened it (§7.10.1), and `Malformed` is that verdict.
///
/// Kind 11, the fishing proposal, decodes through
/// [`crate::conversation::FishingProposal`] and has no `Msg` yet: the
/// ceremony does not carry a bundle augmentation in process today, so it
/// falls through here until it does.
pub fn conversation_from(kind: u64, bytes: &[u8]) -> Result<Msg, Abort> {
    use crate::conversation::*;
    let malformed = Abort::Malformed;
    Ok(match kind {
        payload::KIND_CONSENT_REQUEST => {
            Msg::ConsentRequest(VerificationQuery::decode(bytes).map_err(malformed)?)
        }
        payload::KIND_CONSENT_REPLY => {
            let r = ConsentReply::decode(bytes).map_err(malformed)?;
            Msg::Consent {
                query_id: r.query_id,
                consent: r.consent,
            }
        }
        payload::KIND_WITNESS_REQUEST => {
            Msg::WitnessRequest(WitnessRequest::decode(bytes).map_err(malformed)?)
        }
        payload::KIND_WITNESS_ANSWER => {
            Msg::WitnessAnswer(WitnessAnswer::decode(bytes).map_err(malformed)?.bits)
        }
        payload::KIND_GATHERED_RESPONSES => Msg::Responses(
            GatheredResponses::decode(bytes)
                .map_err(malformed)?
                .responses,
        ),
        payload::KIND_BACK_POINTERS => {
            Msg::BackPointers(BackPointers::decode(bytes).map_err(malformed)?.txids)
        }
        payload::KIND_PROPOSED_BODY => {
            let pb = ProposedBody::decode(bytes).map_err(malformed)?;
            let (proposal, back) = proposal_from_body(&pb.body).map_err(malformed)?;
            let set = pb.set.ok_or_else(|| {
                malformed(String::from(
                    "a presence proposal carries its disclosure set",
                ))
            })?;
            Msg::Proposal(Box::new(Proposed {
                proposal,
                set,
                back,
            }))
        }
        payload::KIND_SIGNING_REPLY => {
            Msg::Signed(SigningReply::decode(bytes).map_err(malformed)?.reply)
        }
        payload::KIND_RECORD => {
            Record::parse(bytes).map_err(malformed)?;
            Msg::Record(bytes.to_vec())
        }
        payload::KIND_WITNESS_ENGAGEMENT => {
            Msg::Engagement(Engagement::decode(bytes).map_err(malformed)?)
        }
        payload::KIND_EXCHANGE_TRACE => Msg::Trace(Trace::decode(bytes).map_err(malformed)?),
        payload::KIND_WITNESS_SET => {
            Msg::WitnessSet(WitnessSet::decode(bytes).map_err(malformed)?.nominees)
        }
        payload::KIND_WITNESS_KEEP => {
            Msg::WitnessKeep(WitnessKeep::decode(bytes).map_err(malformed)?.kept)
        }
        payload::KIND_WITNESS_STANDDOWN => {
            Msg::Standdown(Standdown::decode(bytes).map_err(malformed)?.handle)
        }
        _ => {
            return Err(malformed(format!(
                "kind {kind} is not one the conversation reads"
            )));
        }
    })
}

/// Extract the host portion of `host`, `host:port`, `[ipv6]`, or `[ipv6]:port`.
fn host_part(addr: &str) -> &str {
    let s = addr.trim();
    if let Some(rest) = s.strip_prefix('[') {
        rest.split_once(']').map_or(rest, |(h, _)| h)
    } else if s.matches(':').count() == 1 {
        s.split_once(':').map_or(s, |(h, _)| h)
    } else {
        s
    }
}
