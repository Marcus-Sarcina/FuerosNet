use super::*;

impl Client {
    /// A ceremony device holding `id`: it has the seed, so every act the
    /// signing table gives the identity key is open to it.
    pub fn new(id: SigningIdentity, known: Vec<Identity>, cfg: Config, device: Device) -> Self {
        // the identity's encryption secrets, from its root (`wire-format.md`
        // §2.5): every device the phrase restores derives the same two
        let payload = PayloadState {
            secret: Some(rhtn_crypto::seal::EncryptionSecret::from_identity_root(
                id.identity_root(),
            )),
            ..PayloadState::default()
        };
        Self::with_signer(
            id.public.clone(),
            Some(Box::new(id)),
            payload,
            known,
            cfg,
            device,
        )
    }

    /// A client on a device that holds no seed: a desktop or a terminal
    /// instrument carrying a delegated transport credential (design
    /// §23.3), named by the key that credential presents.  It is a payload
    /// endpoint of its own and a holder of what the network pushes it;
    /// what the identity key signs is done on the ceremony device and
    /// refused here.
    pub fn delegated(
        public: Identity,
        presented: [u8; 32],
        known: Vec<Identity>,
        cfg: Config,
        device: Device,
    ) -> Self {
        // **no encryption secret until a pairing hands one over**
        // (`wire-format.md` §14.3.3): a device that holds no seed cannot
        // derive them ([`Client::take_encryption_secrets`])
        let _ = presented;
        Self::with_signer(public, None, PayloadState::default(), known, cfg, device)
    }

    pub(super) fn with_signer(
        public: Identity,
        signer: Option<Box<SigningIdentity>>,
        payload: PayloadState,
        known: Vec<Identity>,
        cfg: Config,
        device: Device,
    ) -> Self {
        let kh = public.keyhash;
        Client {
            public,
            signer,
            provider_credential: None,
            number: None,
            node: None,
            met_node: None,
            last_local: None,
            local_seen_nonces: BTreeSet::new(),
            adoption_invited: None,
            known,
            archive: Archive::new(kh),
            store: ClientStore::default(),
            payload,
            subject: SubjectState::new(cfg.subject.clone()),
            verifier: VerifierState::new(cfg.verifier.clone()),
            acquaintance: Acquaintance::default(),
            deposited: BTreeMap::new(),
            peer_silence: BTreeMap::new(),
            horizon: Horizon::new(kh),
            cfg,
            device,
            positions: BTreeMap::new(),
            root_subnet: None,
            scopes: BTreeMap::new(),
            root_carried: false,
            outbox: Vec::new(),
            changed: std::collections::BTreeSet::new(),
            catalog: crate::catalog::View::default(),
            boards: crate::board::Boards::default(),
            browsing: None,
            fetching: BTreeMap::new(),
            key_retry: BTreeMap::new(),
            swept: (Vec::new(), 0),
            rotation: None,
            asks: BTreeMap::new(),
            asked: 0,
            icons: BTreeMap::new(),
            application_secret: None,
            recovery_responses: Vec::new(),
            active: None,
            witnessing: BTreeMap::new(),
            engaged: BTreeMap::new(),
            pairing: None,
            attached_through: BTreeMap::new(),
            placement_waiting: BTreeMap::new(),
            asked_profiles: BTreeMap::new(),
        }
    }

    /// This client's own keyhash.
    pub fn keyhash(&self) -> Keyhash {
        self.public.keyhash
    }

    /// Whether this device holds the seed, and so performs ceremonies.
    pub fn holds_seed(&self) -> bool {
        self.signer.is_some()
    }

    /// The identity key, where this device holds it.
    pub fn signer(&self) -> Result<&SigningIdentity, Abort> {
        self.signer.as_deref().ok_or(Abort::NoSeed)
    }

    /// This client's own clock in seconds. `pub(crate)` so the model
    /// module can stamp a horizon row's revision from the same clock a
    /// test sets [2026-11-04].
    pub(crate) fn now_s(&self) -> u64 {
        self.device.clock.now_ms() / 1000
    }

    /// Milliseconds since `begin` by the device's clock, for the events;
    /// zero outside a ceremony.
    pub(super) fn since_begin_ms(&self) -> u64 {
        self.active
            .as_ref()
            .map(|a| self.device.clock.now_ms().saturating_sub(a.began_ms))
            .unwrap_or(0)
    }

    pub(crate) fn active(&mut self) -> Result<&mut Active, Abort> {
        self.active.as_mut().ok_or(Abort::NotActive)
    }

    pub(crate) fn random<const N: usize>(&self) -> [u8; N] {
        let mut b = [0u8; N];
        self.device.random.fill(&mut b);
        b
    }

    /// Whom this client has met: the participants of its own records.
    pub fn refresh_acquaintance(&mut self) {
        let me = self.keyhash();
        for r in self.store.records.values() {
            if let Ok(rec) = Record::parse(r) {
                for p in rec.participants() {
                    if p != me {
                        self.acquaintance.met.insert(p);
                    }
                }
            }
        }
    }

    /// Step 1: open a ceremony, nominating `nominees` from the
    /// counterparty's neighbourhood.  The counterparty may be named where
    /// a prior code already did, or left for the first QR read to fix
    /// (`wire-format.md` §14.3.1): the one who shows the first invite
    /// knows nobody yet.  The one question a ceremony asks the person is
    /// whether to start it.
    pub fn begin(
        &mut self,
        counterparty: Option<Keyhash>,
        nominees: Vec<Keyhash>,
        initiator: bool,
    ) -> Result<Intent, Abort> {
        let question = match &counterparty {
            Some(k) => format!("Start a presence ceremony with {}?", hex8(k)),
            None => "Start a presence ceremony with the person in front of you?".to_string(),
        };
        if !self.device.operator.ask(&question) {
            return Err(abort("begin", Abort::Declined));
        }
        // **Witnesses are required where available** [ruled, author,
        // 2026-10-10]: a caller that names nobody is handed the parties
        // this client has met, which is the candidate pool §8.1 already
        // defines, rather than a ceremony with no witness to ask. On the
        // bench two phones that had each met somebody began with no
        // nominee at all, and the body then waited on a witness that was
        // never asked. The counterparty, where known, is never a nominee
        // of its own meeting; where it is not yet known it is dropped at
        // the pin ([`Client::take_optical`]).
        let nominees = if nominees.is_empty() {
            self.met(counterparty.as_ref())
        } else {
            nominees
        };
        let contribution = self.random::<16>();
        let handle = self.random::<32>();
        let started_at = self.now_s();
        let began_ms = self.device.clock.now_ms();
        tracing::info!(
            target: "cer",
            counterparty = %counterparty.as_ref().map(|k| id8(k).to_string()).unwrap_or_else(|| "-".into()),
            initiator,
            started_at,
            nominees = nominees.len(),
            bundle = self.store.contacts.values().filter(|c| c.locator.is_some()).count(),
            retention = self.cfg.retention_years,
            "cer.begin"
        );
        self.last_local = None;
        self.local_seen_nonces.clear();
        self.active = Some(Active {
            counterparty,
            initiator,
            started_at,
            began_ms,
            contribution,
            their_contribution: None,
            ceremony_id: None,
            handle,
            engaged_to: BTreeSet::new(),
            engage_attempted: false,
            set_sent: false,
            my_survivors: None,
            their_survivors: None,
            my_nominees: nominees.iter().copied().collect(),
            their_nominees: vec![],
            their_bundle: vec![],
            their_retention: 0,
            their_node: None,
            sealed: None,
            hold: None,
            hold_done: false,
            template: None,
            image_count: 0,
            issued: BTreeSet::new(),
            responses: vec![],
            conversation: Default::default(),
        });
        self.intent()
    }

    /// This device's intent over the active ceremony: the same fields
    /// [`Client::begin`] returns, built from the ceremony rather than from
    /// the call, so the carriage and the call cannot disagree about what
    /// this device said.
    ///
    /// **The bundle is every party this client holds a locator for**, each
    /// introduced by its key material and the most recent locator held
    /// (`wire-format.md` §2.3, §5.4) — curating it is the subject's act
    /// through the interface above (`light-client-requirements.md` §1.4),
    /// and truncation is visible as a smaller *n*.  A party whose material
    /// this client no longer holds cannot be introduced and is left out.
    pub fn intent(&self) -> Result<Intent, Abort> {
        let a = self.active.as_ref().ok_or(Abort::NotActive)?;
        Ok(Intent {
            contribution: a.contribution,
            bundle: self.introductions(),
            started_at: a.started_at,
            retention_years: self.cfg.retention_years,
            initiator: a.initiator,
            locator: self.own_locator()?,
            encryption_key: self.own_encryption_key()?,
            number: self.number.clone(),
            node: self.node.clone(),
        })
    }

    /// **The number this device reports for itself, as the shell read it**
    /// (`light-client-requirements.md` §1.5): set before a meeting and
    /// cleared by passing nothing. Nothing prompts for it and nothing
    /// persists it.
    pub fn declare_number(&mut self, number: Option<String>) {
        self.number = number
            .map(|n| n.trim().to_string())
            .filter(|n| !n.is_empty() && n.chars().count() <= rhtn_codec::bounds::NUMBER_CHARS);
    }

    /// **The node serving the subnet the meeting about to begin adopts
    /// into, as the shell chose it** [author, 2026-11-21]: where it
    /// answers, an encoded `NetworkPoint` without a zone (`wire-format.md`
    /// §4.4), and the keyhash it answers as [author, 2026-11-22] — this
    /// identity's own for its own node, else its patron's there — carried
    /// as the intent's eleventh field, or nothing to clear it. Set before a
    /// meeting and never persisted, like the number.
    ///
    /// **A patron's node goes with what proves it** [author, 2026-11-22]:
    /// this identity's own adoption by that patron, from its archive, and
    /// the patron's material, from what it verifies by — *"only the
    /// patron's adoption by the node operator, not every contact or
    /// transaction"*. **Never a node further up** (*"The node operator can
    /// never be further upstream than the grandpatron"*): a keyhash that is
    /// neither this identity's nor a patron's is refused.
    ///
    /// Refused, with nothing declared, where the bytes are not one bare
    /// point — a point the counterparty's decoder would refuse would end
    /// the meeting rather than the invitation — and where the adoption or
    /// the material is not held.
    pub fn declare_node(&mut self, node: Option<(Vec<u8>, Keyhash)>) -> Result<(), String> {
        use crate::local::CarriedNode;
        self.node = None;
        let Some((point, whose)) = node else {
            return Ok(());
        };
        rhtn_codec::schema::unsigned_network_point(&point)
            .map_err(|e| format!("not a network point: {}", e.0))?;
        if whose == self.keyhash() {
            self.node = Some(CarriedNode::Own(point));
            return Ok(());
        }
        let Some(subnet) = self
            .subnets()
            .into_iter()
            .find(|s| self.patron_in(s) == Some(whose))
        else {
            return Err(format!(
                "{} is neither this identity nor a patron of it",
                id8(&whose)
            ));
        };
        let me = self.keyhash();
        let adoption = self
            .archive
            .records()
            .filter(|r| {
                r.tx_type == TYPE_ADOPTION
                    && r.field_hash(1) == Some(me)
                    && r.field_hash(2) == Some(whose)
                    && r.locator()
                        .is_some_and(|l| l.subnet.unwrap_or(r.txid) == subnet)
            })
            .max_by_key(|r| (r.time, r.txid))
            .map(|r| r.bytes.clone())
            .ok_or_else(|| format!("no adoption by {} is held", id8(&whose)))?;
        let material = self
            .known
            .iter()
            .find(|k| k.keyhash == whose)
            .map(Identity::key_material)
            .ok_or_else(|| format!("no material is held for {}", id8(&whose)))?;
        self.node = Some(CarriedNode::Patrons {
            point,
            adoption,
            material,
        });
        Ok(())
    }

    /// **Carry this identity's own patron (the adoptee's grandpatron) into a
    /// nodeless adoption in `subnet`** [bench, 2026-11-30]: when a non-root
    /// patron adopts a subordinate into `subnet` before any infrastructure
    /// node exists for `subnet`, no `NetworkPoint` is held yet, so
    /// [`Client::declare_node`] cleared `self.node`. Calling this right after
    /// `declare_node` populates `CarriedNode::Grandpatron { adoption, material }`
    /// (arity-2 `[Envelope, KeyMaterial]` in `wire-format.md` §14.3.2) so the
    /// adoptee still receives and pins its grandpatron's verified `KeyMaterial`
    /// over Bluetooth during the adoption — allowing a later `fueros://attach`
    /// invitation link from the grandpatron to verify and attach.
    ///
    /// No-op when `self.node` is already set (a node with an address was
    /// already declared) or when this identity has no upstream patron in
    /// `subnet` (it is the subnet root).
    pub fn declare_grandpatron_in(&mut self, subnet: Txid) -> Result<(), String> {
        use crate::local::CarriedNode;
        if self.node.is_some() {
            return Ok(());
        }
        let Some(whose) = self.patron_in(&subnet) else {
            return Ok(());
        };
        let me = self.keyhash();
        let adoption = self
            .archive
            .records()
            .filter(|r| {
                r.tx_type == TYPE_ADOPTION
                    && r.field_hash(1) == Some(me)
                    && r.field_hash(2) == Some(whose)
                    && r.locator()
                        .is_some_and(|l| l.subnet.unwrap_or(r.txid) == subnet)
            })
            .max_by_key(|r| (r.time, r.txid))
            .map(|r| r.bytes.clone())
            .ok_or_else(|| format!("no adoption by {} is held", id8(&whose)))?;
        let material = self
            .known
            .iter()
            .find(|k| k.keyhash == whose)
            .map(Identity::key_material)
            .ok_or_else(|| format!("no material is held for {}", id8(&whose)))?;
        self.node = Some(CarriedNode::Grandpatron { adoption, material });
        Ok(())
    }

    /// **The node the last adoption's meeting invited this identity to**,
    /// held as an invitation (`crate::invitation`), once: the shell asks
    /// after taking the adoption, to prove it as it proves a link's.
    pub fn take_adoption_invited(&mut self) -> Option<Keyhash> {
        self.adoption_invited.take()
    }

    /// **Take an introduction** (`wire-format.md` §2.3): a party's key
    /// material and a `SignedLocator` of theirs, as a holder hands one on
    /// and as the first of the four things a person must be able to do
    /// from the installed app (`light-client-requirements.md` §1.4's
    /// bundle, and the intake the client review of 2026-10-11 found had
    /// no call at all).
    ///
    /// **This is Case 0 of the design's resolution sequence** (§12.3):
    /// the locator travels with the key, out of band — an optical code at
    /// a meeting, a referral from a mutual contact — and no lookup occurs.
    /// What it leaves behind is an identity this client verifies by and a
    /// contact holding the most recent locator for it, which is the local
    /// table §12.3 Case 1 looks an anchor up in and which
    /// [`Client::reach_for`] reads.
    ///
    /// The introduction is verified before anything is kept: the codec
    /// binds the material to the encryption key's identity and the
    /// locator's subject, and both signatures are checked under that
    /// material alone. Whose it is, or why not.
    pub fn take_introduction(&mut self, bytes: &[u8]) -> Result<Keyhash, String> {
        let intro = rhtn_archive::locator::Introduction::parse(bytes)?;
        let who = intro.identity.keyhash;
        if who == self.keyhash() {
            return Err("an introduction to myself".into());
        }
        self.contact(&intro.identity, crate::contacts::How::Introduced, true);
        self.hold_encryption_key(&who, &intro.encryption_key);
        // the §2.3 rule decides whether this replaces a locator already
        // held: the same series with a greater counter, never outright
        self.hold_locator(&who, &intro.locator.bytes, false)
            .map_err(|e| format!("{e:?}"))?;
        tracing::info!(
            target: "cer",
            who = %id8(&who),
            anchor = %id8(&intro.locator.locator.anchor),
            "cer.introduction.taken"
        );
        Ok(who)
    }

    /// **Take a card** (`wire-format.md` §2.4): an introduction together
    /// with the key material and published records of the anchor its
    /// locator names.
    ///
    /// **One code carries both** [author, 2026-10-13]. An introduction on
    /// its own leaves a holder with a position and nobody to dial — the
    /// anchor is named by keyhash, its material is elsewhere, and its
    /// address is in neither — so a code that carried only the
    /// introduction could not be acted on by a client with no node of its
    /// own, which is the case the intake exists for.
    ///
    /// The anchor is taken first, because the introduction is only useful
    /// once there is somewhere to start the walk from.
    pub fn take_card(&mut self, bytes: &[u8]) -> Result<Keyhash, String> {
        let card = rhtn_archive::locator::Card::parse(bytes)?;
        self.take_card_anchor(&card)?;
        let introduction = rhtn_archive::locator::introduction(
            &card.introduction.material,
            &card.introduction.encryption_key,
            &card.introduction.locator.bytes,
        );
        let who = self.take_introduction(&introduction)?;
        tracing::info!(
            target: "cer",
            who = %id8(&who),
            anchor = %id8(&card.anchor.keyhash),
            "cer.card.taken"
        );
        Ok(who)
    }

    /// The anchor a card carries: its identity, where it answers, and
    /// what it claims.
    pub(super) fn take_card_anchor(
        &mut self,
        card: &rhtn_archive::locator::Card,
    ) -> Result<(), String> {
        // the anchor's identity, so its records check and a dial to it
        // binds (`wire-format.md` §9.1)
        if !self.known.iter().any(|i| i.keyhash == card.anchor.keyhash) {
            self.known.push(card.anchor.clone());
            self.learned(card.anchor.keyhash);
        }
        self.take_endpoint(&card.endpoint.bytes)?;
        // the entry says what subtree the anchor claims, which a caching
        // policy reads (design §12.5); nothing in this client reads one
        // yet, so it is kept beside the address it came with
        if let (Some(entry), Some(c)) = (
            &card.entry,
            self.store.contacts.get_mut(&card.anchor.keyhash),
        ) {
            c.anchor_entry = Some(entry.clone());
        }
        Ok(())
    }

    /// **This client's own code to hand over** (`wire-format.md` §2.4): its
    /// introduction, and the anchor of its own locator with the records it
    /// holds of where that anchor answers.
    ///
    /// Refused where this client cannot say where it sits, or holds no
    /// endpoint record for its own anchor — a card that could not be acted
    /// on is not offered.
    pub fn own_card(&self) -> Result<Vec<u8>, Abort> {
        let locator = self.own_locator()?;
        let anchor = self.acting_position().anchor;
        let material = self
            .known
            .iter()
            .find(|i| i.keyhash == anchor)
            .map(|i| i.key_material())
            .ok_or(Abort::NoRelationship(anchor))?;
        let record = self
            .store
            .contacts
            .get(&anchor)
            .and_then(|c| c.endpoint_record.clone())
            .ok_or(Abort::NoRelationship(anchor))?;
        let intro = rhtn_archive::locator::introduction(
            &self.public.key_material(),
            &self.own_encryption_key()?,
            &locator,
        );
        Ok(rhtn_archive::locator::card(
            &intro, &material, &record, None,
        ))
    }

    /// **This identity's own `EncryptionKey`** (`wire-format.md` §2.5):
    /// both keys derived from the identity root and signed hybrid by the
    /// identity, so every device the phrase restores issues the same
    /// bytes. Refused where this device holds no signing identity.
    pub fn own_encryption_key(&self) -> Result<Vec<u8>, Abort> {
        Ok(rhtn_crypto::encryption_key::own(self.signer()?))
    }

    /// Keep `key` as the encryption key held for `who`, where a contact is
    /// held for them. The caller has verified it under their material;
    /// it changes only when the identity does (§2.5), so the latest
    /// verified one is the one held.
    pub(super) fn hold_encryption_key(&mut self, who: &Keyhash, key: &[u8]) {
        if let Some(c) = self.store.contacts.get_mut(who)
            && c.encryption_key.as_deref() != Some(key)
        {
            c.encryption_key = Some(key.to_vec());
            self.changed.insert(rhtn_model::Noun::Contacts);
        }
    }

    /// **Note a node the resolution walk went through** (§7.7's descent;
    /// `light-client-requirements.md` §4.3 already asks for "the
    /// infrastructure you went through to reach any of them").
    ///
    /// **Why the walk's hops are worth keeping** [author, 2026-10-14]:
    /// they make the pruning effective later. §4.3 drops a contact that
    /// stays discoverable from an upstream it holds, and the nodes between
    /// an anchor and a serving node are exactly those upstreams — a store
    /// that never saw them can only prune by age.
    ///
    /// **Material that hashes to the keyhash is that node's**, the same
    /// binding a dial rests on (`wire-format.md` §9.1), so a hop whose
    /// referral carried its material is filed; one that did not is
    /// counted and dropped, a contact being filed under the material it
    /// holds. §7.7.3 makes that field optional on purpose.
    ///
    /// The addresses are the referrer's assertion, and are kept as that.
    pub fn note_hop(&mut self, node: Keyhash, material: Option<Vec<u8>>, endpoints: Vec<Vec<u8>>) {
        let named = material
            .as_deref()
            .and_then(rhtn_crypto::Identity::from_key_material)
            .filter(|i| i.keyhash == node);
        match named {
            Some(identity) => self.contact(&identity, crate::contacts::How::Infra, true),
            // **kept by keyhash alone** [author, 2026-10-14]. §7.7.3
            // leaves the material optional and the session does not
            // supply it: a dial presents the classical key, where
            // `KeyMaterial` is the classical and post-quantum pair the
            // keyhash is taken over (§2.2). So this is a name and a place
            // to try — never verified by, never introduced, and dialled
            // unbound as §7.7.3 allows a referral's hop to be.
            None => {
                let now = self.now_s();
                self.store
                    .contacts
                    .entry(node)
                    .and_modify(|c| c.touch(now))
                    .or_insert_with(|| {
                        crate::contacts::Contact::named_only(crate::contacts::How::Infra, now)
                    });
                tracing::debug!(target: "cer", node = %id8(&node), "cer.hop.unnamed");
            }
        }
        if let Some(c) = self.store.contacts.get_mut(&node) {
            for e in endpoints {
                if !c.heard.contains(&e) {
                    c.heard.push(e);
                }
            }
            c.heard.truncate(crate::contacts::HEARD_PER_CONTACT);
        }
        tracing::debug!(target: "cer", node = %id8(&node), "cer.hop.noted");
    }

    /// **Take a node's endpoint record** (`wire-format.md` §7.6): where a
    /// node answers, signed by that node.
    ///
    /// **A participant holds these for the same reason a node does**
    /// (`light-client-requirements.md` §4.2): routing around a node that
    /// is not answering is a thing a client must do without asking
    /// anyone. It is also what makes an introduction actionable with no
    /// node of one's own — a locator names an anchor and a path, never an
    /// address, so §12.3 Case 1's "address to start from" has to arrive
    /// some other way, and this is the object the design already has for
    /// it. Nothing here was reachable from the client until now: the
    /// horizon could ingest one and no call did [2026-10-13].
    pub fn take_endpoint(&mut self, bytes: &[u8]) -> Result<Keyhash, String> {
        self.changed.insert(rhtn_model::Noun::Instances);
        let er = rhtn_archive::endpoint::EndpointRecord::parse(bytes)?;
        let node = er.node;
        // **signed by the node it names, or it is nothing**: the material
        // has to be held to check that, so a node whose key this client
        // does not hold cannot be taken on trust (`wire-format.md` §9.1
        // binds a dial by the same material).
        match er.signature_checks(&self.known) {
            Some(true) => {}
            Some(false) => return Err("the record is not that node's".into()),
            None => return Err("no key material held for that node".into()),
        }
        // the horizon takes it where the node is in this client's own
        // neighbourhood, and refuses anything further off: that bound is
        // the horizon's purpose, not a defect
        let took = self.horizon.ingest_endpoint(bytes, &self.known);
        // **and the contact holds it either way**, which is the local
        // table of §12.3 Case 1 — the one an anchor outside the
        // neighbourhood is looked up in
        let held = self
            .store
            .contacts
            .get(&node)
            .and_then(|c| c.endpoint_record.as_deref())
            .and_then(|b| rhtn_archive::endpoint::EndpointRecord::parse(b).ok())
            .map(|r| r.seqno);
        // §10.1.2's ordering: the same series with a greater counter
        // supersedes, and series do not rank against each other
        let fresh = match held {
            None => true,
            Some(s) => s.series == er.seqno.series && er.seqno.counter > s.counter,
        };
        if fresh {
            let identity = self
                .known
                .iter()
                .find(|i| i.keyhash == node)
                .cloned()
                .ok_or("no identity held for that node")?;
            self.contact(&identity, crate::contacts::How::Infra, true);
            if let Some(c) = self.store.contacts.get_mut(&node) {
                c.endpoint_record = Some(bytes.to_vec());
            }
        }
        tracing::info!(
            target: "cer",
            node = %id8(&node),
            took = ?took,
            points = er.endpoints.len(),
            kept = fresh,
            "cer.endpoint.taken"
        );
        Ok(node)
    }

    /// The introductions this client can make: **its prior counterparties**
    /// (`wire-format.md` §5.4) — the parties it has met, as its records
    /// say — for whom it holds a locator and the material; the counterparty
    /// of the meeting at hand included, which counts toward the subject's
    /// claim and is never selected (§5.3). A contact learned any other way
    /// is not introduced: a party this client never met holds no capture
    /// of it, cannot verify a query about it, and offered as a verifier
    /// could only close the query unanswered (MRK, 2026-10-11).
    #[must_use]
    pub fn introductions(&self) -> Vec<Vec<u8>> {
        self.store
            .contacts
            .iter()
            .filter(|(who, _)| self.acquaintance.met.contains(*who))
            .filter_map(|(_, c)| {
                if !c.named() {
                    return None;
                }
                let sl = c.locator.as_deref()?;
                let ek = c.encryption_key.as_deref()?;
                Some(rhtn_archive::locator::introduction(&c.material, ek, sl))
            })
            .collect()
    }

    /// One contact's introduction (`wire-format.md` §2.3): its material
    /// and encryption key with the most recent locator held for it, or
    /// nothing where no locator or no encryption key is held.
    #[must_use]
    pub fn introduction_of(&self, who: &Keyhash) -> Option<Vec<u8>> {
        let c = self.store.contacts.get(who)?;
        let sl = c.locator.as_deref()?;
        let ek = c.encryption_key.as_deref()?;
        Some(rhtn_archive::locator::introduction(&c.material, ek, sl))
    }

    /// **A contact learned, or dealt with again** (`light-client-requirements.md`
    /// §4.3): filed under its material's hash with how it came to be held,
    /// its identity added to what this client verifies by, and the store
    /// pruned toward what still resolves where it has grown past its bound.
    pub fn contact(&mut self, identity: &Identity, how: crate::contacts::How, touch: bool) {
        self.changed.insert(rhtn_model::Noun::Contacts);
        let now = self.now_s();
        let who = identity.keyhash;
        if !self.known.iter().any(|k| k.keyhash == who) {
            self.known.push(identity.clone());
            self.learned(who);
        }
        match self.store.contacts.get_mut(&who) {
            Some(c) => {
                if touch {
                    c.touch(now);
                }
            }
            None => {
                self.store.contacts.insert(
                    who,
                    crate::contacts::Contact::new(identity.key_material(), how, now),
                );
            }
        }
        self.prune_contacts();
    }

    /// **Every number a counterparty's device reported for itself**, by
    /// party, as an invitation needs them (`light-client-requirements.md`
    /// §1.5).
    ///
    /// **Read off the contacts, which is where one is kept** [author,
    /// 2026-11-10]: it is ordinary contact information, so there is no
    /// window to honour and nothing to sweep. What was given is held as
    /// long as the contact is, and goes wherever a contact goes — the
    /// store, and the peer backup.
    pub fn numbers(&self) -> Vec<(Keyhash, String)> {
        self.store
            .contacts
            .iter()
            .filter_map(|(k, c)| c.number.clone().map(|n| (*k, n)))
            .collect()
    }

    /// One more dealing with `who`, where they are a contact.
    pub fn touch_contact(&mut self, who: &Keyhash) {
        let now = self.now_s();
        if let Some(c) = self.store.contacts.get_mut(who) {
            c.touch(now);
        }
    }

    /// A party dealt with as `how` — a nominee or verifier that answered —
    /// touched where a contact, made one where its material is held and it
    /// is not yet: a party answered is a party captured (§4.3).
    pub fn note_contact(&mut self, who: &Keyhash, how: crate::contacts::How) {
        if self.store.contacts.contains_key(who) {
            self.touch_contact(who);
        } else if let Some(id) = self.known.iter().find(|k| k.keyhash == *who).cloned() {
            self.contact(&id, how, true);
        }
    }

    /// The store pruned to its bound, saying how many went.
    pub fn prune_contacts(&mut self) -> usize {
        let keep = self.cfg.contacts_limit;
        let gone = crate::contacts::prune(&mut self.store.contacts, keep);
        if gone > 0 {
            tracing::info!(target: "cer", gone, keep, "cer.contacts.pruned");
        }
        gone
    }

    /// Every contact's identity among what this client verifies by: what
    /// a ceremony taught is what a restarted client still knows. With them
    /// the operators a meeting carried ([`PayloadState::carried`]), which
    /// are not contacts.
    pub(super) fn sync_known_from_contacts(&mut self) {
        let have: std::collections::BTreeSet<Keyhash> =
            self.known.iter().map(|k| k.keyhash).collect();
        let mut learned: Vec<Identity> = self
            .store
            .contacts
            .iter()
            .filter(|(k, _)| !have.contains(*k))
            .filter_map(|(_, c)| Identity::from_key_material(&c.material))
            .collect();
        for m in self.payload.carried.values() {
            if let Some(id) = Identity::from_key_material(m)
                && !have.contains(&id.keyhash)
                && !learned.iter().any(|l| l.keyhash == id.keyhash)
            {
                learned.push(id);
            }
        }
        let who: Vec<Keyhash> = learned.iter().map(|i| i.keyhash).collect();
        self.known.extend(learned);
        for k in who {
            self.learned(k);
        }
    }

    /// **`who`'s material is held now**: the horizon's records that
    /// waited on it are applied, which for a client restored from its
    /// phrase is how the serving node's replay — its own adoptions and
    /// peerings among it — comes to count, one signer at a time.
    pub(super) fn learned(&mut self, who: Keyhash) {
        let pending = self.horizon.take_pending(&who);
        let mut applied = 0usize;
        for bytes in pending {
            if matches!(self.take_propagated(&bytes), crate::horizon::Took::Applied) {
                applied += 1;
            }
        }
        if applied > 0 {
            tracing::info!(target: "hz", who = %id8(&who), applied, "hz.pending.applied");
            self.changed.extend([
                rhtn_model::Noun::Subnets,
                rhtn_model::Noun::Lines,
                rhtn_model::Noun::Meetings,
                rhtn_model::Noun::Contacts,
            ]);
        }
        // and a placement that waited on this patron is checked now
        let waited: Vec<Keyhash> = self
            .placement_waiting
            .iter()
            .filter(|(_, b)| placing_patron(b) == Some(who))
            .map(|(node, _)| *node)
            .collect();
        for node in waited {
            if let Some(bytes) = self.placement_waiting.remove(&node)
                && let Err(why) = self.placed_by(node, Some(bytes), true)
            {
                tracing::info!(target: "attach", node = %crate::diag::id8(&node), why = %why, "attach.placement_refused");
            }
        }
    }

    /// Ensure an identity learned inside this client's trust horizon is held
    /// in `store.contacts` (`light-client-requirements.md` §4.3) [author,
    /// 2026-11-30]. Never downgrades an existing contact's `How`.
    pub(super) fn note_horizon_contact(&mut self, id: &Identity) {
        if id.keyhash == self.keyhash() {
            return;
        }
        if !self.store.contacts.contains_key(&id.keyhash) {
            self.store.contacts.insert(
                id.keyhash,
                crate::contacts::Contact::new(
                    id.key_material(),
                    crate::contacts::How::Horizon,
                    self.now_s(),
                ),
            );
            self.prune_contacts();
            self.changed.insert(rhtn_model::Noun::Contacts);
        }
    }

    /// This client's topology view combining propagated horizon records with
    /// this client's own topology-affecting archive records (skipping
    /// non-topological presence records) and serving-node placements.
    fn full_table(&self) -> rhtn_archive::topology::Table {
        let mut t = self.horizon.table.clone_for(self.keyhash());
        let empty = std::collections::BTreeMap::new();
        let mut own: Vec<&Record> = self
            .archive
            .records()
            .filter(|r| r.tx_type != TYPE_PRESENCE)
            .collect();
        own.sort_by_key(|r| (r.effective, r.txid));
        for rec in own {
            let _ = t.apply_with(
                rec,
                &self.known,
                &empty,
                None,
                rhtn_archive::topology::Evaluation::Deferred,
            );
        }
        for bytes in self.store.placements.values() {
            if let Ok(rec) = Record::parse(bytes) {
                let _ = t.apply_with(
                    &rec,
                    &self.known,
                    &empty,
                    None,
                    rhtn_archive::topology::Evaluation::Deferred,
                );
            }
        }
        t
    }

    /// Whether an already-verified `Adoption` record places both parties within
    /// this client's 2-hop trust horizon (design §15.1), returning the
    /// resulting 2-hop horizon set when admitted so callers can reuse it
    /// without rebuilding [`Self::full_table`] a second time.
    fn adoption_in_horizon<L: rhtn_crypto::verify::Lookup + ?Sized>(
        &self,
        rec: &Record,
        ids: &L,
    ) -> Option<std::collections::BTreeSet<Keyhash>> {
        let me = self.keyhash();
        let mut preview = self.full_table();
        let empty = std::collections::BTreeMap::new();
        let _ = preview.apply_with(
            rec,
            ids,
            &empty,
            None,
            rhtn_archive::topology::Evaluation::Deferred,
        );
        let within = preview.horizon(&me, 2);
        (rec.field_hash(1).is_some_and(|a| within.contains(&a))
            && rec.field_hash(2).is_some_and(|b| within.contains(&b)))
        .then_some(within)
    }

    /// Populate contacts for open members of a verified propagated topology
    /// record whose key material is now pinned and who sit within `within`
    /// (this client's 2-hop trust horizon, `light-client-requirements.md` §4.3).
    fn note_horizon_contacts_from_record(
        &mut self,
        rec: &Record,
        within: Option<&std::collections::BTreeSet<Keyhash>>,
    ) {
        if rec.tx_type != TYPE_ADOPTION {
            return;
        }
        let me = self.keyhash();
        let owned;
        let within = match within {
            Some(w) => w,
            None => {
                owned = self.full_table().horizon(&me, 2);
                &owned
            }
        };
        for party in [rec.field_hash(1), rec.field_hash(2)].into_iter().flatten() {
            if party == me || !within.contains(&party) || self.store.contacts.contains_key(&party) {
                continue;
            }
            if let Some(id) = self.known.iter().find(|k| k.keyhash == party).cloned() {
                self.note_horizon_contact(&id);
            }
        }
    }

    /// Populate contacts for any open trust-horizon member already in
    /// `horizon.table` (within 2 hops of this client) whose key material is
    /// already pinned in `known`.
    pub(super) fn sync_horizon_contacts(&mut self) {
        let me = self.keyhash();
        let within = self.full_table().horizon(&me, 2);
        let parties: Vec<Keyhash> = self
            .horizon
            .table
            .bindings()
            .iter()
            .filter(|b| b.open())
            .flat_map(|b| [b.node, b.patron])
            .filter(|k| *k != me && within.contains(k) && !self.store.contacts.contains_key(k))
            .collect();
        for party in parties {
            if let Some(id) = self.known.iter().find(|k| k.keyhash == party).cloned() {
                self.note_horizon_contact(&id);
            }
        }
    }

    /// **A record the serving node propagated** (design §15.1.1), into the
    /// horizon.
    ///
    /// **Horizon contact propagation** (`light-client-requirements.md` §4.3):
    /// an `Adoption` carrying the adopted member's `KeyMaterial` (§4.1 field 5)
    /// is verified against `known` plus that candidate material. Only when the
    /// signatures verify AND the adopted party sits within 2 hops of this
    /// client (`horizon.table.horizon(&me, 2)`) is the record applied, the
    /// adopted member pinned into `known` and recorded as a `How::Horizon`
    /// contact, and passed to [`Self::learned`] to release parked downline
    /// records. Records from outside this client's 2-hop horizon are refused.
    pub fn take_propagated(&mut self, object: &[u8]) -> crate::horizon::Took {
        let parsed = Record::parse(object).ok();
        let carried = parsed.as_ref().and_then(Record::carried_identity);
        if !self.placement_waiting.is_empty()
            && let Some(ref id) = carried
            && self
                .placement_waiting
                .values()
                .any(|b| placing_patron(b) == Some(id.keyhash))
            && !self.known.iter().any(|k| k.keyhash == id.keyhash)
        {
            let who = id.keyhash;
            self.known.push(id.clone());
            self.learned(who);
        }
        let mut newly_pinned: Option<Identity> = None;
        let mut checked_horizon: Option<std::collections::BTreeSet<Keyhash>> = None;
        let took = if let Some(ref id) = carried
            && !self.known.iter().any(|k| k.keyhash == id.keyhash)
        {
            let mut trial = self.known.clone();
            trial.push(id.clone());
            match rhtn_crypto::verify::envelope(&trial, object) {
                Ok(_) => {
                    // Verified under a pinned patron + carried candidate key:
                    // accept and pin ONLY if the resulting table places the
                    // candidate within this client's 2-hop trust horizon.
                    let in_horizon = parsed
                        .as_ref()
                        .and_then(|rec| self.adoption_in_horizon(rec, &trial));
                    if let Some(within) = in_horizon {
                        checked_horizon = Some(within);
                        let took = self.horizon.ingest(object, &trial);
                        if matches!(
                            took,
                            crate::horizon::Took::Applied | crate::horizon::Took::Duplicate
                        ) {
                            self.known.push(id.clone());
                            newly_pinned = Some(id.clone());
                        }
                        took
                    } else {
                        crate::horizon::Took::Refused
                    }
                }
                Err(rhtn_crypto::verify::Failure::MissingKey(_)) => {
                    // Patron not yet pinned: park under the missing patron
                    // using `&trial` (which holds the carried candidate only
                    // for this check) without pinning `id` into `self.known`.
                    self.horizon.ingest(object, &trial)
                }
                Err(_) => crate::horizon::Took::Refused,
            }
        } else if let Some(ref rec) = parsed
            && rec.tx_type == TYPE_ADOPTION
            && rhtn_crypto::verify::envelope(&self.known, object).is_ok()
        {
            if let Some(within) = self.adoption_in_horizon(rec, &self.known) {
                checked_horizon = Some(within);
                self.horizon.ingest(object, &self.known)
            } else {
                crate::horizon::Took::Refused
            }
        } else {
            self.horizon.ingest(object, &self.known)
        };
        if let Some(id) = newly_pinned {
            self.note_horizon_contact(&id);
            self.learned(id.keyhash);
        }
        if matches!(
            took,
            crate::horizon::Took::Applied | crate::horizon::Took::Duplicate
        ) {
            if let Some(ref rec) = parsed {
                self.note_horizon_contacts_from_record(rec, checked_horizon.as_ref());
            }
            if took == crate::horizon::Took::Applied {
                self.changed.extend([
                    rhtn_model::Noun::Subnets,
                    rhtn_model::Noun::Lines,
                    rhtn_model::Noun::Contacts,
                ]);
            }
        }
        took
    }

    /// This client's own `SignedLocator` for the subnet it acts in: its
    /// position there, or the self-anchor while it has no patron
    /// (`wire-format.md` §2.1, §2.3).
    pub fn own_locator(&self) -> Result<Vec<u8>, Abort> {
        let position = self.acting_position();
        Ok(rhtn_archive::locator::signed_locator(
            self.signer()?,
            &position,
        ))
    }

    /// **This client's own introduction** (`wire-format.md` §2.3): its key
    /// material, its encryption key and its own `SignedLocator`, as a
    /// party hands one on so
    /// that a holder can address it and offer it by locator — which is how
    /// a nominee travels to the counterparty's prune ([`Client::my_witness_set`]
    /// in `sequence.rs`).
    pub fn own_introduction(&self) -> Result<Vec<u8>, Abort> {
        let me = self.signer()?;
        let sl = rhtn_archive::locator::signed_locator(me, &self.acting_position());
        Ok(rhtn_archive::locator::introduction(
            &me.public.key_material(),
            &self.own_encryption_key()?,
            &sl,
        ))
    }

    /// Keep `sl` as the locator held for `who` where it is theirs and
    /// newer than what is held (`wire-format.md` §2.3): verified under the
    /// key already pinned for them, replaced by a greater counter in the
    /// same series.  `outright` is the subject's own statement in its
    /// intent, which replaces whatever is held, series aside.
    pub(super) fn hold_locator(
        &mut self,
        who: &Keyhash,
        sl: &[u8],
        outright: bool,
    ) -> Result<(), Abort> {
        let read = self.own_locator_of(who, sl).map_err(Abort::Malformed)?;
        let held = self
            .store
            .contacts
            .get(who)
            .and_then(|c| c.locator.as_deref());
        let newer = match held {
            None => true,
            Some(have) => {
                outright
                    || rhtn_archive::locator::SignedLocator::parse(have).map_or(true, |h| {
                        let (a, b) = (&read.locator.seqno, &h.locator.seqno);
                        a.series == b.series && a.counter > b.counter
                    })
            }
        };
        if newer {
            // a locator is held for a contact: one whose material this
            // client has, which `verify` above has just established
            if let Some(c) = self.store.contacts.get_mut(who) {
                c.locator = Some(sl.to_vec());
            } else if let Some(id) = self.known.iter().find(|k| k.keyhash == *who).cloned() {
                // the party's own statement of where it sits is the party
                // met; a third party's is an introduction
                let how = if outright {
                    crate::contacts::How::Counterparty
                } else {
                    crate::contacts::How::Introduced
                };
                let mut c = crate::contacts::Contact::new(id.key_material(), how, self.now_s());
                c.locator = Some(sl.to_vec());
                self.store.contacts.insert(*who, c);
                self.prune_contacts();
            }
        }
        Ok(())
    }

    /// `sl` read as `who`'s own `SignedLocator`: parsed, its subject `who`,
    /// and verified under the material this client holds for them.  The
    /// reason comes back in words for the caller to name as it refuses.
    pub(super) fn own_locator_of(
        &self,
        who: &Keyhash,
        sl: &[u8],
    ) -> Result<rhtn_archive::locator::SignedLocator, String> {
        let read = rhtn_archive::locator::SignedLocator::parse(sl)?;
        if read.subject != *who {
            return Err("a locator for another party".into());
        }
        read.verify(&self.known)?;
        Ok(read)
    }

    /// **Step 1 of the optical exchange** (`wire-format.md` §14.3.1): the
    /// first QR this device shows, its identity and its contribution.
    ///
    /// Public, both of them, and the section says so: what the optical
    /// channel buys is not secrecy but that each party read the value off a
    /// screen it was looking at, which costs being there.
    pub fn optical_contribution(&self) -> Result<Vec<u8>, Abort> {
        let a = self.active.as_ref().ok_or(Abort::NotActive)?;
        let bytes = crate::local::OpticalContribution {
            material: self.public.key_material(),
            device: self.keyhash(),
            contribution: a.contribution,
        }
        .encode();
        tracing::info!(target: "cer", which = "contribution", bytes = bytes.len(), "cer.optical.shown");
        Ok(bytes)
    }

    /// The counterparty's first QR, read off their screen.  Their
    /// contribution is held from here on, and every bearer-carried message
    /// is checked against it.
    pub fn take_optical(&mut self, bytes: &[u8]) -> Result<Keyhash, Abort> {
        let read = crate::local::OpticalContribution::decode(bytes).map_err(Abort::Malformed)?;
        let identity = rhtn_crypto::Identity::from_key_material(&read.material)
            .ok_or_else(|| Abort::Malformed("the QR's key material does not read".into()))?;
        let a = self.active()?;
        // the first code fixes who is in front of me; a later one naming
        // anyone else is a party who is not the one in front of me
        match a.counterparty {
            None => {
                a.counterparty = Some(read.device);
                // a party cannot witness its own meeting
                a.my_nominees.remove(&read.device);
            }
            Some(k) if k == read.device => {}
            Some(_) => return Err(abort("take_optical", Abort::NotActive)),
        }
        a.their_contribution = Some(read.contribution);
        // first contact pins the full key (design §12.3); met before, the
        // same material is already held and nothing changes
        let pinned = !self.known.iter().any(|k| k.keyhash == read.device);
        self.contact(&identity, crate::contacts::How::Counterparty, true);
        tracing::info!(
            target: "cer",
            which = "contribution",
            bytes = bytes.len(),
            from = %id8(&read.device),
            pinned,
            "cer.optical.read"
        );
        Ok(read.device)
    }

    /// **Step 2**: the ceremony-id this device computed, as the second QR
    /// (§14.3.1, design §7.5.2).  Both contributions must be in.
    pub fn transcript_confirm(&mut self) -> Result<Vec<u8>, Abort> {
        let cid = self.my_transcript()?;
        let bytes = crate::local::TranscriptConfirm { ceremony_id: cid }.encode();
        tracing::info!(target: "cer", which = "confirm", bytes = bytes.len(), "cer.optical.shown");
        Ok(bytes)
    }

    /// The ceremony-id this device computes from the two contributions,
    /// once both are in.
    pub(super) fn my_transcript(&mut self) -> Result<[u8; 32], Abort> {
        let me = self.keyhash();
        let a = self.active()?;
        let theirs = a.their_contribution.ok_or(Abort::NotActive)?;
        Ok(pre_commitment(
            (&me, &a.contribution),
            (&a.peer()?, &theirs),
        ))
    }

    /// The counterparty's second QR, checked against this device's own:
    /// *"a mismatch is where a man in the middle shows, and the ceremony
    /// stops"* (§14.3.1).  Agreeing fixes the ceremony-id and opens the
    /// subject's window.
    pub fn take_transcript(&mut self, bytes: &[u8]) -> Result<[u8; 32], Abort> {
        let read = crate::local::TranscriptConfirm::decode(bytes).map_err(Abort::Malformed)?;
        let mine = self.my_transcript()?;
        if read.ceremony_id != mine {
            return Err(anchor_refused("confirm", Abort::CeremonyIdMismatch));
        }
        tracing::info!(target: "cer", which = "confirm", bytes = bytes.len(), "cer.optical.read");
        self.active()?.ceremony_id = Some(mine);
        tracing::info!(
            target: "cer",
            ceremony = %id8(&mine),
            took_ms = self.since_begin_ms(),
            "cer.id_fixed"
        );
        self.subject.open_window(mine);
        // the opening moves [author, 2026-10-19]: the confirmation to each
        // nominee against its engagement, and this side's set to the
        // counterparty for its prune
        self.opening_id_fixed(mine);
        Ok(mine)
    }

    /// **What the bearer carries first** (§14.3.2): this device's intent as
    /// its carriage set — the `IntentExchange`, then one
    /// `BundleContinuation` per 256 entries beyond the first (§5.4).
    ///
    /// The shell moves these as opaque strings on whatever bearer the two
    /// devices have and reads none of them.
    pub fn intent_carriage(&mut self) -> Result<Vec<Vec<u8>>, Abort> {
        let intent = self.intent()?;
        let cid = self.anchored_id()?;
        let entries = intent.bundle.len();
        let out = crate::local::intent_carriage(
            &crate::local::IntentExchange {
                contribution: intent.contribution,
                bundle: intent.bundle,
                started_at: intent.started_at,
                retention_years: intent.retention_years,
                initiator: intent.initiator,
                continuations: 0,
                locator: intent.locator,
                encryption_key: intent.encryption_key,
                number: intent.number,
                node: intent.node,
            },
            &cid,
        );
        tracing::info!(
            target: "cer",
            entries,
            continuations = out.len().saturating_sub(1),
            retention = intent.retention_years,
            initiator = intent.initiator,
            "cer.intent.sent"
        );
        out.iter().map(|p| self.seal(p)).collect()
    }

    /// The counterparty's carriage set.  The echoed contribution is checked
    /// against the one read optically — *"a bearer that does not agree with
    /// the screen, and the ceremony does not continue over it"* (§14.3.2) —
    /// and the bundle is what the accepted continuations carried.
    ///
    /// **The check is not authentication** (§14.3.1): the contribution is
    /// public, so this catches a bearer contradicting the screen and never
    /// one quoting it.
    pub fn take_intent_carriage(
        &mut self,
        from: Keyhash,
        carriage: &[Vec<u8>],
    ) -> Result<usize, Abort> {
        let cid = self.anchored_id()?;
        let theirs = self
            .active
            .as_ref()
            .and_then(|a| a.their_contribution)
            .ok_or(Abort::NotActive)?;
        let opened: Vec<Zeroizing<Vec<u8>>> = carriage
            .iter()
            .map(|c| self.open(c))
            .collect::<Result<_, _>>()?;
        let plain: Vec<Vec<u8>> = opened.iter().map(|p| p.to_vec()).collect();
        let (read, taken) = crate::local::read_intent(&plain, &cid).map_err(Abort::Malformed)?;
        if read.contribution != theirs {
            return Err(anchor_refused("intent", Abort::ContributionMismatch));
        }
        self.take_intent(
            from,
            &Intent {
                contribution: read.contribution,
                bundle: read.bundle,
                started_at: read.started_at,
                retention_years: read.retention_years,
                initiator: read.initiator,
                locator: read.locator,
                encryption_key: read.encryption_key,
                number: read.number,
                node: read.node,
            },
        )?;
        Ok(taken)
    }

    /// Candidates for the direct path, on the ceremony's own channels
    /// (§14.3.2, design §12.6.3): the bare array the payload path carries,
    /// with the anchor this carriage adds.
    pub fn candidate_carriage(&self, candidates: Vec<u8>) -> Result<Vec<u8>, Abort> {
        let cid = self.anchored_id()?;
        self.seal(
            &crate::local::CandidateHandover {
                ceremony_id: cid,
                candidates,
            }
            .encode(),
        )
    }

    /// The counterparty's candidates, anchored or refused.  What comes back
    /// is the bare array for the transport to dial: an address, not
    /// evidence of anything.
    pub fn take_candidate_carriage(&mut self, bytes: &[u8]) -> Result<Vec<u8>, Abort> {
        let plain = self.open(bytes)?;
        let read = crate::local::CandidateHandover::decode(&plain).map_err(Abort::Malformed)?;
        self.anchored("candidates", read.ceremony_id)?;
        // kept as a payload-path offer is (`ClientStore::direct_hints`):
        // the counterparty is a contact from here on, and this is where
        // it answers
        if let Some(them) = self.counterparty() {
            self.store
                .direct_hints
                .insert(them, read.candidates.clone());
        }
        Ok(read.candidates)
    }

    /// The key the counterparty seals its captures of me under, as the
    /// anchored message the bearer carries at capture time (§14.3.2,
    /// design §7.5.2.6): [`Client::capture_key`] under this ceremony's id.
    /// The bytes are wiped when dropped, as the key in them is.
    pub fn capture_key_carriage(&self) -> Result<Zeroizing<Vec<u8>>, Abort> {
        let cid = self.anchored_id()?;
        let out = crate::local::CaptureKeyHandover {
            ceremony_id: cid,
            key: self.capture_key()?,
        }
        .encode();
        let sealed = Zeroizing::new(self.seal(&out)?);
        tracing::info!(target: "cer", direction = "sent", "cer.capture_key");
        Ok(sealed)
    }

    /// The counterparty's capture key, anchored to this ceremony or
    /// refused.  What comes back is the key [`Client::capture`] seals my
    /// captures of them beneath, wiped when dropped, and nothing is held
    /// once that is done.
    pub fn take_capture_key_carriage(
        &mut self,
        bytes: &[u8],
    ) -> Result<Zeroizing<[u8; 32]>, Abort> {
        let plain = self.open(bytes)?;
        let read = crate::local::CaptureKeyHandover::decode(&plain).map_err(Abort::Malformed)?;
        self.anchored("capture_key", read.ceremony_id)?;
        tracing::info!(target: "cer", direction = "received", "cer.capture_key");
        Ok(read.key)
    }

    /// An anchored message's ceremony-id against this device's own;
    /// `which` names the message for the event a refusal raises.
    pub(super) fn anchored(&mut self, which: &'static str, theirs: [u8; 32]) -> Result<(), Abort> {
        let mine = self.anchored_id()?;
        if theirs != mine {
            return Err(anchor_refused(which, Abort::CeremonyIdMismatch));
        }
        Ok(())
    }

    /// The local session's key for this ceremony (`wire-format.md`
    /// §14.3.2): SHA-256 of the session tag and both 16-byte
    /// contributions, under a label distinct from the pre-commitment's.
    ///
    /// **Available exactly when a carriage can move.** Both contributions
    /// are needed, and the second arrives optically before the first
    /// carriage does, so there is no ordering in which a sender holds half
    /// a key. Before that this is `NoCeremonyId`, the same answer
    /// [`Client::anchored_id`] gives for the same reason.
    pub(crate) fn session_key(&self) -> Result<Zeroizing<[u8; 32]>, Abort> {
        let a = self.active.as_ref().ok_or(Abort::NotActive)?;
        let theirs = a.their_contribution.ok_or(Abort::NoCeremonyId)?;
        Ok(crate::keys::session_key(
            (&self.public.keyhash, &a.contribution),
            (&a.peer()?, &theirs),
        ))
    }

    /// Seal one carriage for this ceremony's session.
    pub(crate) fn seal(&self, plaintext: &[u8]) -> Result<Vec<u8>, Abort> {
        let (k, cid) = (self.session_key()?, self.anchored_id()?);
        Ok(crate::local::seal_carriage(&k, &cid, plaintext))
    }

    /// Open one carriage, or refuse it as [`Abort::Unsealable`].
    pub(crate) fn open(&self, sealed: &[u8]) -> Result<Zeroizing<Vec<u8>>, Abort> {
        let (k, cid) = (self.session_key()?, self.anchored_id()?);
        crate::local::open_carriage(&k, &cid, sealed)
            .ok_or_else(|| abort("open_carriage", Abort::Unsealable))
    }

    /// Maximum post-ceremony lifetime for `self.last_local` (5 minutes):
    /// enough for in-person post-ceremony Adoption/Peering frames over
    /// Bluetooth, after which the session key is automatically wiped.
    const LOCAL_SESSION_TTL_S: u64 = 300;
    /// Maximum distinct nonces tracked per local session for replay rejection.
    const LOCAL_SEEN_MAX: usize = 512;

    /// The active ceremony's local session, or the just-finalised ceremony's
    /// local session (`self.last_local`) while within its 5-minute TTL, for
    /// sealing/opening in-person local frames (hello, Adoption, Peering) over
    /// the Bluetooth bearer (`wire-format.md` §14.3.2).
    fn local_session(&mut self) -> Result<LocalSession, Abort> {
        if let Some(a) = &self.active {
            let peer = a.peer()?;
            let cid = a.ceremony_id.ok_or(Abort::NoCeremonyId)?;
            let key = self.session_key()?;
            return Ok(LocalSession {
                peer,
                cid,
                key,
                expires_at: None,
            });
        }
        let now = self.now_s();
        if let Some(s) = &self.last_local {
            if s.expires_at.is_some_and(|exp| now > exp) {
                self.last_local = None;
                self.local_seen_nonces.clear();
                return Err(Abort::NoCeremonyId);
            }
            return Ok(LocalSession {
                peer: s.peer,
                cid: s.cid,
                key: Zeroizing::new(*s.key),
                expires_at: s.expires_at,
            });
        }
        Err(Abort::NoCeremonyId)
    }

    /// **Seal an in-person application frame (`[kind, bytes]`) under the
    /// active or just-finalised ceremony's local session key** (`wire-format.md`
    /// §14.3.2): binds both the ceremony-id and this device's keyhash in the
    /// AEAD associated data so reflected frames cannot authenticate under the
    /// peer's direction.
    pub fn seal_local_frame(&mut self, kind: u64, bytes: &[u8]) -> Result<Vec<u8>, Abort> {
        let s = self.local_session()?;
        let wrapped = payload::wrap(kind, bytes);
        let me = self.keyhash();
        Ok(crate::local::seal_local_frame(
            &s.key, &s.cid, &me, &wrapped,
        ))
    }

    /// **Open an in-person application frame sealed by
    /// [`Client::seal_local_frame`]**, verifying the peer's sender direction in
    /// the AEAD AAD and rejecting replayed nonces, returning `(counterparty,
    /// kind, bytes)` or `Abort::Unsealable` / `Abort::Malformed`.
    pub fn open_local_frame(&mut self, sealed: &[u8]) -> Result<(Keyhash, u64, Vec<u8>), Abort> {
        let s = self.local_session()?;
        let (nonce, plain) = crate::local::open_local_frame(&s.key, &s.cid, &s.peer, sealed)
            .ok_or_else(|| abort("open_local_frame", Abort::Unsealable))?;
        if self.local_seen_nonces.len() >= Self::LOCAL_SEEN_MAX
            || !self.local_seen_nonces.insert(nonce)
        {
            return Err(abort("open_local_frame", Abort::Unsealable));
        }
        let (kind, bytes) = payload::unwrap(&plain)
            .map_err(|_| Abort::Malformed("local frame does not unwrap".into()))?;
        Ok((s.peer, kind, bytes))
    }

    /// Seal and open a carriage **as a co-present adversary would**.
    ///
    /// `wire-format.md` §14.3.1 concedes exactly this: a party that read
    /// both screens holds the session key, so it can wrap any payload in a
    /// carriage that opens and re-anchor one ceremony's message into
    /// another. §14.3.2's encryption moves who can do that, not whether it
    /// can be done, and `models/tamarin/local/exchange.spthy` carries both
    /// as lemmas that verify.
    ///
    /// **These exist so a test can be that adversary**, which is the only
    /// way to exercise the anchor checks now that the key refuses
    /// everybody else before they are reached. A shell has no use for them
    /// and must not acquire one: `light-client-requirements.md` §9 keeps
    /// cryptography in the kernel, and neither is reachable through the
    /// FFI.
    #[doc(hidden)]
    pub fn seal_as_co_present(&self, plaintext: &[u8]) -> Result<Vec<u8>, Abort> {
        self.seal(plaintext)
    }

    /// The counterpart of [`Client::seal_as_co_present`].
    #[doc(hidden)]
    pub fn open_as_co_present(&self, sealed: &[u8]) -> Result<Vec<u8>, Abort> {
        self.open(sealed).map(|p| p.to_vec())
    }

    /// This ceremony's id, or why there is none: no ceremony under way,
    /// or one whose id the counterparty's contribution has not fixed yet.
    pub(crate) fn anchored_id(&self) -> Result<[u8; 32], Abort> {
        self.active
            .as_ref()
            .ok_or(Abort::NotActive)?
            .ceremony_id
            .ok_or(Abort::NoCeremonyId)
    }

    /// Take the counterparty's intent: its contribution fixes the
    /// pre-commitment with mine, and the window opens.  The responder
    /// adopts the initiator's start if it is within tolerance of its own.
    pub fn take_intent(&mut self, from: Keyhash, intent: &Intent) -> Result<[u8; 32], Abort> {
        let me = self.keyhash();
        let tolerance = self.cfg.clock_tolerance_s;
        let (counterparty, started_at, initiator) = {
            let a = self.active()?;
            (a.counterparty, a.started_at, a.initiator)
        };
        if counterparty != Some(from) {
            return Err(abort("take_intent", Abort::NotActive));
        }
        if intent.started_at.abs_diff(started_at) > tolerance {
            return Err(anchor_refused("intent", Abort::ClockFar));
        }
        // the flag is self-reported; the one check that converts two
        // silent deadlocks, both proposing and neither, into a refusal
        if intent.initiator == initiator {
            return Err(anchor_refused("intent", Abort::InitiatorClaim));
        }
        // **the locator before anything of the intent is kept**: it is the
        // sender's own statement of where it sits, verified under the key
        // pinned from the screen, and one that is another party's or does
        // not verify refuses the intent whole (`wire-format.md` §14.3.2).
        // Checked here and not only where it is held, so a refused intent
        // leaves the ceremony where it stood [2026-11-14]
        self.own_locator_of(&from, &intent.locator)
            .map_err(|e| anchor_refused("intent", Abort::Locator(e)))?;
        // and its encryption key by the same rule: verified under the same
        // pinned key and naming the sender, or the intent refuses whole
        // (`wire-format.md` §2.5)
        match rhtn_crypto::verify::encryption_key(&self.known[..], &intent.encryption_key) {
            Ok(ek) if ek.keyhash == from => {}
            Ok(_) => {
                return Err(anchor_refused(
                    "intent",
                    Abort::Malformed("the sender's encryption key names another identity".into()),
                ));
            }
            Err(e) => {
                return Err(anchor_refused(
                    "intent",
                    Abort::Malformed(format!("the sender's encryption key: {e}")),
                ));
            }
        }
        let a = self.active()?;
        if intent.initiator && !a.initiator {
            a.started_at = intent.started_at;
        }
        let cid = pre_commitment((&me, &a.contribution), (&from, &intent.contribution));
        a.ceremony_id = Some(cid);
        // **The contribution is kept, not just consumed.**  Both paths that
        // fix a ceremony-id see this value and only the optical one used to
        // record it, so a ceremony begun through the value path held an id
        // whose inputs it could no longer name.  Nothing needed them until
        // the local session's key did (`wire-format.md` §14.3.2), and in
        // the optical flow this is the value `take_intent_carriage` has
        // already checked the echo against, so writing it again changes
        // nothing there [2026-10-05].
        a.their_contribution = Some(intent.contribution);
        // **the nominees no longer ride the intent** [author, 2026-10-19]:
        // the sets travel by locator once the id has fixed (kind 22), and
        // the counterparty's survivors are what this side keeps of them
        a.their_bundle = intent.bundle.clone();
        a.their_retention = intent.retention_years;
        // **their node, kept to the meeting and not to the contact**
        // [author, 2026-11-21]: it means something only once an adoption
        // places this identity under them, which is the record's to say
        a.their_node = intent.node.clone();
        // the sender's own position, kept as the locator held for them:
        // its own statement replaces whatever a third party said of it
        self.hold_locator(&from, &intent.locator, true)?;
        // and its encryption key, checked above
        self.hold_encryption_key(&from, &intent.encryption_key);
        self.touch_contact(&from);
        // **the number goes with the rest of what is held of them**
        // [author, 2026-11-10]: a later meeting replaces it, and a
        // meeting that carried none leaves what is held alone — a
        // counterparty whose platform stopped answering has not withdrawn
        // the number it gave before
        if let Some(n) = &intent.number
            && let Some(c) = self.store.contacts.get_mut(&from)
        {
            c.number = Some(n.clone());
        }
        self.opening_id_fixed(cid);
        tracing::info!(
            target: "cer",
            from = %id8(&from),
            entries = intent.bundle.len(),
            retention = intent.retention_years,
            initiator = intent.initiator,
            "cer.intent.received"
        );
        tracing::info!(
            target: "cer",
            ceremony = %id8(&cid),
            took_ms = self.since_begin_ms(),
            "cer.id_fixed"
        );
        self.subject.open_window(cid);
        Ok(cid)
    }

    /// The active ceremony's id, once both contributions have fixed it.
    pub fn ceremony_id(&self) -> Option<[u8; 32]> {
        self.active.as_ref().and_then(|a| a.ceremony_id)
    }

    /// The key the counterparty seals its captures of me under (design
    /// §7.5.2.6), derived from my identity root and this ceremony's id.
    ///
    /// **Nothing is drawn for it and nothing is kept** [author,
    /// 2026-10-17]: the same three inputs derive it again whenever this
    /// subject wants to release, on this device or another of the same
    /// identity.
    pub fn capture_key(&self) -> Result<Zeroizing<[u8; 32]>, Abort> {
        let cid = self.anchored_id()?;
        let a = self.active.as_ref().ok_or(Abort::NotActive)?;
        Ok(capture_key(
            self.signer()?.identity_root(),
            &self.keyhash(),
            &a.peer()?,
            &cid,
        ))
    }

    /// Step 5: tell the person what the record will contain and who can
    /// read it, run the guided capture of the counterparty, derive the
    /// template, seal both under the key the counterparty supplied, and
    /// let that key go: it is wiped here, and this side holds no copy.
    pub fn capture(&mut self, their_key: Zeroizing<[u8; 32]>) -> Result<(), Abort> {
        self.capture_begin()?;
        loop {
            let turn = self.capture_tick()?;
            if turn.done {
                break;
            }
            self.device.clock.wait_ms(turn.next_ms);
        }
        self.capture_seal(their_key)
    }

    /// **Begin the hold** (design §7.1 item 5): the capture runs for the
    /// ceremony's window — `witness_window_s`, or the capture's own drawn
    /// span where that is zero, the harness's idiom — concurrently with
    /// everything else inside it, so it is a machine the shell turns with
    /// [`Client::capture_tick`] rather than a call that holds this thread.
    /// Begun once; a second call is a no-op.
    pub fn capture_begin(&mut self) -> Result<(), Abort> {
        let window_ms = self.cfg.witness_window_s * 1_000;
        let a = self.active.as_mut().ok_or(Abort::NotActive)?;
        a.peer()?;
        a.ceremony_id.ok_or(Abort::NoCeremonyId)?;
        if a.hold.is_some() {
            return Ok(());
        }
        self.device.notifier.notify(Notice::RecordDisclosure {
            role: Role::Participant,
        });
        a.hold = Some(Hold::begin(
            self.device.clock.as_ref(),
            self.device.random.as_ref(),
            self.cfg.template_version,
            &self.cfg.capture,
            &self.cfg.continuity,
            Some(window_ms),
        ));
        a.hold_done = false;
        Ok(())
    }

    /// **One turn of the hold**: a prompt where one falls now, a probe
    /// otherwise.  **The first retained frame yields the template** the
    /// queries carry (design §7.1 item 6: "the first query fires as soon as
    /// a captured frame yields a template"), so the verification starts
    /// while the capture continues.  A lost hold ends the ceremony here,
    /// as it did in the one-call form.
    pub fn capture_tick(&mut self) -> Result<CaptureTurn, Abort> {
        let template_len = self.cfg.seal.template_len;
        let a = self.active.as_mut().ok_or(Abort::NotActive)?;
        let hold = a.hold.as_mut().ok_or(Abort::NotActive)?;
        let turn = hold.tick(
            self.device.camera.as_ref(),
            self.device.clock.as_ref(),
            self.device.random.as_ref(),
            self.device.engine.as_ref(),
        );
        if a.template.is_none() && !hold.frames().is_empty() {
            let t = self.device.engine.template(hold.frames());
            if t.len() == template_len {
                a.template = Some(t);
            }
        }
        let frames = hold.frames().len() as u64;
        let template_ready = a.template.is_some();
        let face = hold.seen_now();
        let away_ms = hold.away_ms(self.device.clock.as_ref());
        match turn {
            Tick::Lost(why) => {
                tracing::info!(target: "cer", ?why, "cer.capture.lost");
                Err(abort("capture", Abort::LostHold(why)))
            }
            Tick::Done => {
                a.hold_done = true;
                Ok(CaptureTurn {
                    done: true,
                    next_ms: 0,
                    frames,
                    template_ready,
                    face,
                    away_ms,
                })
            }
            Tick::Continue { next_ms } => Ok(CaptureTurn {
                done: false,
                next_ms,
                frames,
                template_ready,
                face,
                away_ms,
            }),
        }
    }

    /// **Seal the capture under the counterparty's key** once the window
    /// has elapsed (design §7.5.2.6): the frames retained at the prompts,
    /// the template they yield, sealed and held for the record.  Refused
    /// with `Waiting` while the hold is still running — the key may land
    /// before the window is out, and the shell asks again when it is.
    /// **The key is discarded once the capture is sealed.**
    pub fn capture_seal(&mut self, their_key: Zeroizing<[u8; 32]>) -> Result<(), Abort> {
        let me = self.keyhash();
        let (peer, cid) = {
            let a = self.active()?;
            (a.peer()?, a.ceremony_id.ok_or(Abort::NoCeremonyId)?)
        };
        let (hold, done) = {
            let a = self.active.as_mut().ok_or(Abort::NotActive)?;
            if a.hold.is_none() {
                return Err(Abort::NotActive);
            }
            if !a.hold_done {
                return Err(Abort::Waiting("the capture's window"));
            }
            (a.hold.take().expect("checked"), a.hold_done)
        };
        debug_assert!(done);
        let ms = hold.elapsed_ms(self.device.clock.as_ref());
        let frames = match hold.finish() {
            Held::Kept(frames, _prompts) => frames,
            Held::Lost(why) => {
                tracing::info!(target: "cer", ?why, "cer.capture.lost");
                return Err(abort("capture", Abort::LostHold(why)));
            }
        };
        let template = self.device.engine.template(&frames);
        // the count and the version, never a frame or the template
        tracing::info!(
            target: "cer",
            image_count = frames.len(),
            template_version = self.cfg.template_version,
            ms,
            ok = template.len() == self.cfg.seal.template_len,
            "cer.capture"
        );
        if template.len() != self.cfg.seal.template_len {
            return Err(abort("capture", Abort::TemplateLength));
        }
        let capture = Capture {
            modality: 0,
            template_version: self.cfg.template_version,
            template: template.clone(),
            frames,
        };
        let sealed = seal(&self.cfg.seal, &their_key, peer, me, cid, &capture);
        drop(their_key);
        let a = self.active()?;
        a.image_count = capture.frames.len() as u64;
        a.sealed = Some(sealed);
        a.template = Some(template);
        Ok(())
    }

    /// Step 6, as selector: read the counterparty's bundle as my own claim
    /// about it and pick its verifiers by what I recognise.
    pub fn select_verifiers(&mut self) -> Result<Vec<(Keyhash, SelectionBasis)>, Abort> {
        let me = self.keyhash();
        let a = self.active.as_ref().ok_or(Abort::NotActive)?;
        let pool = selection::pool(&a.their_bundle, &a.peer()?, &me);
        // **a verified introduction pins its subject**: the key to verify
        // a verifier's answer by and the position to reach it at came
        // with the bundle, and nothing else need supply them
        for i in &pool.introduced {
            self.contact(
                &i.introduction.identity,
                crate::contacts::How::Introduced,
                false,
            );
            let _ = self.hold_locator(&i.subject, &i.introduction.locator.bytes, false);
        }
        if !pool.candidates.is_empty() && !self.acquaintance.recognises_any(&pool) {
            tracing::warn!(target: "cer", pool = pool.candidates.len(), "cer.select.none_recognised");
            self.device.notifier.notify(Notice::NoCandidateRecognised);
        }
        let need = required(pool.n, pool.candidates.len());
        // **at least one is asked wherever one is offered** [author,
        // 2026-10-30]: the criterion is the ceiling on what the record
        // carries, and whether the one prior counterparty answers is not
        // what makes the requirement met
        let ask = attempt(pool.n, pool.candidates.len());
        let picked = selection::select(&pool, &self.acquaintance, ask);
        tracing::info!(
            target: "cer",
            n = pool.n,
            pool = pool.candidates.len(),
            required = need,
            asked = ask,
            selected = picked.len(),
            bases = ?picked.iter().map(|(_, b)| *b as u64).collect::<Vec<_>>(),
            "cer.select"
        );
        Ok(picked)
    }

    /// The query to `verifier` about the counterparty: the fuzzed profile of
    /// the person in front of me, under this ceremony.
    pub fn query_for(&mut self, verifier: Keyhash) -> Result<VerificationQuery, Abort> {
        let me = self.keyhash();
        let version = self.cfg.template_version;
        let (subject, cid, template) = {
            let a = self.active.as_ref().ok_or(Abort::NotActive)?;
            (
                a.peer()?,
                a.ceremony_id.ok_or(Abort::NoCeremonyId)?,
                // **the capture has not yielded a template yet**: the
                // queries carry the counterparty's fuzzed profile, which
                // comes from this side's frames of them, and the hold runs
                // beside the conversation on its own clock. Said as a wait,
                // not as no ceremony: a caller that put the queries the
                // moment the keep arrived met NotActive and abandoned a live
                // ceremony with a verifier selected (run 8bc1291-b1-node-1,
                // GXV, 2026-10-25)
                a.template.clone().ok_or(Abort::Waiting(
                    "a template of the counterparty from the capture",
                ))?,
            )
        };
        let profile = self.device.engine.profile(&template);
        let q = VerificationQuery {
            subject,
            querier: me,
            ceremony_id: cid,
            profile,
            template_version: version,
            verifier,
        };
        let qid = q.query_id();
        self.active()?.issued.insert(qid);
        tracing::info!(
            target: "cer",
            query = %id8(&qid),
            verifier = %id8(&verifier),
            subject = %id8(&subject),
            "cer.query.issued"
        );
        Ok(q)
    }

    /// The request that carries a consented query to its verifier.
    pub fn request(
        &mut self,
        q: &VerificationQuery,
        consent: Vec<u8>,
        basis: SelectionBasis,
    ) -> Vec<u8> {
        let bytes = QueryRequest {
            query: q.clone(),
            consent,
            selection_basis: basis as u64,
        }
        .encode();
        self.awaiting_answer(q.query_id(), q.verifier, payload::KIND_QUERY, &bytes);
        bytes
    }

    /// Note what went to a verifier, for the answer owed to it.
    pub(super) fn awaiting_answer(
        &mut self,
        query: [u8; 32],
        to: Keyhash,
        kind: u64,
        bytes: &[u8],
    ) {
        let now = self.now_s();
        if let Some(a) = self.active.as_mut() {
            a.conversation.outgoing.insert(
                query,
                crate::sequence::Outgoing {
                    to,
                    kind,
                    bytes: bytes.to_vec(),
                    at_s: now,
                    resent: false,
                },
            );
        }
    }

    /// **A query or grant unanswered at half the patience goes again**,
    /// once: the same bytes, sealed afresh, in case the first was lost on
    /// its way or refused at a full queue (`wire-format.md` §7.10).
    ///
    /// Run by `maintain`, on the kernel's own clock: nothing of this is
    /// the shell's to drive.
    pub fn resend_unanswered(&mut self, now: u64) -> Vec<Msg> {
        let half = self.cfg.query_patience_s / 2;
        let due: Vec<([u8; 32], Keyhash, u64, Vec<u8>)> = match self.active.as_mut() {
            Some(a) => a
                .conversation
                .outgoing
                .iter_mut()
                .filter(|(_, o)| !o.resent && now >= o.at_s.saturating_add(half))
                .map(|(q, o)| {
                    o.resent = true;
                    (*q, o.to, o.kind, o.bytes.clone())
                })
                .collect(),
            None => return Vec::new(),
        };
        let mut out = Vec::new();
        for (query, to, kind, bytes) in due {
            tracing::warn!(
                target: "pay",
                query = %id8(&query),
                kind = crate::diag::kind_name(kind),
                to = %id8(&to),
                "pay.resend"
            );
            match self.send_payload(to, kind, &bytes) {
                Ok(m) => out.extend(m),
                Err(why) => tracing::warn!(
                    target: "pay",
                    query = %id8(&query),
                    to = %id8(&to),
                    %why,
                    "pay.resend.refused"
                ),
            }
        }
        out
    }

    /// Step 6, as subject: consent to a query about me, or not; and where I
    /// consent, the grant for its verifier, which goes to that verifier
    /// directly and to nobody else.
    ///
    /// Consent is the subject's act under the identity key, so a device
    /// holding no seed gives none: the query is answered on the ceremony
    /// device or not at all.
    pub fn consent(&mut self, q: &VerificationQuery) -> Option<(Vec<u8>, Option<KeyGrant>)> {
        let me = self.signer.as_deref()?;
        let consent = self
            .subject
            .consent_to(me, q, self.device.notifier.as_ref())?;
        let grant =
            self.subject
                .grant_for(me, &self.store, &q.verifier, q.query_id(), self.now_s());
        if let Some(g) = &grant {
            self.awaiting_answer(
                q.query_id(),
                q.verifier,
                payload::KIND_KEY_GRANT,
                &g.encode(),
            );
        }
        // whether a key was released, never the key
        tracing::info!(
            target: "sub",
            query = %id8(&q.query_id()),
            verifier = %id8(&q.verifier),
            granted = grant.is_some(),
            "sub.grant"
        );
        Some((consent, grant))
    }

    /// As verifier: a grant from `from`.
    pub fn take_grant(&mut self, from: Keyhash, bytes: &[u8]) -> GrantOutcome {
        let Some(me) = self.signer.as_deref() else {
            return GrantOutcome::Rejected(NO_SEED);
        };
        let cx = Verifying {
            seal: &self.cfg.seal,
            me,
            ids: &self.known,
            store: &self.store,
            matcher: self.device.engine.matcher(),
        };
        self.verifier
            .take_grant(&cx, from, bytes, self.device.clock.now_ms())
    }

    /// As verifier: a query from `from`.  The person is neither asked nor
    /// told: answering is the client's background task, and design §19.6
    /// owes a verifier no warning.
    pub fn take_query(&mut self, from: Keyhash, bytes: &[u8]) -> QueryOutcome {
        let Some(me) = self.signer.as_deref() else {
            return QueryOutcome::Closed(NO_SEED);
        };
        let cx = Verifying {
            seal: &self.cfg.seal,
            me,
            ids: &self.known,
            store: &self.store,
            matcher: self.device.engine.matcher(),
        };
        self.verifier
            .take_query(&cx, from, bytes, self.device.clock.now_ms())
    }

    /// As verifier: let the bounds pass by this clock.  A query whose grant
    /// never came within the buffer is answered `unavailable`; a grant
    /// whose query never came is dropped unopened.
    pub fn expire(&mut self) -> Vec<crate::verifier::Answer> {
        let Some(me) = self.signer.as_deref() else {
            return Vec::new();
        };
        let cx = Verifying {
            seal: &self.cfg.seal,
            me,
            ids: &self.known,
            store: &self.store,
            matcher: self.device.engine.matcher(),
        };
        self.verifier.expire(&cx, self.device.clock.now_ms())
    }

    /// As querier: a response to a query I issued, verified under its
    /// verifier.  The query it answers and the verdict.
    pub fn take_response(&mut self, bytes: &[u8]) -> Result<([u8; 32], Verdict), String> {
        let out = self.take_response_in(bytes);
        if out.is_ok()
            && let Ok(r) = Response::read(bytes)
        {
            self.note_contact(&r.verifier, crate::contacts::How::Verifier);
        }
        if tracing::event_enabled!(target: "cer", tracing::Level::INFO) {
            match &out {
                Ok((q, v)) => {
                    let verifier = Response::read(bytes)
                        .map(|r| id8(&r.verifier))
                        .unwrap_or_default();
                    tracing::info!(target: "cer", query = %id8(q), %verifier, verdict = ?v, "cer.response");
                }
                Err(why) => tracing::warn!(target: "cer", %why, "cer.response.refused"),
            }
        }
        out
    }

    pub(super) fn take_response_in(&mut self, bytes: &[u8]) -> Result<([u8; 32], Verdict), String> {
        let r = Response::read(bytes)?;
        verify::response(&self.known, bytes, false).map_err(|e| e.to_string())?;
        let a = self.active.as_mut().ok_or("no ceremony")?;
        if !a.issued.contains(&r.query_id) {
            return Err("not a query I issued".into());
        }
        a.responses.push(bytes.to_vec());
        a.conversation.outgoing.remove(&r.query_id);
        Ok((r.query_id, r.verdict))
    }

    /// As subject: the copy of a response about me.
    pub fn take_response_copy(&mut self, bytes: &[u8]) -> Result<[u8; 32], String> {
        let me = self.signer.as_deref().ok_or(NO_SEED)?;
        let out = self.subject.take_response_copy(me, &self.known, bytes);
        if let (Ok(q), Some(a)) = (&out, self.active.as_mut()) {
            a.conversation.outgoing.remove(q);
        }
        match &out {
            Ok(q) => tracing::info!(target: "sub", query = %id8(q), "sub.response_copy"),
            Err(why) => tracing::warn!(target: "sub", %why, "sub.response_copy.refused"),
        }
        out
    }

    /// The responses I gathered about the counterparty.
    pub fn responses(&self) -> Vec<Vec<u8>> {
        self.active
            .as_ref()
            .map(|a| a.responses.clone())
            .unwrap_or_default()
    }

    /// The parties this client is peered with (design §6.3), from the
    /// peering records it holds.
    pub fn peers(&self) -> Vec<Keyhash> {
        let me = self.public.keyhash;
        let mut out = self.store.peers(&me);
        // and the peerings the horizon holds of this client: a client
        // that lost its archive has those from the serving node's replay
        // before its own records come back (design §6.3, §10.2)
        for p in self.horizon.peers_of(&me) {
            if !out.contains(&p) {
                out.push(p);
            }
        }
        out
    }

    /// Who is in front of this device in the active ceremony, where one is
    /// under way and the first code has named them.
    pub fn counterparty(&self) -> Option<Keyhash> {
        self.active.as_ref().and_then(|a| a.counterparty)
    }

    /// **The parties this client has met**, as a nominee list: the
    /// acquaintance it keeps from its own records, less itself and less
    /// `except` (the counterparty of the meeting at hand, who cannot
    /// witness it), at most ten [ruled, author, 2026-10-10: witnesses are
    /// required where available].
    pub fn met(&self, except: Option<&Keyhash>) -> Vec<Keyhash> {
        let me = self.keyhash();
        let mut out: Vec<Keyhash> = self
            .acquaintance
            .met
            .iter()
            .filter(|p| **p != me && Some(*p) != except)
            .copied()
            .collect();
        out.truncate(10);
        out
    }

    /// The two nominee lists of the active ceremony: mine, then theirs.
    pub fn nominees(&self) -> (Vec<Keyhash>, Vec<Keyhash>) {
        self.active
            .as_ref()
            .map(|a| {
                (
                    a.my_nominees.iter().copied().collect(),
                    a.their_nominees.clone(),
                )
            })
            .unwrap_or_default()
    }

    /// **How far the engagement has got**: the nominees reached, of those
    /// nominated (kind 20) [author, 2026-10-19].  A shell shows the pair
    /// while the opening runs; a nominee still unreached when the set
    /// crosses was unavailable and is not offered to the prune.
    #[must_use]
    pub fn nominees_engaged(&self) -> (usize, usize) {
        self.active
            .as_ref()
            .map(|a| (a.engaged_to.len(), a.my_nominees.len()))
            .unwrap_or_default()
    }

    /// What a nominee is asked to witness.
    pub fn witness_request(&self) -> Result<WitnessRequest, Abort> {
        let a = self.active.as_ref().ok_or(Abort::NotActive)?;
        let ceremony_id = a.ceremony_id.ok_or(Abort::NoCeremonyId)?;
        let peer = a.peer()?;
        let parts = participants(self.keyhash(), peer);
        // both introductions, in the participants' order: the
        // counterparty's from the locator its intent stated outright
        let mine = self.own_introduction()?;
        let theirs = self
            .introduction_of(&peer)
            .ok_or(Abort::Waiting("the counterparty's locator"))?;
        let introductions = if parts[0] == self.keyhash() {
            [mine, theirs]
        } else {
            [theirs, mine]
        };
        let req = WitnessRequest {
            ceremony_id,
            participants: parts,
            started_at: a.started_at,
            handle: a.handle,
            introductions,
        };
        tracing::info!(
            target: "cer",
            ceremony = %id8(&req.ceremony_id),
            nominees = a.my_nominees.len(),
            "cer.witness.asked"
        );
        Ok(req)
    }

    /// The engagement this side sends its nominees (kind 20): the handle
    /// minted at `begin`, the claimed start, and the counterparty where a
    /// code has named one.
    pub fn engagement(&self) -> Result<crate::conversation::Engagement, Abort> {
        let a = self.active.as_ref().ok_or(Abort::NotActive)?;
        Ok(crate::conversation::Engagement {
            handle: a.handle,
            started_at: a.started_at,
            counterparty: a.counterparty,
        })
    }

    /// As nominee: the engagement itself (kind 20) [author, 2026-10-19],
    /// held so the trace that follows has somewhere to land and the later
    /// request something to close.  The claimed start is checked against
    /// this clock as a request's is; held ceremonies are bounded as
    /// `witnessing` is, the oldest claimed start going.
    pub fn take_engagement(&mut self, from: Keyhash, e: &crate::conversation::Engagement) -> bool {
        if self.engaged.contains_key(&e.handle) {
            return true;
        }
        if witness_check(e.started_at, self.now_s(), self.cfg.clock_tolerance_s).is_err() {
            tracing::warn!(
                target: "cer",
                from = %id8(&from),
                why = "the claimed start is outside this clock's tolerance",
                "cer.witness.declined"
            );
            return false;
        }
        if self.engaged.len() >= crate::sequence::PENDING_WITNESS_REQUESTS {
            let oldest = self
                .engaged
                .iter()
                .min_by_key(|(_, e)| e.started_at)
                .map(|(k, _)| *k);
            if let Some(k) = oldest {
                self.engaged.remove(&k);
            }
        }
        let held_ms = self.device.clock.now_ms();
        tracing::info!(
            target: "cer",
            handle = %id8(&e.handle),
            from = %id8(&from),
            held = self.engaged.len() + 1,
            "cer.witness.engaged_by"
        );
        self.engaged.insert(
            e.handle,
            crate::sequence::Engaged {
                from,
                started_at: e.started_at,
                counterparty: e.counterparty,
                ceremony_id: None,
                trace: Vec::new(),
                held_ms,
            },
        );
        true
    }

    /// **How many ceremonies this client holds as a witness**: the
    /// requests it accepted and has not closed (`light-client-requirements.md`
    /// §1.2's bound).
    #[must_use]
    pub fn witnessing_count(&self) -> usize {
        self.witnessing.len()
    }

    /// **What this client watched under `handle`**: each trace event as
    /// `(event, value, arrival)`, the arrival by this device's clock in
    /// milliseconds [author, 2026-10-19].  The pattern is what a witness
    /// attests from (design §7.1 item 9), so it is the witness's to read.
    #[must_use]
    pub fn observed_trace(&self, handle: &[u8; 32]) -> Vec<(u64, u64, u64)> {
        self.engaged
            .get(handle)
            .map(|e| e.trace.clone())
            .unwrap_or_default()
    }

    /// As nominee: one event of the trace (kind 21), from the party that
    /// engaged this client and nobody else.  The confirmation fixes the
    /// ceremony-id the later request must repeat (CER-70); every event's
    /// arrival is kept on this clock, the pattern being the evidence
    /// (design §7.1 item 9).
    pub fn take_trace(&mut self, from: Keyhash, t: &crate::conversation::Trace) -> bool {
        let now = self.device.clock.now_ms();
        let Some(e) = self.engaged.get_mut(&t.handle) else {
            return false;
        };
        if e.from != from {
            return false;
        }
        use crate::conversation::TraceEvent::*;
        let (code, value) = match t.event {
            Shape { mine, theirs } => (0, mine.max(theirs)),
            Inbound(i) => (1, i),
            Outbound(i) => (2, i),
            Confirmed(cid) => {
                e.ceremony_id = Some(cid);
                (3, 0)
            }
        };
        e.trace.push((code, value, now));
        // **the arrival, on this clock, in the stream** [author,
        // 2026-10-19]: what a witness attests from is the pattern these
        // offsets make, so a run is read by whether they spread across the
        // exchange or arrive together at its end (design §7.1 items 3, 9)
        let since_ms = now.saturating_sub(e.held_ms);
        let seen = e.trace.len();
        tracing::info!(
            target: "cer",
            handle = %id8(&t.handle),
            from = %id8(&from),
            event = match code {
                0 => "shape",
                1 => "inbound",
                2 => "outbound",
                _ => "confirmed",
            },
            value,
            since_ms,
            seen,
            "cer.witness.watched"
        );
        true
    }

    /// As nominee: witness, or decline.  The claimed start must be within
    /// tolerance of this clock (`light-client-requirements.md` §1.2); the
    /// person is told, not asked (design Appendix A.3).  The flags attest
    /// what was observed: the protocol ran, both were responsive, and the
    /// latency bound where a latency channel passed.
    ///
    /// Asked again for a ceremony already held, by the other participant
    /// or as a repeat, the answer given stands.  At most
    /// [`crate::sequence::PENDING_WITNESS_REQUESTS`] ceremonies are held
    /// at once, the holder's own bound as the other bounds are: past it
    /// the one with the oldest claimed start goes.
    pub fn take_witness_request(&mut self, req: &WitnessRequest) -> Option<u64> {
        if let Some(w) = self.witnessing.get(&req.ceremony_id) {
            return Some(w.flags);
        }
        // **both participants, by the introductions the request carries**
        // [author, 2026-11-15]: the answer and every leg after it go to
        // both, and this client holds a locator for its nominator alone.
        // One that does not read, or names a party other than the one
        // beside it, reaches nobody: declined (CER-033)
        for (who, intro) in req.participants.iter().zip(&req.introductions) {
            if *who == self.keyhash() {
                continue;
            }
            match self.take_introduction(intro) {
                Ok(taken) if taken == *who => {}
                Ok(_) => {
                    tracing::warn!(
                        target: "cer",
                        ceremony = %id8(&req.ceremony_id),
                        why = "an introduction naming a party the request does not",
                        "cer.witness.declined"
                    );
                    return None;
                }
                Err(e) => {
                    tracing::warn!(
                        target: "cer",
                        ceremony = %id8(&req.ceremony_id),
                        why = %format!("an introduction that does not read: {e}"),
                        "cer.witness.declined"
                    );
                    return None;
                }
            }
        }
        // **The request closes an engagement** [author, 2026-10-19]: a
        // request whose handle this client never watched binds nothing it
        // observed, and a ceremony-id disagreeing with the trace's
        // confirmation means the sequence it watched is not the ceremony
        // it is asked to sign.  Both decline (CER-70).
        match self.engaged.get(&req.handle) {
            None => {
                tracing::warn!(
                    target: "cer",
                    ceremony = %id8(&req.ceremony_id),
                    why = "a request whose engagement this client never watched",
                    "cer.witness.declined"
                );
                return None;
            }
            Some(e) => {
                if e.ceremony_id.is_some_and(|cid| cid != req.ceremony_id) {
                    tracing::warn!(
                        target: "cer",
                        ceremony = %id8(&req.ceremony_id),
                        why = "the ceremony-id disagrees with the trace's confirmation",
                        "cer.witness.declined"
                    );
                    return None;
                }
                if let Some(cp) = e.counterparty
                    && !req.participants.contains(&cp)
                {
                    tracing::warn!(
                        target: "cer",
                        ceremony = %id8(&req.ceremony_id),
                        why = "the request names a meeting the engagement did not",
                        "cer.witness.declined"
                    );
                    return None;
                }
            }
        }
        if witness_check(req.started_at, self.now_s(), self.cfg.clock_tolerance_s).is_err() {
            tracing::warn!(
                target: "cer",
                ceremony = %id8(&req.ceremony_id),
                why = "the claimed start is outside this clock's tolerance",
                "cer.witness.declined"
            );
            return None;
        }
        let flags = 3;
        let mut evicted = false;
        if self.witnessing.len() >= crate::sequence::PENDING_WITNESS_REQUESTS {
            let oldest = self
                .witnessing
                .iter()
                .min_by_key(|(_, w)| w.request.started_at)
                .map(|(k, _)| *k);
            if let Some(k) = oldest {
                self.witnessing.remove(&k);
                evicted = true;
            }
        }
        tracing::info!(
            target: "cer",
            ceremony = %id8(&req.ceremony_id),
            flags,
            evicted,
            held = self.witnessing.len() + 1,
            "cer.witness.answered"
        );
        self.witnessing.insert(
            req.ceremony_id,
            crate::sequence::Witnessing {
                request: req.clone(),
                flags,
                held_ms: self.device.clock.now_ms(),
                pending: None,
                observed: BTreeSet::new(),
            },
        );
        Some(flags)
    }

    /// The back-pointers this client would supply for a proposed body.
    pub fn back_pointers(&self) -> Vec<Txid> {
        let back = self.archive.next_back_pointers();
        tracing::debug!(target: "cer", count = back.len(), "cer.back_pointers");
        back
    }

    /// Step 7, as proposer: the body everyone will sign.  Responses from
    /// both sides, sorted as the body requires; the disclosure set with
    /// fresh salts; the witnesses that accepted.
    pub fn propose(
        &mut self,
        their_responses: Vec<Vec<u8>>,
        witnesses: Vec<Witness>,
    ) -> Result<(Proposal, DisclosureSet), Abort> {
        let me = self.keyhash();
        let now = self.now_s();
        let salts: [[u8; 16]; 6] = std::array::from_fn(|_| self.random::<16>());
        let (retention, their_retention) =
            (self.cfg.retention_years, self.active()?.their_retention);
        let mine_back = self.archive.next_back_pointers();
        let a = self.active()?;
        let parts = participants(me, a.peer()?);
        let (r0, r1) = if parts[0] == me {
            (retention, their_retention)
        } else {
            (their_retention, retention)
        };
        let values = [
            record::capture_value(0, a.image_count, 0, 1),
            record::empty_location_value(),
            record::integrity_value(false, 0),
            record::retention_value(r0),
            record::integrity_value(false, 0),
            record::retention_value(r1),
        ];
        let set = disclosures(values, salts);
        let mut responses = a.responses.clone();
        responses.extend(their_responses);
        sort_responses(&mut responses);
        // **No witness proposes anyway** [author, 2026-10-19]: there is
        // no floor (`wire-format.md` §3.2), the absent field stays
        // readable in the signed body forever, and the readers it matters
        // to — the participants and the patrons who later review their
        // archives — weigh it there (design §7.1.1, §13.2).  The
        // formation subtype remains the genesis pair's shape alone.
        let formation = witnesses.is_empty() && {
            let counterparty = a.peer()?;
            // the counterparty's back-pointers where the conversation has
            // carried them; a driver that hands them to review instead
            // has the codec's genesis rule catch a pair that is not fresh
            let theirs = a.conversation.back.get(&counterparty);
            responses.is_empty()
                && mine_back == vec![rhtn_archive::genesis(&me)]
                && theirs.is_none_or(|t| *t == vec![rhtn_archive::genesis(&counterparty)])
        };
        // **a party signs once.** A nominee both participants named answers
        // both and is handed here twice; the record has one place for it,
        // and the body must be the same whichever side proposes, so the
        // place is attributed to the participant that sorts first.
        let witnesses = {
            let rank = |n: &Keyhash| parts.iter().position(|p| p == n);
            let mut kept: Vec<Witness> = Vec::with_capacity(witnesses.len());
            for w in witnesses {
                match kept.iter_mut().find(|k| k.keyhash == w.keyhash) {
                    Some(k) => {
                        if rank(&w.nominated_by) < rank(&k.nominated_by) {
                            *k = w;
                        }
                    }
                    None => kept.push(w),
                }
            }
            kept
        };
        let proposal = Proposal {
            started_at: a.started_at,
            finalized_at: now,
            participants: parts,
            witnesses,
            responses,
            root: disclosure_root(&set),
            formation,
        };
        tracing::info!(
            target: "cer",
            witnesses = proposal.witnesses.len(),
            responses = proposal.responses.len(),
            formation,
            took_ms = self.since_begin_ms(),
            "cer.propose"
        );
        Ok((proposal, set))
    }

    /// The checks every signer makes on a proposal: the root is the root
    /// of the set shown, and the body carries my own back-pointers at my
    /// position.  Then the participant's own (`light-client-requirements.md`
    /// §1.1, §1.4), and the person is told where their nominees are absent
    /// or outnumbered.  Signing is the last thing that happens.
    pub fn review_and_sign(
        &mut self,
        proposal: &Proposal,
        set: &DisclosureSet,
        back: &[Vec<Txid>],
    ) -> Result<Vec<u8>, Abort> {
        let me = self.keyhash();
        if proposal.root != disclosure_root(set) {
            return Err(abort("review_and_sign", Abort::RootMismatch));
        }
        self.check_back(proposal, back)?;
        let held = self
            .active
            .as_ref()
            .and_then(|a| a.ceremony_id)
            .map(|cid| self.subject.responses_for(&cid))
            .unwrap_or_else(|| self.subject.responses.clone());
        let mine = self
            .active
            .as_ref()
            .map(|a| a.my_nominees.clone())
            .unwrap_or_default();
        participant_check(&me, proposal, &mine, &held, self.device.notifier.as_ref())
            .map_err(|r| abort("review_and_sign", Abort::Refused(r)))?;
        let entries = self
            .signer()?
            .sign_entries(aad::ENVELOPE, &proposal.body(back));
        tracing::info!(
            target: "cer",
            role = "participant",
            signers = proposal.signers().len(),
            "cer.review"
        );
        Ok(entries)
    }

    /// As witness: sign the ceremony I accepted, and only that one.
    pub fn witness_sign(
        &mut self,
        proposal: &Proposal,
        back: &[Vec<Txid>],
    ) -> Result<Vec<u8>, Abort> {
        let held = self.witnessing.values().find(|w| {
            w.request.started_at == proposal.started_at
                && w.request.participants == proposal.participants
        });
        let Some(w) = held else {
            return Err(abort("witness_sign", Abort::NotActive));
        };
        // **The window, on this clock, from this client's own receipt of
        // the request** (design §7.1 item 9;
        // `light-client-requirements.md` §1.2) [author, 2026-10-21]. The
        // participants will have been at it longer by now — the engagement
        // and the codes precede the request, and the channels, the capture
        // and the verification run inside the interval being timed — and
        // **a participant's claim about elapsed time neither shortens nor
        // lengthens it**, which is why `started_at` is not consulted here.
        // Withheld rather than refused: the answer is a signature or
        // nothing (`wire-format.md` §7.10.2).
        let waited_ms = self.device.clock.now_ms().saturating_sub(w.held_ms);
        let window_ms = self.cfg.witness_window_s * 1_000;
        if self.cfg.witness_window_s != 0 && waited_ms < window_ms {
            tracing::info!(
                target: "cer",
                ceremony = %id8(&w.request.ceremony_id),
                waited_ms,
                window_s = self.cfg.witness_window_s,
                "cer.witness.withheld"
            );
            return Err(Abort::Waiting("the window has not matured on this clock"));
        }
        self.check_back(proposal, back)?;
        let entries = self
            .signer()?
            .sign_entries(aad::ENVELOPE, &proposal.body(back));
        tracing::info!(
            target: "cer",
            role = "witness",
            signers = proposal.signers().len(),
            "cer.review"
        );
        Ok(entries)
    }

    pub(super) fn check_back(&self, proposal: &Proposal, back: &[Vec<Txid>]) -> Result<(), Abort> {
        let me = self.keyhash();
        let pos = proposal
            .signers()
            .iter()
            .position(|s| *s == me)
            .ok_or(Abort::NotActive)?;
        if back.get(pos) != Some(&self.archive.next_back_pointers()) {
            return Err(abort("check_back", Abort::BackPointers));
        }
        Ok(())
    }

    /// The retention this client declares at its next intent, in whole
    /// years (design §7.5.1).
    pub fn retention_years(&self) -> u64 {
        self.cfg.retention_years
    }

    /// Declare a retention for the ceremonies from here on, in whole years
    /// (design §7.5.1; `light-client-requirements.md` §1.3: the person's
    /// own horizon).  Refused at zero, and while a ceremony is under way, whose
    /// intent already carries the figure the body will state.
    pub fn set_retention_years(&mut self, years: u64) -> Result<(), &'static str> {
        if years == 0 {
            return Err("a retention is at least one year");
        }
        if self.active.is_some() {
            return Err("a ceremony is under way and has declared its retention");
        }
        tracing::info!(
            target: "cer",
            from = self.cfg.retention_years,
            to = years,
            "cer.retention"
        );
        self.cfg.retention_years = years;
        Ok(())
    }

    /// Drop the ceremony under way without a record: nothing sealed is
    /// filed, and the contributions and the template go with it.
    pub fn abandon(&mut self) {
        tracing::info!(
            target: "cer",
            active = self.active.is_some(),
            took_ms = self.since_begin_ms(),
            "cer.abandon"
        );
        self.active = None;
        self.last_local = None;
        self.local_seen_nonces.clear();
        self.subject.responses.clear();
        self.drop_legs();
    }

    /// The legs still queued for peers this ceremony never reached go with
    /// it (see [`crate::payload::PayloadState::drop_legs`]).
    pub(super) fn drop_legs(&mut self) {
        let dropped = self.payload.drop_legs();
        if dropped > 0 {
            tracing::info!(target: "cer", dropped, "cer.pending.dropped");
        }
    }

    /// The record, finalized: appended to my archive and kept; as a
    /// participant, the sealed capture of the counterparty and the row for
    /// the capture they hold of me are filed under it, the disclosure set
    /// is kept as record state, and
    /// the ceremony's window closes with everything it counted.
    pub fn finalize(
        &mut self,
        envelope: &[u8],
        set: Option<&DisclosureSet>,
    ) -> Result<Txid, Abort> {
        let rec = Record::parse(envelope).map_err(|e| abort("finalize", Abort::Record(e)))?;
        verify::envelope(&self.known, envelope)
            .map_err(|e| abort("finalize", Abort::Record(e.to_string())))?;
        let txid = rec.txid;
        let finalized_at = rec.effective;
        let parts = rec.participants();
        let signers = rec.signers.len();
        self.archive
            .append(rec.clone())
            .map_err(|e| abort("finalize", Abort::Record(e)))?;
        self.store.records.insert(txid, envelope.to_vec());
        // the ceremony closes only where this record is its own: a witness
        // in a ceremony of its own at the same time keeps that one
        let mine = parts.contains(&self.keyhash());
        // **every signer of a record of mine is a party dealt with**
        // (`light-client-requirements.md` §4.3): the counterparty, and each
        // witness that attested — captured here, the one place both the
        // conversation and a driver that gathers signatures itself arrive
        if mine {
            let me = self.keyhash();
            for s in rec.signers.clone() {
                if s == me {
                    continue;
                }
                let how = if parts.contains(&s) {
                    crate::contacts::How::Counterparty
                } else {
                    crate::contacts::How::Nominee
                };
                self.note_contact(&s, how);
            }
        }
        tracing::info!(
            target: "cer",
            txid = %id8(&txid),
            signers,
            mine,
            took_ms = self.since_begin_ms(),
            "cer.finalize"
        );
        // taken, not moved out of: `Active`'s `Drop` wipes the ceremony's
        // key material, and a type with a destructor cannot be dismantled
        // field by field.  Nothing secret is copied on the way past: what
        // `store.own` keeps is the counterparty and the ceremony's id, the
        // capture key being derived from the identity root when wanted
        // (design §7.5.2.6)
        if mine {
            self.drop_legs();
        }
        if let Some(mut a) = self.active.take_if(|_| mine) {
            let peer = a.peer()?;
            // preserve the optical ceremony's local session key in memory for
            // a bounded 5-minute window so post-ceremony Adoption and Peering
            // frames can cross the Bluetooth bearer authenticated to this meeting
            let expires_at = Some(self.now_s().saturating_add(Self::LOCAL_SESSION_TTL_S));
            self.last_local = match (a.their_contribution, a.ceremony_id) {
                (Some(theirs), Some(cid)) => Some(LocalSession {
                    peer,
                    cid,
                    key: crate::keys::session_key(
                        (&self.public.keyhash, &a.contribution),
                        (&peer, &theirs),
                    ),
                    expires_at,
                }),
                _ => None,
            };
            // the meeting's point goes with its result, the next meeting
            // replacing it whether or not that one carried any
            self.met_node = a.their_node.take().map(|n| (peer, n));
            if let Some(sealed) = a.sealed.take() {
                self.store.sealed.insert(txid, sealed);
            }
            self.store.own.insert(
                txid,
                OwnCapture {
                    counterparty: peer,
                    ceremony_id: a.ceremony_id.unwrap_or([0; 32]),
                    finalized_at,
                },
            );
            if let Some(set) = set {
                self.store.disclosures.insert(txid, set.clone());
            }
            self.subject.close_window();
            self.subject.responses.clear();
            self.refresh_acquaintance();
        }
        // witnessed and done: the ceremony this record closes is no
        // longer pending
        self.witnessing
            .retain(|_, w| !w.request.participants.iter().all(|p| parts.contains(p)));
        // the record goes up to be flooded, whether this client was a
        // participant or a witness: a witness holds it and its signature
        // is in it, so it is as much the witness's to propagate
        self.outbox.push(Msg::Record(envelope.to_vec()));
        self.changed.insert(rhtn_model::Noun::Meetings);
        Ok(txid)
    }
}
