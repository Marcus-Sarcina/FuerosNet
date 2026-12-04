use super::*;

#[uniffi::export]
impl Participant {
    /// One turn of the hold: a frame taken on the camera, prompted where a
    /// prompt falls now.  Says when the next is due, how many frames are
    /// kept, whether a template is in hand for the queries, and whether the
    /// window has elapsed.  A lost hold is refused with its reason, and the
    /// ceremony is over.
    pub fn capture_tick(&self) -> Result<CaptureTurn, Refused> {
        self.call_plain("capture_tick", || {
            self.handle
                .with_blocking(|c| c.capture_tick())
                .map(|t| CaptureTurn {
                    done: t.done,
                    next_ms: t.next_ms,
                    frames: t.frames,
                    template_ready: t.template_ready,
                    face: t.face,
                    away_ms: t.away_ms,
                })
                .map_err(|a| Refused::new(format!("{a:?}")))
        })
    }

    /// Seal the capture under the counterparty's key once the window has
    /// elapsed; refused with `Waiting` while it has not.  **The key is
    /// discarded once the capture is sealed**, every copy the kernel made
    /// of it zeroed by the time this returns; the bytes the shell handed in
    /// are the shell's to wipe.
    pub fn capture_seal(&self, their_key: Vec<u8>) -> Result<(), Refused> {
        self.call("capture_seal", || {
            let their_key = zeroize::Zeroizing::new(their_key);
            let k = their_key
                .as_slice()
                .try_into()
                .map(zeroize::Zeroizing::<[u8; 32]>::new)
                .map_err(|_| Refused::new("a capture key is 32 bytes"))?;
            self.handle.with_blocking(move |c| {
                c.capture_seal(k)
                    .map_err(|a| Refused::new(format!("{a:?}")))
            })
        })
    }

    /// Run the guided capture of the counterparty, sealed under the key
    /// they supplied.  **The key is discarded once the capture is sealed**,
    /// and discarded means wiped: every copy the kernel made of it is
    /// zeroed by the time this returns, so this client holds no
    /// decryptable likeness of them.  The bytes the shell handed in are
    /// the shell's to wipe.
    pub fn capture(&self, their_key: Vec<u8>) -> Result<(), Refused> {
        self.call("capture", || {
            let their_key = zeroize::Zeroizing::new(their_key);
            let k = their_key
                .as_slice()
                .try_into()
                .map(zeroize::Zeroizing::<[u8; 32]>::new)
                .map_err(|_| Refused::new("a capture key is 32 bytes"))?;
            self.handle
                .with_blocking(move |c| c.capture(k).map_err(|a| Refused::new(format!("{a:?}"))))
        })
    }

    /// The query to put to one selected verifier (`wire-format.md` §5.5),
    /// encoded as the verifier will read it.
    pub fn query_for(&self, verifier: Id) -> Result<Vec<u8>, Refused> {
        self.call("query_for", || {
            let v = keyhash(&verifier).ok_or_else(|| Refused::new("a verifier is 32 bytes"))?;
            self.handle.with_blocking(move |c| {
                c.query_for(v)
                    .map(|q| q.encode())
                    .map_err(|a| Refused::new(format!("{a:?}")))
            })
        })
    }

    /// The request that carries a query, the subject's consent and the
    /// basis the verifier was selected on.
    pub fn request(
        &self,
        query: Vec<u8>,
        consent: Vec<u8>,
        basis: u32,
    ) -> Result<Vec<u8>, Refused> {
        self.call("request", || {
            let b = basis_of(basis)?;
            self.handle.with_blocking(move |c| {
                let q =
                    rhtn_client::query::VerificationQuery::decode(&query).map_err(Refused::new)?;
                Ok(c.request(&q, consent, b))
            })
        })
    }

    /// Take a request put to this client as a verifier.
    ///
    /// Nothing where the grant it needs has not arrived — it waits, bounded
    /// — and a refusal where the input is not evidence, since **no signed
    /// response is fabricated** for one.
    pub fn take_query(&self, from: Id, bytes: Vec<u8>) -> Result<Option<Answered>, Refused> {
        self.call("take_query", || {
            let f = keyhash(&from).ok_or_else(|| Refused::new("a requester is 32 bytes"))?;
            self.handle
                .with_blocking(move |c| match c.take_query(f, &bytes) {
                    rhtn_client::verifier::QueryOutcome::Answered(a) => Ok(Some(answered_of(&a))),
                    rhtn_client::verifier::QueryOutcome::AwaitingGrant => Ok(None),
                    rhtn_client::verifier::QueryOutcome::Closed(why) => Err(Refused::new(why)),
                })
        })
    }

    /// Take a capture key released to this client as a verifier.
    pub fn take_grant(&self, from: Id, bytes: Vec<u8>) -> Result<Option<Answered>, Refused> {
        self.call("take_grant", || {
            let f = keyhash(&from).ok_or_else(|| Refused::new("a subject is 32 bytes"))?;
            self.handle
                .with_blocking(move |c| match c.take_grant(f, &bytes) {
                    rhtn_client::verifier::GrantOutcome::Answered(a) => Ok(Some(answered_of(&a))),
                    rhtn_client::verifier::GrantOutcome::Buffered
                    | rhtn_client::verifier::GrantOutcome::Ignored => Ok(None),
                    rhtn_client::verifier::GrantOutcome::Rejected(why) => Err(Refused::new(why)),
                })
        })
    }

    /// Take a verifier's response about the counterparty, handed in by
    /// the shell; one that arrives on the end-to-end path is taken by the
    /// kernel and surfaces as [`crate::net::Event::Answered`].
    pub fn take_response(&self, bytes: Vec<u8>) -> Result<(), Refused> {
        self.call("take_response", || {
            self.handle
                .with_blocking(move |c| c.take_response(&bytes).map(|_| ()).map_err(Refused::new))
        })
    }

    /// The responses gathered so far, as they will sit in the body.
    #[must_use]
    pub fn gathered(&self) -> Vec<Vec<u8>> {
        self.call_plain("gathered", || self.handle.with_blocking(|c| c.responses()))
    }

    /// Who each side nominated: this client's, then the counterparty's.
    #[must_use]
    pub fn nominees(&self) -> Nominees {
        self.call_plain("nominees", || {
            self.handle.with_blocking(|c| {
                let (mine, theirs) = c.nominees();
                Nominees {
                    mine: mine.iter().map(id_of).collect(),
                    theirs: theirs.iter().map(id_of).collect(),
                }
            })
        })
    }

    /// **Hold a party as a contact by its key material alone**: what a
    /// shell does with a key handed over without a locator. Such a contact
    /// cannot be dialled (there is no address to dial) but it is a party
    /// this client chose, so a direct path the party offers is opened
    /// (design §12.6.3). The bench uses it to stand in for the meeting a
    /// witness and its nominator would have had.
    pub fn hold_contact(&self, material: Vec<u8>) -> Result<Id, Refused> {
        self.call("hold_contact", || {
            let who = self.handle.with_blocking(move |c| {
                let identity = rhtn_crypto::Identity::from_key_material(&material)
                    .ok_or_else(|| Refused::new("not key material"))?;
                c.contact(&identity, rhtn_client::contacts::How::Introduced, true);
                Ok::<_, Refused>(identity.keyhash)
            })?;
            self.save()?;
            Ok(id_of(&who))
        })
    }

    /// **Forget a contact** (`light-client-requirements.md` §4.3: the
    /// contacts are this client's own, bounded and pruned by it).  Whether
    /// one was held.  The bench's way of taking something out of the
    /// dataset to watch a peer's copy bring it back (design §6.3).
    pub fn forget_contact(&self, who: Id) -> Result<bool, Refused> {
        self.call("forget_contact", || {
            let k = keyhash(&who).ok_or_else(|| Refused::new("a contact is 32 bytes"))?;
            let had = self
                .handle
                .with_blocking(move |c| c.store.contacts.remove(&k).is_some());
            self.save()?;
            Ok(had)
        })
    }

    /// **Forget every contact** (the bench's lever, design §6.3): the
    /// store's contacts go, how many is answered, and the next round's
    /// returned blob is what brings them back.
    pub fn forget_contacts(&self) -> Result<u32, Refused> {
        self.call("forget_contacts", || {
            let n = self.handle.with_blocking(|c| c.forget_contacts());
            self.save()?;
            Ok(n as u32)
        })
    }

    /// **The provider credentials this operator holds**, opaque to the
    /// kernel (`light-client-requirements.md` §2, §10): what a launch flow
    /// speaks to a hosting provider with, carried in the backup under the
    /// identity (design §13.7.1, ARC-28) and never in the archive.  The
    /// shell decides the bytes' shape; the kernel keeps and carries them.
    #[must_use]
    pub fn provider_credentials(&self) -> Option<Vec<u8>> {
        self.call_plain("provider_credentials", || {
            self.handle.with_blocking(|c| c.provider_credential.clone())
        })
    }

    /// Hold `bytes` as the provider credentials from now on, or none where
    /// empty; written at once, since what a device loss would take away
    /// is exactly this.
    pub fn hold_provider_credentials(&self, bytes: Vec<u8>) -> Result<(), Refused> {
        self.call("hold_provider_credentials", || {
            self.handle.with_blocking(move |c| {
                c.provider_credential = if bytes.is_empty() { None } else { Some(bytes) };
            });
            self.save()
        })
    }

    /// **Forget every sealed capture held of `subject`**: how many went.
    /// The bench's act, over adb, for the verifier that is asked about a
    /// party it holds nothing on (VER-008's unavailable answer, its own
    /// held evidence refuting the basis claimed for it), which no meeting
    /// produces by itself since a subject introduces only parties it has
    /// met [author, 2026-10-25: a tethered wipe, never a screen control].
    pub fn forget_captures(&self, subject: Id) -> Result<u64, Refused> {
        self.call("forget_captures", || {
            let k = keyhash(&subject).ok_or_else(|| Refused::new("a subject is 32 bytes"))?;
            let n = self.handle.with_blocking(move |c| {
                let before = c.store.sealed.len();
                c.store.sealed.retain(|_, s| s.subject != k);
                (before - c.store.sealed.len()) as u64
            });
            self.save()?;
            Ok(n)
        })
    }

    /// **This client's own introduction** (`wire-format.md` §2.3): its key
    /// material and encryption key with its own signed locator, for
    /// another party to take with
    /// [`Participant::take_introduction`] and hold it by.
    pub fn own_introduction(&self) -> Result<Vec<u8>, Refused> {
        self.call("own_introduction", || {
            self.handle
                .with_blocking(|c| c.own_introduction())
                .map_err(|a| Refused::new(format!("{a:?}")))
        })
    }

    /// **Take an introduction** (`wire-format.md` §2.3): somebody's key
    /// material and a locator of theirs, scanned or pasted, which is the
    /// one way a person brings a party into this client without having
    /// met them (`light-client-requirements.md` §1.4). The party, or why
    /// not.
    ///
    /// The state is written here, so an intake survives a restart.
    pub fn take_introduction(&self, bytes: Vec<u8>) -> Result<Id, Refused> {
        self.call("take_introduction", || {
            let who = self
                .handle
                .with_blocking(move |c| c.take_introduction(&bytes))
                .map_err(Refused::new)?;
            self.pin_known();
            self.save()?;
            Ok(id_of(&who))
        })
    }

    /// **Take whatever an intake code carries**: a card (`wire-format.md`
    /// §2.4), a bare introduction (§2.3), or a node's
    /// endpoint record (§7.6). The kernel decides which by parsing, so
    /// nobody has to be asked what kind of code they were handed.
    ///
    /// What it was, and whom it was about.
    pub fn take_intake(&self, bytes: Vec<u8>) -> Result<Intake, Refused> {
        self.call("take_intake", || {
            let took = self.handle.with_blocking(move |c| {
                if let Ok(who) = c.take_card(&bytes) {
                    return Ok(Intake {
                        kind: "an introduction, with where its anchor answers".into(),
                        who: id_of(&who),
                    });
                }
                if let Ok(who) = c.take_introduction(&bytes) {
                    return Ok(Intake {
                        kind: "an introduction".into(),
                        who: id_of(&who),
                    });
                }
                match c.take_endpoint(&bytes) {
                    Ok(node) => Ok(Intake {
                        kind: "where a node answers".into(),
                        who: id_of(&node),
                    }),
                    Err(why) => Err(why),
                }
            });
            let took = took.map_err(Refused::new)?;
            self.pin_known();
            self.save()?;
            Ok(took)
        })
    }

    /// **This client's own code to hand over** (`wire-format.md` §2.4):
    /// its introduction with the anchor of its own locator and the record
    /// of where that anchor answers. Refused where it cannot say where it
    /// sits, or holds no record for its anchor — a card nobody could act
    /// on is not offered.
    pub fn own_card(&self) -> Result<Vec<u8>, Refused> {
        self.call("own_card", || {
            self.handle
                .with_blocking(|c| c.own_card())
                .map_err(|a| Refused::new(format!("{a:?}")))
        })
    }

    /// **Take a node's endpoint record** (`wire-format.md` §7.6): where
    /// **Take a node's endpoint record** (`wire-format.md` §7.6): where
    /// that node answers, signed by it. What gives an introduction an
    /// address to start from where this client holds no node of its own
    /// (design §12.3 Case 1). The node, or why not.
    pub fn take_endpoint(&self, bytes: Vec<u8>) -> Result<Id, Refused> {
        self.call("take_endpoint", || {
            let node = self
                .handle
                .with_blocking(move |c| c.take_endpoint(&bytes))
                .map_err(Refused::new)?;
            self.save()?;
            Ok(id_of(&node))
        })
    }

    /// Every contact held, most recently met first (`rhtn_model::Contact`;
    /// `light-client-requirements.md` §4.3): full keyhashes and the
    /// wire's `How`, nothing shortened or worded.
    #[must_use]
    pub fn contacts(&self) -> Vec<rhtn_model::Contact> {
        self.call_plain("contacts", || {
            self.handle.with_blocking(|c| c.contacts_held())
        })
    }

    /// Publish an alias and, if the person chooses, an image, for the
    /// subnet named — this client's own where `kind` is 0, the subnet's
    /// where 1 — signed now and handed to the serving node
    /// (`wire-format.md` §7.11; `light-client-requirements.md` §4.4).  The
    /// image is a format tag (1 PNG, 2 JPEG, 3 WebP) and its bytes, at most
    /// 64 KiB.  Published again at every attach.
    pub fn publish_profile(
        &self,
        subnet: Id,
        kind: u64,
        alias: String,
        image_format: Option<u64>,
        image: Option<Vec<u8>>,
    ) -> Result<(), Refused> {
        self.call("publish_profile", || {
            let s = keyhash(&subnet).ok_or_else(|| Refused::new("a subnet is 32 bytes"))?;
            let img = match (image_format, image) {
                (Some(f), Some(b)) => Some((f, b)),
                (None, None) => None,
                _ => return Err(Refused::new("an image is a format and its bytes together")),
            };
            self.converse(move |c| c.publish_profile(s, kind, &alias, img))
        })
    }

    /// The name this client publishes to every subnet it has not named
    /// itself differently in, or none.
    #[must_use]
    pub fn default_alias(&self) -> Option<String> {
        self.call_plain("default_alias", || {
            self.handle
                .with_blocking(|c| c.default_alias().map(str::to_string))
        })
    }

    /// Set that name [author, 2026-10-27], 1 to 64 bytes; it is published
    /// at once to the subnet this client acts in where it holds no name of
    /// its own there, and to each later one at attach.
    pub fn set_default_alias(&self, alias: String) -> Result<(), Refused> {
        self.call("set_default_alias", || {
            self.converse(move |c| c.set_default_alias(&alias))?;
            self.save()
        })
    }

    /// Fetch every contact's profile for the subnet its locator names,
    /// from where that locator leads (`wire-format.md` §7.11).  What comes
    /// back is kept beside the contact and shows in `contacts`.
    pub fn request_profiles(&self) -> Result<(), Refused> {
        self.call("request_profiles", || {
            self.converse(move |c| Ok(c.profile_requests()))
        })
    }

    /// List custom WebP emoji and stickers hosted on `node` (or the primary serving node).
    pub fn emoji_list(&self, node: Option<Id>) -> Result<Vec<crate::types::NodeEmoji>, Refused> {
        self.call("emoji_list", || {
            let target = match node {
                Some(ref id) => {
                    Some(keyhash(id).ok_or_else(|| Refused::new("a node is 32 bytes"))?)
                }
                None => None,
            };
            let reply = self.net.emoji_request(target, None)?;
            Ok(reply
                .list
                .into_iter()
                .map(|m| crate::types::NodeEmoji {
                    name: m.name,
                    sha256: m.sha256.to_vec(),
                    size: m.size,
                })
                .collect())
        })
    }

    /// Fetch the WebP bytes of one node-hosted custom emoji/sticker by shortcode.
    pub fn emoji_fetch(&self, node: Option<Id>, name: String) -> Result<Vec<u8>, Refused> {
        self.call("emoji_fetch", || {
            let target = match node {
                Some(ref id) => {
                    Some(keyhash(id).ok_or_else(|| Refused::new("a node is 32 bytes"))?)
                }
                None => None,
            };
            let reply = self.net.emoji_request(target, Some(name))?;
            reply
                .webp
                .ok_or_else(|| Refused::new("custom emoji not found on node"))
        })
    }

    /// Register a local file offered to `peer` under `transfer_id` for direct P2P download.
    pub fn register_file_offer(
        &self,
        peer: Id,
        transfer_id: String,
        path: String,
    ) -> Result<(), Refused> {
        self.call("register_file_offer", || {
            let p = keyhash(&peer).ok_or_else(|| Refused::new("a peer is 32 bytes"))?;
            self.net
                .register_file_offer(p, transfer_id, std::path::PathBuf::from(path));
            Ok(())
        })
    }

    /// Download a file offered by `peer` directly point-to-point over a direct QUIC stream.
    pub fn download_direct_file(
        &self,
        peer: Id,
        transfer_id: String,
        save_to: String,
        expected_sha256: Vec<u8>,
    ) -> Result<u64, Refused> {
        self.call("download_direct_file", || {
            let p = keyhash(&peer).ok_or_else(|| Refused::new("a peer is 32 bytes"))?;
            let sha: [u8; 32] = expected_sha256
                .try_into()
                .map_err(|_| Refused::new("expected_sha256 must be 32 bytes"))?;
            self.net.download_direct_file(
                &self.handle,
                p,
                transfer_id,
                std::path::PathBuf::from(save_to),
                sha,
            )
        })
    }

    /// The alias a subnet's profile carries, where this client holds one
    /// (`wire-format.md` §7.11 kind 1).
    #[must_use]
    pub fn subnet_alias(&self, subnet: Id) -> Option<String> {
        self.call_plain("subnet_alias", || {
            let s = keyhash(&subnet)?;
            self.handle.with_blocking(move |c| c.subnet_alias(&s))
        })
    }

    /// **Candidate providers ordered by concentration inside this
    /// client's own horizon, least first** (PRD-11): each ASN the caller
    /// names, with how many parties in the horizon already run inside it.
    /// Nothing is hidden and nothing is scored — the screen marks the
    /// crowded and says what the ordering does not cover.
    #[must_use]
    pub fn providers_by_concentration(&self, asns: Vec<u64>) -> Vec<ProviderRow> {
        self.call_plain("providers_by_concentration", || {
            self.handle.with_blocking(move |c| {
                c.providers_by_concentration(&asns)
                    .into_iter()
                    .map(|(asn, nodes)| ProviderRow {
                        asn,
                        nodes: u32::try_from(nodes).unwrap_or(u32::MAX),
                        crowded: nodes > 0,
                    })
                    .collect()
            })
        })
    }

    /// **One provider's candidate zones ordered by concentration inside
    /// this client's own horizon, least first** (PRD-11): the zone half of
    /// the row above, keyed by the pair, because dispersal by ASN alone
    /// remediates the provider while ASN and zone together also remediate
    /// what attaches to a place (design §3.4).
    #[must_use]
    pub fn zones_by_concentration(&self, asn: u64, zones: Vec<String>) -> Vec<ZoneRow> {
        self.call_plain("zones_by_concentration", || {
            self.handle.with_blocking(move |c| {
                c.zones_by_concentration(asn, &zones)
                    .into_iter()
                    .map(|(zone, nodes)| ZoneRow {
                        zone,
                        nodes: u32::try_from(nodes).unwrap_or(u32::MAX),
                        crowded: nodes > 0,
                    })
                    .collect()
            })
        })
    }

    /// **The `authorized_keys` line for a node this identity launches**
    /// (`rhtn_crypto::ssh`; `light-client-requirements.md` §10): what the
    /// launch installs on the machine, so the operator has a shell on it.
    ///
    /// **Derived from the signing seed**, so the phrase that restores this
    /// identity restores control of the machines it launched. Nothing is
    /// minted and nothing is kept.
    pub fn host_control_public_key(&self) -> Result<String, Refused> {
        self.call("host_control_public_key", || {
            self.handle.with_blocking(|c| {
                c.signer()
                    .map(|id| id.host_control_key().public_line)
                    .map_err(|_| Refused::new("this device holds no seed, so it derives no key"))
            })
        })
    }

    /// **The `authorized_keys` entry for the key this identity hands its
    /// own instance** (`rhtn_crypto::ssh`): the forced command and every
    /// ssh door shut, then the key. A launch installs it beside the
    /// operator's own, and what an instance may ask of its host is the
    /// runner's vocabulary and nothing else.
    pub fn host_runner_authorized_line(&self) -> Result<String, Refused> {
        self.call("host_runner_authorized_line", || {
            self.handle.with_blocking(|c| {
                c.signer()
                    .map(|id| id.host_runner_key().restricted_line())
                    .map_err(|_| Refused::new("this device holds no seed, so it derives no key"))
            })
        })
    }

    /// **The private half of the runner's key**, which the client hands
    /// its instance with a request and the instance keeps no longer than
    /// the act. Never the operator's own key, which opens a shell.
    pub fn host_runner_private_key(&self) -> Result<String, Refused> {
        self.call("host_runner_private_key", || {
            self.handle.with_blocking(|c| {
                c.signer()
                    .map(|id| id.host_runner_key().private_key.to_string())
                    .map_err(|_| Refused::new("this device holds no seed, so it derives no key"))
            })
        })
    }

    /// **This client's own runner, signed by the operator's host key**
    /// (`infra-client-requirements.md` §9.4) [author, 2026-11-16]: what the
    /// runner-refresh act carries to a machine through its instance, which
    /// carries it and cannot forge it.
    pub fn host_runner_refresh(&self) -> Result<RunnerRefresh, Refused> {
        self.call("host_runner_refresh", || {
            self.handle.with_blocking(|c| {
                c.signer()
                    .map(|id| RunnerRefresh {
                        runner: rhtn_launch::PACKAGE_RUNNER.to_string(),
                        signature: id.host_control_sign(
                            rhtn_crypto::ssh::RUNNER_NAMESPACE,
                            rhtn_launch::PACKAGE_RUNNER.as_bytes(),
                        ),
                        version: rhtn_launch::runner_version(),
                    })
                    .map_err(|_| Refused::new("this device holds no seed, so it signs nothing"))
            })
        })
    }

    /// **The private half of that key**, in the form `ssh -i` reads.
    ///
    /// **It is a secret and it is shown, not stored**: whoever holds it
    /// has a shell on the machines this identity launched, which is why
    /// nothing writes it anywhere and why a screen that shows it says so.
    /// A device restored from the phrase derives the same one.
    pub fn host_control_private_key(&self) -> Result<String, Refused> {
        self.call("host_control_private_key", || {
            self.handle.with_blocking(|c| {
                c.signer()
                    .map(|id| id.host_control_key().private_key.to_string())
                    .map_err(|_| Refused::new("this device holds no seed, so it derives no key"))
            })
        })
    }

    /// **One exchange with the administration surface of an instance this
    /// identity runs** [author, 2026-11-27] (`infra-client-requirements.md`
    /// §8.2): over an ssh session to `machine`, opened with the host
    /// control key derived here from the seed, to the socket the node
    /// listens on. The key is derived for the call and crosses to no
    /// shell.
    ///
    /// `pinned` is the machine's host key where this device holds one
    /// (`ssh-ed25519 <base64>`): a machine showing another is refused. The
    /// answer carries the key it showed, for a shell holding none to keep.
    ///
    /// `machine` is an address, and one with a port has it dropped: an
    /// instance recorded before the surface was a socket was named by the
    /// port its surface then had.
    #[allow(clippy::too_many_arguments)]
    pub fn surface_exchange(
        &self,
        machine: String,
        pinned: Option<String>,
        method: String,
        path: String,
        media: Option<String>,
        body: Vec<u8>,
        seconds: u32,
    ) -> Result<SurfaceAnswer, Refused> {
        self.call("surface_exchange", || {
            let key = self.host_control()?;
            let m = rhtn_reach::Machine::at(&machine_of(&machine)?, pinned);
            let ((status, body), host_key) = self
                .net
                .drive(self.machines.exchange(
                    &m,
                    &key,
                    rhtn_reach::SURFACE_SOCKET,
                    &method,
                    &path,
                    media.as_deref(),
                    &body,
                    std::time::Duration::from_secs(u64::from(seconds.clamp(5, 600))),
                ))
                .map_err(|e| Refused::new(e.to_string()))?;
            Ok(SurfaceAnswer {
                status,
                body,
                host_key,
            })
        })
    }

    /// **Run one command on a machine this identity launched, for what it
    /// prints**: how a client reads why a machine is up and its node is
    /// not, so the person is told in a sentence rather than handed a
    /// command (`light-client-requirements.md` §10).
    pub fn machine_run(
        &self,
        machine: String,
        pinned: Option<String>,
        command: String,
        seconds: u32,
    ) -> Result<MachineSaid, Refused> {
        self.call("machine_run", || {
            let key = self.host_control()?;
            let m = rhtn_reach::Machine::at(&machine_of(&machine)?, pinned);
            let budget = std::time::Duration::from_secs(u64::from(seconds.clamp(5, 600)));
            self.net
                .drive(self.machines.run(&m, &key, &command, budget))
                .map(|((status, out), host_key)| MachineSaid {
                    status,
                    said: String::from_utf8_lossy(&out).into_owned(),
                    host_key,
                })
                .map_err(|e| Refused::new(e.to_string()))
        })
    }

    /// **Ask a resource for something, through the node hosting it**
    /// (`wire-format.md` §11.1): the message is the application's own
    /// HTTP/1.1 request and nothing here reads it. What comes back is the
    /// status §11.1 fixes — 0 delivered, 1 refused, 2 unavailable, 3
    /// malformed, 4 no subtree acknowledgement, 5 no matching role — and
    /// the application's answer where one was delivered.
    ///
    /// **Held nowhere.** A resource's answer is the application's
    /// business; this client keeps none of it — except an ask it made of
    /// this client, which is held until the person answers it.
    pub fn request_resource(
        &self,
        node: Id,
        resource: Id,
        message: Vec<u8>,
    ) -> Result<ResourceAnswer, Refused> {
        self.call("request_resource", || {
            let n = keyhash(&node).ok_or_else(|| Refused::new("a node is 32 bytes"))?;
            let r = keyhash(&resource).ok_or_else(|| Refused::new("a resource is 32 bytes"))?;
            let msg = self
                .handle
                .with_blocking(move |c| c.request_resource(n, r, message));
            self.carry_to_resource(n, r, msg)
        })
    }

    /// **Answer an ask a resource made** (`light-client-requirements.md`
    /// §8.1): the outcome is checked against the ask, the claim made
    /// where the utility signs, and the one request composed and sent to
    /// the resource that asked.  What comes back is that resource's next
    /// answer — a page, or another ask.
    pub fn answer_utility(
        &self,
        id: u64,
        outcome: UtilityOutcome,
    ) -> Result<ResourceAnswer, Refused> {
        self.call("answer_utility", || {
            let (n, r) = self
                .handle
                .with_blocking(move |c| c.asks.get(&id).map(|p| (p.node, p.resource)))
                .ok_or_else(|| Refused::new("no such ask is waiting"))?;
            let inward = outcome.inward();
            let msg = self
                .handle
                .with_blocking(move |c| c.answer_utility(id, inward))
                .map_err(Refused::new)?;
            let answered = self.carry_to_resource(n, r, msg)?;
            // the application secret may have been minted
            self.save()?;
            Ok(answered)
        })
    }

    /// How far the engagement has got: the nominees reached, of those
    /// nominated.
    #[must_use]
    pub fn nominees_engaged(&self) -> Engaged {
        self.call_plain("nominees_engaged", || {
            let (engaged, nominated) = self.handle.with_blocking(|c| c.nominees_engaged());
            Engaged {
                engaged: engaged as u32,
                nominated: nominated as u32,
            }
        })
    }

    /// The engagement this side sends its nominees (kind 20): the handle
    /// minted at `begin`, the claimed start, and the counterparty where a
    /// code has named one.
    pub fn engagement(&self) -> Result<Engaging, Refused> {
        self.call("engagement", || {
            self.handle.with_blocking(|c| {
                c.engagement()
                    .map(|e| Engaging::of(&e))
                    .map_err(|a| Refused::new(format!("{a:?}")))
            })
        })
    }

    /// As nominee: take an engagement (kind 20), so the trace that follows
    /// has somewhere to land and the later request something to close.
    /// False where the claimed start is outside this clock's tolerance.
    pub fn take_engagement(&self, from: Id, engagement: Engaging) -> Result<bool, Refused> {
        self.call("take_engagement", || {
            let k = keyhash(&from).ok_or_else(|| Refused::new("a party is 32 bytes"))?;
            let e = engagement.inward()?;
            Ok(self.handle.with_blocking(move |c| c.take_engagement(k, &e)))
        })
    }

    /// What this client asks its nominees to witness.
    pub fn witness_ask(&self) -> Result<WitnessAsk, Refused> {
        self.call("witness_ask", || {
            self.handle.with_blocking(|c| {
                c.witness_request()
                    .map(|r| WitnessAsk::of(&r))
                    .map_err(|a| Refused::new(format!("{a:?}")))
            })
        })
    }

    /// Answer an ask put to this client as a nominee: the flags it will
    /// sign under, or nothing where it declines.
    #[must_use]
    pub fn take_witness_ask(&self, ask: WitnessAsk) -> Option<u64> {
        self.call_plain("take_witness_ask", || {
            let Ok(r) = ask.inward() else { return None };
            self.handle
                .with_blocking(move |c| c.take_witness_request(&r))
        })
    }

    /// The back-pointers this client will put in its own signer entry
    /// (`wire-format.md` §3.1).
    #[must_use]
    pub fn back_pointers(&self) -> Vec<Vec<u8>> {
        self.call_plain("back_pointers", || {
            self.handle
                .with_blocking(|c| c.back_pointers().iter().map(|t| t.to_vec()).collect())
        })
    }

    /// Propose the record, given the counterparty's responses and the
    /// witnesses who accepted.  The disclosures come back with it: they are
    /// what the record commits to and what a holder may later reveal.
    pub fn propose(
        &self,
        theirs: Vec<Vec<u8>>,
        witnesses: Vec<Witnessing>,
    ) -> Result<Proposal, Refused> {
        self.call("propose", || {
            let w: Result<Vec<_>, Refused> = witnesses.iter().map(|x| x.inward()).collect();
            let w = w?;
            self.handle.with_blocking(move |c| {
                c.propose(theirs, w)
                    .map(|(p, set)| Proposal {
                        proposed: Proposed::of(&p),
                        revealed: revealed_of(&set),
                    })
                    .map_err(|a| Refused::new(format!("{a:?}")))
            })
        })
    }

    /// The body every signer signs over, given each signer's back-pointers
    /// in signer order.
    pub fn body(&self, proposal: Proposed, back: Vec<Vec<Vec<u8>>>) -> Result<Vec<u8>, Refused> {
        self.call("body", || {
            let p = proposal.inward()?;
            let b = back_inward(&back)?;
            Ok(p.body(&b))
        })
    }

    /// Review a proposal as a participant and sign it, or refuse.
    ///
    /// **The disclosures are reviewed, not taken on trust**: a participant
    /// signing a root it has not seen the values behind would be committing
    /// to a record it cannot read.
    pub fn review_and_sign(
        &self,
        proposal: Proposed,
        set: Vec<Revealed>,
        back: Vec<Vec<Vec<u8>>>,
    ) -> Result<Vec<u8>, Refused> {
        self.call("review_and_sign", || {
            let p = proposal.inward()?;
            let d = revealed_inward(&set)?;
            let b = back_inward(&back)?;
            self.handle.with_blocking(move |c| {
                c.review_and_sign(&p, &d, &b)
                    .map_err(|a| Refused::new(format!("{a:?}")))
            })
        })
    }

    /// Sign a proposal as a witness, which sees no disclosures.
    pub fn witness_sign(
        &self,
        proposal: Proposed,
        back: Vec<Vec<Vec<u8>>>,
    ) -> Result<Vec<u8>, Refused> {
        self.call("witness_sign", || {
            let p = proposal.inward()?;
            let b = back_inward(&back)?;
            self.handle.with_blocking(move |c| {
                c.witness_sign(&p, &b)
                    .map_err(|a| Refused::new(format!("{a:?}")))
            })
        })
    }

    /// Engage this side's nominees (kind 20) [author, 2026-10-19]: one
    /// message each over the payload path, with the intent, before the
    /// counterparty has accepted anything.  A nominee that cannot be
    /// reached was unavailable and is dropped from the set.
    pub fn converse_engage(&self) -> Result<(), Refused> {
        self.call("converse_engage", || {
            let msgs = self
                .handle
                .with_blocking(|c| c.converse_engage())
                .map_err(|a| Refused::new(format!("{a:?}")))?;
            // a nominee whose engagement the node refused, or that this
            // detached device has no path to reach, was not reached and
            // leaves the set the counterparty will be offered
            let unreached = self.net.carry_ceremony(msgs);
            if !unreached.is_empty() {
                self.handle
                    .with_blocking(move |c| c.engagement_unreached(&unreached));
            }
            self.save()
        })
    }

    /// One event of the optical exchange's shape to this side's nominees
    /// (kind 21), as it happens: the shape once both block counts are
    /// known, then each inbound block as it lands and each outbound as
    /// the counterparty's display acknowledges it.  The confirmation
    /// event is the kernel's own, sent where the ceremony-id fixes.
    pub fn optical_trace(&self, event: TraceStep) -> Result<(), Refused> {
        self.call("optical_trace", || {
            let ev = match event {
                TraceStep::Shape { mine, theirs } => {
                    rhtn_client::conversation::TraceEvent::Shape { mine, theirs }
                }
                TraceStep::Inbound { index } => {
                    rhtn_client::conversation::TraceEvent::Inbound(index)
                }
                TraceStep::Outbound { index } => {
                    rhtn_client::conversation::TraceEvent::Outbound(index)
                }
            };
            self.converse(move |c| c.trace(ev))
        })
    }

    /// Open the window (`wire-format.md` §7.10.1) [author, 2026-10-19]:
    /// the request, its field 5 closing each engagement, to this side's
    /// surviving nominees, and this signer's back-pointers to everyone.
    /// Refused, naming the prune, until the counterparty's keep has
    /// arrived.
    pub fn converse_open(&self) -> Result<(), Refused> {
        self.call("converse_open", || self.converse(|c| c.converse_open()))
    }

    /// Select the counterparty's verifiers and put each query to the
    /// counterparty for consent, kind 9 to the subject alone.  Consented,
    /// each goes to its verifier from here and the answer arrives as
    /// [`Event::Answered`].
    pub fn converse_queries(&self) -> Result<(), Refused> {
        self.call("converse_queries", || {
            self.converse(|c| c.converse_queries())
        })
    }

    /// Hand the proposer the responses gathered, kind 14: the side that
    /// did not begin calls this once its queries are answered, or as many
    /// as will be.  The proposer's call sends nothing.
    pub fn converse_gathered(&self) -> Result<(), Refused> {
        self.call("converse_gathered", || {
            self.converse(|c| c.converse_gathered())
        })
    }

    /// Propose the body from what arrived and show every signer, kind 16:
    /// the initiator's call, once the counterparty's responses and the
    /// witnesses' answers are in.  Refused, naming what is awaited, while
    /// they are not; the signatures come back and the record goes out to
    /// every signer from here.
    pub fn converse_propose(&self) -> Result<(), Refused> {
        self.call("converse_propose", || {
            self.converse(|c| c.converse_propose())
        })
    }

    /// Where the conversation stands, or nothing outside a ceremony.
    #[must_use]
    pub fn progress(&self) -> Option<Progress> {
        self.call_plain("progress", || {
            self.handle
                .with_blocking(|c| c.progress().as_ref().map(Progress::of))
        })
    }

    /// Where this client sits in the subnet `subnet` names (design
    /// §13.8), as a `Locator`, or nothing where it is in no such subnet.
    #[must_use]
    pub fn position_in(&self, subnet: Id) -> Option<Vec<u8>> {
        self.call_plain("position_in", || {
            let s = keyhash(&subnet)?;
            self.handle.with_blocking(move |c| {
                c.position_in(&s).map(|p| {
                    let mut out = Vec::new();
                    p.emit(&mut out);
                    out
                })
            })
        })
    }

    /// **Where this client acts**, as a `Locator`: its position in the
    /// first subnet it was adopted into, or its own self-anchored one
    /// where it has no patron (`wire-format.md` §2.1).
    #[must_use]
    pub fn position(&self) -> Vec<u8> {
        self.call_plain("position", || {
            self.handle.with_blocking(|c| {
                let mut out = Vec::new();
                c.acting_position().emit(&mut out);
                out
            })
        })
    }

    /// Every subnet this client holds a position in (`rhtn_model::Subnet`):
    /// what it is called, what this client is called there, what this
    /// client is in it, and where it sits.
    #[must_use]
    pub fn subnets(&self) -> Vec<rhtn_model::Subnet> {
        self.call_plain("subnets", || {
            self.handle.with_blocking(|c| c.subnets_held())
        })
    }

    /// **The names of this client's contacts in the subnet `subnet`
    /// names**, hex as an invitation's claim carries it [author,
    /// 2026-11-20]: each contact's alias, else the first eight hex
    /// characters of its keyhash, sorted. Empty where none is, or where
    /// `subnet` does not read as one.
    #[must_use]
    pub fn contacts_in(&self, subnet: String) -> Vec<String> {
        self.call_plain("contacts_in", || {
            let Some(id) =
                rhtn_client::utility::unhex(&subnet).and_then(|b| <[u8; 32]>::try_from(b).ok())
            else {
                return Vec::new();
            };
            let mut names: Vec<String> = self
                .handle
                .with_blocking(move |c| c.contacts_in(&id))
                .into_iter()
                .map(|(k, alias)| alias.unwrap_or_else(|| hex(&k[..4])))
                .collect();
            names.sort();
            names
        })
    }

    /// The subnet this client acts in when nothing names one: the first
    /// it was adopted into, else the one under its own key, else none.
    #[must_use]
    pub fn subnet(&self) -> Option<Id> {
        self.call_plain("subnet", || {
            self.handle.with_blocking(|c| c.subnet().map(|s| id_of(&s)))
        })
    }

    /// As a patron: the adoption body putting `node` one hop below this
    /// client, in the subnet `subnet` names, or under its own key where
    /// none is named.
    ///
    /// **Which tree is the patron's to say**, because a patron in two
    /// subnets sits at a different path in each and the address it issues
    /// is its path in the one it is adopting into.
    pub fn propose_adoption(
        &self,
        subnet: Option<Id>,
        node: Id,
        presence: Id,
        series: u32,
        node_back: Vec<Vec<u8>>,
        carrying: Option<Id>,
    ) -> Result<Vec<u8>, Refused> {
        self.call("propose_adoption", || {
            let a = match subnet {
                Some(s) => Some(keyhash(&s).ok_or_else(|| Refused::new("a subnet is 32 bytes"))?),
                None => None,
            };
            let carrying = match carrying {
                Some(s) => Some(keyhash(&s).ok_or_else(|| Refused::new("a scope is 32 bytes"))?),
                None => None,
            };
            let n = keyhash(&node).ok_or_else(|| Refused::new("a subordinate is 32 bytes"))?;
            let p = keyhash(&presence)
                .ok_or_else(|| Refused::new("a presence record is named by a 32-byte txid"))?;
            let back = back_inward(&[node_back])?.remove(0);
            self.handle.with_blocking(move |c| {
                c.propose_adoption_in(
                    a,
                    n,
                    &back,
                    rhtn_client::ceremony::Adopting {
                        evidence: rhtn_archive::tx::Evidence::Presence(p),
                        series,
                        presented_head: None,
                        key_material: None,
                        carrying,
                    },
                )
                .map_err(|e| Refused::new(format!("{e:?}")))
            })
        })
    }

    /// The subnets this client roots and could bring under a patron.
    #[must_use]
    pub fn subnets_rooted(&self) -> Vec<rhtn_model::Subnet> {
        self.call_plain("subnets_rooted", || {
            self.handle.with_blocking(|c| c.subnets_rooted_held())
        })
    }

    /// **Every row this client would assert about its own horizon to a
    /// node it operates** (`Robot/deferred-decisions.md`, the horizon as a
    /// table its operator maintains).
    ///
    /// Open bindings whose member's key material this client holds. A
    /// binding that ended is not a member; a member whose material is
    /// missing is left out rather than sent incomplete, since a row
    /// without it names a member the node could never recognise.
    ///
    /// **A shell posts these and decides nothing**: the order, the
    /// revisions and what is left out are all settled here.
    #[must_use]
    pub fn horizon_rows(&self) -> Vec<HorizonRow> {
        self.call_plain("horizon_rows", || {
            self.handle
                .with_blocking(|c| c.horizon_rows())
                .into_iter()
                .map(|r| HorizonRow {
                    node: hex(&r.node),
                    patron: hex(&r.patron),
                    series: r.series,
                    adoption: hex(&r.adoption),
                    from: r.from,
                    anchor: r.anchor.as_ref().map(|a| hex(a)),
                    slot: r.slot,
                    material: hex(&r.material),
                    revision: r.revision,
                })
                .collect()
        })
    }

    /// **The number this device reports for itself**, as the shell read it
    /// off the handset at meeting time [author, 2026-11-10]
    /// (`light-client-requirements.md` §1.5): carried beside the intent
    /// over the local bearer and nowhere else — not in a record, not to a
    /// witness or a verifier.
    ///
    /// Nullable, and nothing prompts for it: a handset with no SIM, a
    /// carrier that does not provision the number, or a platform that
    /// refuses it all send nothing. Held in memory for this process and
    /// read again at the next meeting.
    pub fn declare_number(&self, number: Option<String>) {
        self.call_plain("declare_number", || {
            self.handle
                .with_blocking(move |c| c.declare_number(number.clone()));
        });
    }

    /// **The node serving the subnet the meeting about to begin adopts
    /// into** [author, 2026-11-21]: where it answers, an encoded
    /// `NetworkPoint` without a zone ([`network_point`] with neither
    /// provider nor zone), and `node`, the keyhash it answers as [author,
    /// 2026-11-22] — this identity's own for its own instance, else its
    /// patron's there, which the kernel carries with its adoption by that
    /// patron and the patron's material. Carried beside the intent; both
    /// `None` clear it, and one without the other, a node that is neither
    /// this identity's nor a patron's, or a patron's whose adoption or
    /// material is not held is refused with nothing declared. The shell
    /// declares it where this device adopts
    /// the other into a subnet a node serves, and clears it otherwise, so
    /// nothing reaches a later meeting. Held in memory for this process
    /// alone.
    pub fn declare_node(&self, point: Option<Vec<u8>>, node: Option<Id>) -> Result<(), Refused> {
        self.call("declare_node", || {
            let declared = match (point.clone(), node.as_deref()) {
                (Some(p), Some(n)) => {
                    let n = keyhash(n).ok_or_else(|| Refused::new("a node is 32 bytes"))?;
                    Some((p, n))
                }
                (None, None) => None,
                _ => {
                    self.handle
                        .with_blocking(|c| c.declare_node(None))
                        .map_err(Refused::new)?;
                    return Err(Refused::new(
                        "a node is a point and whose it is, or neither",
                    ));
                }
            };
            self.handle
                .with_blocking(move |c| c.declare_node(declared.clone()))
                .map_err(Refused::new)
        })
    }

    /// **Carry this identity's own patron (the adoptee's grandpatron) into a
    /// nodeless adoption in `subnet`** [bench, 2026-11-30]: no-op where a node
    /// with an address was already declared or where this identity is the
    /// subnet root.
    pub fn declare_grandpatron_in(&self, subnet: Id) -> Result<(), Refused> {
        self.call("declare_grandpatron_in", || {
            let s = keyhash(&subnet).ok_or_else(|| Refused::new("a subnet is 32 bytes"))?;
            self.handle
                .with_blocking(move |c| c.declare_grandpatron_in(s))
                .map_err(Refused::new)
        })
    }

    /// **The node serving this identity in `subnet`, and where it agreed
    /// to dial it**: what a patron with no node of its own carries to the
    /// member it adopts there [author, 2026-11-22], a member being served
    /// from the nearest infrastructure node on its patron chain
    /// (`light-client-requirements.md` §4). `None` where nothing serves it
    /// there or no address was agreed for the node that does.
    #[must_use]
    pub fn serving_in(&self, subnet: Id) -> Option<Agreed> {
        self.call_plain("serving_in", || {
            let s = keyhash(&subnet)?;
            self.handle.with_blocking(move |c| {
                let node = c.serving_in(&s)?;
                let addresses = c.payload.agreed.get(&node)?.clone();
                (!addresses.is_empty()).then(|| Agreed {
                    serving: id_of(&node),
                    addresses,
                })
            })
        })
    }

    /// **The node the adoption just taken invited this identity to**,
    /// once; `None` where its meeting carried no node from this patron.
    /// The invitation is already held as a link's is (`offer_relocation`):
    /// what is left to the shell is proving it and the person's tap.
    pub fn adoption_invited(&self) -> Option<Id> {
        self.call_plain("adoption_invited", || {
            self.handle
                .with_blocking(|c| c.take_adoption_invited())
                .map(|k| id_of(&k))
        })
    }

    /// **The number held for `who`**, where their device reported one at a
    /// meeting; `None` otherwise.
    pub fn number(&self, who: Id) -> Option<String> {
        self.call_plain("number", || {
            let k = keyhash(&who)?;
            self.handle.with_blocking(move |c| {
                c.numbers()
                    .into_iter()
                    .find(|(h, _)| *h == k)
                    .map(|(_, n)| n)
            })
        })
    }

    /// **The invitations this patron owes**, one per member whose address
    /// is held and still inside its window: where to send it, and the link
    /// to send.
    ///
    /// **Composed here rather than in a shell** so that no shell assembles
    /// a `fueros://attach` link of its own. `at` is where the node
    /// answers; the link carries no node key, an index into the
    /// memberships the reader's own device holds being what places it
    /// ([`Invited`]).
    ///
    /// Reading is also what collects: an address past its subject's window
    /// is dropped rather than returned (`Client::reaches`).
    pub fn invitations(
        &self,
        at: String,
        subnet: Option<Id>,
        as_label: Option<String>,
    ) -> Vec<Invite> {
        let subnet = subnet.as_deref().and_then(keyhash);
        self.call_plain("invitations", || {
            let me = self.handle.me();
            self.handle.with_blocking(move |c| {
                c.numbers()
                    .into_iter()
                    .map(|(k, to)| Invite {
                        who: k.iter().map(|b| format!("{b:02x}")).collect(),
                        to,
                        link: rhtn_client::invitation::compose(
                            &rhtn_client::invitation::Invitation {
                                at: at.clone(),
                                patron: Some(me),
                                subnet,
                                member: Some(k),
                                as_label: as_label.clone(),
                            },
                        ),
                    })
                    .collect()
            })
        })
    }

    /// **Read an invitation and place it** against what this device holds
    /// (`rhtn_client::invitation`).
    ///
    /// `None` where it is not an invitation this build reads;
    /// [`invitation_say`] gives the words for that. Nothing here attaches:
    /// what comes back fills a screen a person agrees to, and the
    /// agreement is `serve_from`'s.
    #[must_use]
    pub fn invitation(&self, text: String) -> Option<Invited> {
        self.call_plain("invitation", || {
            let i = rhtn_client::invitation::parse(&text).ok()?;
            let placed = {
                let i = i.clone();
                self.handle.with_blocking(move |c| c.place_invitation(&i))
            };
            use rhtn_client::invitation::Placed;
            let (node, choose, why) = match placed {
                Placed::Node(k) => (Some(hex(&k)), vec![], String::new()),
                Placed::Choose(ks) => (None, ks.iter().map(|k| hex(k)).collect(), String::new()),
                Placed::NotAPatron(k) => (
                    None,
                    vec![],
                    format!(
                        "This invitation is for a node belonging to {}…, who you are not under. \
                         An invitation cannot introduce a patron: being adopted happens in \
                         person.",
                        &hex(&k)[..8]
                    ),
                ),
                Placed::NoPatron => (
                    None,
                    vec![],
                    "This identity is under nobody, so there is no node for it to serve from. \
                     That changes when somebody adopts it, in person."
                        .into(),
                ),
                Placed::NotThisMember(k) => (
                    None,
                    vec![],
                    format!(
                        "This invitation is for {}…, which is not the identity running here.",
                        &hex(&k)[..8]
                    ),
                ),
            };
            Some(Invited {
                at: i.at.clone(),
                as_label: i.as_label.clone(),
                node,
                choose,
                why,
                subnet: i.subnet.map(|s| hex(&s)),
            })
        })
    }

    /// **As the party being adopted: check the body, then sign it**
    /// (`light-client-requirements.md` §7). The patron built it and this
    /// device is shown it, so every field is checked against what this
    /// client holds — the node is me, the patron is somebody I met, the
    /// evidence is that meeting, the address is one hop below the
    /// patron's own, the series is one I have never occupied and the
    /// back-pointers are my archive's. A refusal carries its reason, for
    /// the person to read and the patron to be told.
    ///
    /// [`Client::sign_body`] is the unchecked one, for a body this device
    /// built itself.
    pub fn review_and_sign_adoption(&self, body: Vec<u8>) -> Result<Vec<u8>, Refused> {
        self.call("review_and_sign_adoption", || {
            let entries = self
                .handle
                .with_blocking(move |c| c.review_and_sign_adoption(&body))
                .map_err(|e| Refused::new(rhtn_client::diag::abort(&e)))?;
            // the signature is this key's act and the store holds what it
            // was over: a restart between signing and the record arriving
            // must not lose the series this key has now entered
            self.save()?;
            Ok(entries)
        })
    }

    /// **A series this key has never occupied** (`light-client-requirements.md`
    /// §2), the lowest of `candidates` that is free, or nothing where
    /// every one of them is taken: what a party being adopted tells its
    /// patron to propose, the patron having no way to know.
    #[must_use]
    pub fn fresh_series(&self, candidates: Vec<u32>) -> Option<u32> {
        self.call_plain("fresh_series", || {
            self.handle
                .with_blocking(move |c| rhtn_client::rotation::fresh_series(&c.archive, candidates))
        })
    }

    /// Sign a body this client proposed or was shown, as its subject or
    /// its patron.
    pub fn sign_body(&self, body: Vec<u8>) -> Result<Vec<u8>, Refused> {
        self.call("sign_body", || {
            self.handle
                .with_blocking(move |c| c.sign_body(&body))
                .map_err(|e| Refused::new(format!("{e:?}")))
        })
    }

    /// **An endpoint record for an instance of this operator's**
    /// (`infra-client-requirements.md` §4.4): the signature is the
    /// operator's, because the instance holds no seed to make its own, so
    /// a change of address is a thing this device signs and hands over.
    /// §8.3 has the client ship the pages that do it.
    /// **One record per patron relationship** (`wire-format.md` §7.6):
    /// the `subnet` names which line the instance serves, and the
    /// record carries that line's series. `None` is the subnet under
    /// this client's own key. Refused where it holds no position there.
    pub fn endpoint_record(
        &self,
        subnet: Option<Id>,
        points: Vec<Vec<u8>>,
        counter: u32,
    ) -> Result<Vec<u8>, Refused> {
        self.call("endpoint_record", || {
            let s = subnet_of(subnet)?;
            self.handle
                .with_blocking(move |c| c.endpoint_record_in(s, &points, counter))
                .map_err(|e| Refused::new(format!("{e:?}")))
        })
    }

    /// **The anchor entry enrolment always signs** [author, 2026-10-25]:
    /// for the same instance, on the same line, with the subtree a fresh
    /// instance has beneath it (`rhtn_client::FRESH_SUBTREE`).
    /// The size is the kernel's to state, not the operator's to type.
    pub fn anchor_entry_fresh(
        &self,
        subnet: Option<Id>,
        points: Vec<Vec<u8>>,
        counter: u32,
    ) -> Result<Vec<u8>, Refused> {
        self.anchor_entry(subnet, points, rhtn_client::FRESH_SUBTREE, counter)
    }

    /// **An anchor entry for the same instance**, claiming a subtree of
    /// `subtree_size`, signed by the same operator for the same reason,
    /// on the same line (`wire-format.md` §7.6).
    pub fn anchor_entry(
        &self,
        subnet: Option<Id>,
        points: Vec<Vec<u8>>,
        subtree_size: u64,
        counter: u32,
    ) -> Result<Vec<u8>, Refused> {
        self.call("anchor_entry", || {
            let s = subnet_of(subnet)?;
            self.handle
                .with_blocking(move |c| c.anchor_entry_in(s, &points, subtree_size, counter))
                .map_err(|e| Refused::new(format!("{e:?}")))
        })
    }

    /// **As either party: the peering body between this client and
    /// `other`** (`wire-format.md` §4.4; design §6.3). A light client
    /// peers by locator — its own position in its field, the position it
    /// holds for the other in theirs — and the peering rests on a meeting
    /// of the two, unconditionally. `other_back` is the other party's own
    /// back-pointers, which only they can supply.
    pub fn propose_peering(
        &self,
        other: Id,
        presence: Id,
        other_back: Vec<Vec<u8>>,
        commitment: Option<u64>,
    ) -> Result<Vec<u8>, Refused> {
        self.call("propose_peering", || {
            let o = keyhash(&other).ok_or_else(|| Refused::new("a peer is 32 bytes"))?;
            let p = keyhash(&presence)
                .ok_or_else(|| Refused::new("a presence record is named by a 32-byte txid"))?;
            let back = back_inward(&[other_back])?.remove(0);
            self.handle
                .with_blocking(move |c| c.propose_peering(o, p, &back, commitment))
                .map_err(|e| Refused::new(rhtn_client::diag::abort(&e)))
        })
    }

    /// **As the other party: check the peering body, then sign it.** The
    /// record is between this client and somebody else, the meeting it
    /// rests on is one of the pair held here, the position written for
    /// this key is the one it holds, its back-pointers are this archive's
    /// next and the timestamp is one this clock can hold.
    pub fn review_and_sign_peering(&self, body: Vec<u8>) -> Result<Vec<u8>, Refused> {
        self.call("review_and_sign_peering", || {
            let entries = self
                .handle
                .with_blocking(move |c| c.review_and_sign_peering(&body))
                .map_err(|e| Refused::new(rhtn_client::diag::abort(&e)))?;
            self.save()?;
            Ok(entries)
        })
    }

    /// Take a finalised peering, which this client holds and hands to its
    /// serving node to flood. A peering is no part of a position, so
    /// nothing about where this client sits changes.
    pub fn take_peering(&self, envelope: Vec<u8>) -> Result<Id, Refused> {
        self.call("take_peering", || {
            let t = self
                .handle
                .with_blocking(move |c| c.take_peering(&envelope))
                .map_err(|e| Refused::new(rhtn_client::diag::abort(&e)))?;
            self.save()?;
            Ok(id_of(&t))
        })
    }

    /// Take a finalized adoption this client signed.  Where it is an
    /// adoption of this client, it is also what tells it where it now
    /// sits.
    pub fn take_adoption(&self, envelope: Vec<u8>) -> Result<Id, Refused> {
        self.call("take_adoption", || {
            let t = self.handle.with_blocking(move |c| {
                c.take_adoption(&envelope)
                    .map(|t| t.to_vec())
                    .map_err(|e| Refused::new(format!("{e:?}")))
            })?;
            // **the node above a patron, where the adoption's meeting
            // carried one, is proved by the material that came with it**
            // [author, 2026-11-22]: the kernel knows it now and the
            // transport binds the dial by it
            self.pin_known();
            self.net.carry_outbox(&self.handle)?;
            self.save()?;
            Ok(t)
        })
    }

    /// Take the finished record.  A participant is given the disclosures
    /// with it; a witness is not, and holds the record without them.
    pub fn finalize(&self, envelope: Vec<u8>, set: Option<Vec<Revealed>>) -> Result<Id, Refused> {
        self.call("finalize", || {
            let d = match set {
                None => None,
                Some(s) => Some(revealed_inward(&s)?),
            };
            let t = self.handle.with_blocking(move |c| {
                c.finalize(&envelope, d.as_ref())
                    .map(|t| t.to_vec())
                    .map_err(|a| Refused::new(format!("{a:?}")))
            })?;
            // **the record goes up as soon as it exists.** A ceremony that
            // ended in a record nobody else will ever see did the work and
            // none of the good.
            self.net.carry_outbox(&self.handle)?;
            self.save()?;
            Ok(t)
        })
    }

    // ---- ending an authority (E3) --------------------------------------

    /// The lines of authority this key holds (`rhtn_model::Line`;
    /// `light-client-requirements.md` §6).
    #[must_use]
    pub fn lines(&self) -> Vec<rhtn_model::Line> {
        self.call_plain("lines", || self.handle.with_blocking(|c| c.lines_held()))
    }

    /// **What leaving `patron` would cost** (`light-client-requirements.md`
    /// §6): the resources this client can reach now and could not after,
    /// the parties that leave its horizon with the line, and the limits
    /// of the answer.
    ///
    /// **Shown before `depart`, and the shell is expected to show it.**
    /// §6 wants the person warned before a change that revokes access to
    /// what they use, and this is the computation that warning is made
    /// of: the difference between the horizon this client has and the one
    /// it would have, over the catalog entries it holds.
    ///
    /// **A floor, which is why `limits` is not optional.** Access is a
    /// resource's own predicate, evaluated by its host against the
    /// asker's reach, and no predicate is held here: a host still in view
    /// may refuse once the line is gone. `limits` also carries the
    /// portions that are stale or were truncated, so a partial list is
    /// shown as partial rather than read as the whole cost.
    ///
    /// Refused where this key holds no relationship with `patron` —
    /// the same refusal `depart` gives, so a cost is never quoted for a
    /// departure that would not happen.
    pub fn cost_of_leaving(&self, patron: Id) -> Result<rhtn_model::Cost, Refused> {
        self.call("cost_of_leaving", || {
            let p = keyhash(&patron).ok_or_else(|| Refused::new("a patron is 32 bytes"))?;
            self.handle.with_blocking(move |c| {
                c.cost_of_leaving(&p)
                    .map_err(|a| Refused::new(rhtn_client::diag::abort(&a)))
            })
        })
    }

    /// **Propose a transfer, as this person** (`wire-format.md` §7.10.4;
    /// design §6.2.3) [author, 2026-11-28]: releasing `node`, a
    /// subordinate of this key, to the new patron `other`; or asking
    /// `other`, the node's patron, to release it to this key. The other
    /// patron's person agrees or not, and the node's person then signs the
    /// adoption offered or does not.
    pub fn propose_transfer(&self, node: Id, other: Id) -> Result<(), Refused> {
        self.call("propose_transfer", || {
            let n = keyhash(&node).ok_or_else(|| Refused::new("a node is 32 bytes"))?;
            let o = keyhash(&other).ok_or_else(|| Refused::new("a patron is 32 bytes"))?;
            let msgs = self.handle.with_blocking(move |c| {
                c.propose_transfer(n, o)
                    .map_err(|a| Refused::new(rhtn_client::diag::abort(&a)))
            })?;
            // what is held is written before it goes, so a restart does
            // not lose which answer is awaited
            self.save()?;
            self.net.carry_noting(msgs)?;
            Ok(())
        })
    }

    /// **The transfers waiting on this person**: a new patron asking for a
    /// subordinate, a former patron offering one, or an adoption offered
    /// to this key under a new patron.
    #[must_use]
    pub fn transfers_awaiting(&self) -> Vec<TransferAsk> {
        self.call_plain("transfers_awaiting", || {
            self.handle.with_blocking(|c| {
                c.transfers_awaiting()
                    .into_iter()
                    .map(|t| TransferAsk {
                        id: t.id().to_vec(),
                        node: t.node.to_vec(),
                        former: t.former.to_vec(),
                        new_patron: t.new_patron.to_vec(),
                        asks: match t.stage {
                            rhtn_client::store::Stage::ReleaseAsked => TransferAsks::Release,
                            rhtn_client::store::Stage::TakeOffered => TransferAsks::Take,
                            _ => TransferAsks::Move,
                        },
                    })
                    .collect()
            })
        })
    }

    /// **This person's answer to a transfer waiting on them**: agreed, the
    /// move goes on to the next party; refused, it is dropped and nobody
    /// is told.
    pub fn answer_transfer(&self, id: Id, agree: bool) -> Result<(), Refused> {
        self.call("answer_transfer", || {
            let k = keyhash(&id).ok_or_else(|| Refused::new("a transfer is named by 32 bytes"))?;
            let msgs = self.handle.with_blocking(move |c| {
                c.answer_transfer(&k, agree)
                    .map_err(|a| Refused::new(rhtn_client::diag::abort(&a)))
            })?;
            self.save()?;
            self.net.carry_noting(msgs)?;
            Ok(())
        })
    }

    /// **Leave a patron** (`light-client-requirements.md` §4.2): minted,
    /// signed, appended and posted in one act, because there is nothing to
    /// propose and nobody to ask.
    ///
    /// **Exit is a right rather than a request** (design §6.2): the old
    /// patron does not sign, and no refusal can come back from them. What
    /// can come back is this client's own: no such relationship, or one
    /// already left, which a second departure must not advance a counter
    /// over.
    ///
    /// `reason` is the subject's own code where they give one, carried in
    /// the record and interpreted by nobody here.
    ///
    /// **What it costs is computed separately and before**:
    /// [`Participant::cost_of_leaving`] is §6's warning, and this call
    /// does not repeat it. Nothing here refuses a departure whose cost
    /// was never asked for — the person is being told, not gated.
    pub fn depart(&self, patron: Id, reason: Option<u64>) -> Result<Id, Refused> {
        self.call("depart", || {
            let p = keyhash(&patron).ok_or_else(|| Refused::new("a patron is 32 bytes"))?;
            let t = self.handle.with_blocking(move |c| {
                c.depart(p, reason)
                    .map(|t| t.to_vec())
                    .map_err(|a| Refused::new(rhtn_client::diag::abort(&a)))
            })?;
            // the departure is this key's own act and is already in the
            // outbox; a restart between signing and flooding must not lose
            // the counter it advanced
            self.net.carry_outbox(&self.handle)?;
            self.save()?;
            Ok(t)
        })
    }

    // ---- standing, computed here and kept nowhere (E2) -----------------

    /// **What this client's own policy makes of `subject`, now**
    /// (design §16.2, `light-client-requirements.md` §4.2).
    ///
    /// **Computed on demand and retained nowhere**, from this client's own
    /// copy of its horizon: the adoptions it holds, the meetings it was
    /// present at, and the determinations its patrons made. Nothing it
    /// sends depends on the answer (design §16.4), and no two clients owe
    /// each other the same one.
    #[must_use]
    pub fn standing(&self, subject: Id) -> f64 {
        self.call_plain("standing", || match keyhash(&subject) {
            None => 0.0,
            Some(k) => self.handle.with_blocking(move |c| c.standing(&k)),
        })
    }

    /// **One computation over a set** (design §16.2): each candidate's own
    /// standing, which of them the policy admits together, and what the
    /// admitted set can carry at once.
    ///
    /// A set is not the sum of its members — a conserving policy bounds
    /// what they can use jointly — so this is the call a screen makes when
    /// it is about to show several, and `standing` the one for a single
    /// party.
    #[must_use]
    pub fn evaluate(&self, candidates: Vec<Id>) -> Evaluation {
        self.call_plain("evaluate", || {
            let ks: Vec<Keyhash> = candidates.iter().filter_map(|c| keyhash(c)).collect();
            self.handle.with_blocking(move |c| {
                let e = c.evaluate(&ks);
                Evaluation {
                    individual: e
                        .individual
                        .iter()
                        .map(|(k, v)| Standing {
                            who: id_of(k),
                            score: *v,
                        })
                        .collect(),
                    admitted: e.admitted.iter().map(id_of).collect(),
                    joint: e.joint,
                }
            })
        })
    }

    // ---- key rotation (A1's third door, E4) --------------------------------

    /// **The prior key this device is rotating from**, where it is one.
    ///
    /// Nothing else here answers until this does: every call below is
    /// about a key that is being succeeded, and a device holding no prior
    /// key is an ordinary device.
    #[must_use]
    pub fn prior_key(&self) -> Option<Id> {
        self.call_plain("prior_key", || {
            self.handle
                .with_blocking(|c| c.prior_key().map(|k| id_of(&k)))
        })
    }

    /// **As a rotation's verifier, the query about the person in front of
    /// me** (design §9.1), under this meeting's pre-commitment and
    /// addressed to myself.
    ///
    /// **Only where my own records show I met the prior key claimed.** A
    /// verifier who never met them has nothing to recognise and is
    /// refused here rather than asked a question they cannot answer.
    pub fn recovery_query(&self, prior: Id) -> Result<Vec<u8>, Refused> {
        self.call("recovery_query", || {
            let k = keyhash(&prior).ok_or_else(|| Refused::new("a prior key is 32 bytes"))?;
            self.handle.with_blocking(move |c| {
                c.recovery_query(k)
                    .map(|q| q.encode())
                    .map_err(|a| Refused::new(rhtn_client::diag::abort(&a)))
            })
        })
    }

    /// **As a rotation's verifier: the one question of the meeting**
    /// (design §9.1), and on yes the hybrid response naming the prior key.
    ///
    /// **The recognition is the person's**, not the device's: this asks
    /// through the platform's own operator and refuses on anything but
    /// yes. The response says *personal knowledge* and *met*, which is
    /// what a rotation's verifier has and all they have.
    pub fn recognise(
        &self,
        query: Vec<u8>,
        consent: Vec<u8>,
        prior: Id,
    ) -> Result<Vec<u8>, Refused> {
        self.call("recognise", || {
            let k = keyhash(&prior).ok_or_else(|| Refused::new("a prior key is 32 bytes"))?;
            self.handle.with_blocking(move |c| {
                let q =
                    rhtn_client::query::VerificationQuery::decode(&query).map_err(Refused::new)?;
                c.recognise(&q, &consent, k)
                    .map_err(|a| Refused::new(rhtn_client::diag::abort(&a)))
            })
        })
    }

    /// **As the rotating subject: take a verifier's answer**, verified
    /// hybrid under that verifier and held.
    ///
    /// Refused where it is not about me, where it answers a query I did
    /// not consent to, or where it names another prior key: a rotation
    /// gathers recognitions of *one* predecessor, and a response about
    /// another is not evidence of this one.
    pub fn take_recovery_response(&self, bytes: Vec<u8>) -> Result<(), Refused> {
        self.call("take_recovery_response", || {
            self.handle
                .with_blocking(move |c| c.take_recovery_response(&bytes).map_err(Refused::new))
        })
    }

    /// **As the rotating subject: the block the adoption carries**
    /// (design §9.1) — the old key's successor statement over prior, new
    /// and patron, with the recognitions gathered — and the old archive's
    /// head where there is one.
    ///
    /// **Refused until somebody has recognised them.** A rotation with no
    /// match in it is a claim about a person that nobody made.
    pub fn recovery_block(&self, patron: Id) -> Result<RecoveryBlock, Refused> {
        self.call("recovery_block", || {
            let p = keyhash(&patron).ok_or_else(|| Refused::new("a patron is 32 bytes"))?;
            self.handle.with_blocking(move |c| {
                c.recovery_block(&p)
                    .map(|(block, head)| RecoveryBlock {
                        block,
                        old_head: head.map(|t| t.to_vec()),
                    })
                    .map_err(|a| Refused::new(rhtn_client::diag::abort(&a)))
            })
        })
    }

    /// **Seal every old line as the old key's last act** (design §9.0):
    /// one self-signed locator per relationship, at the counter the series
    /// reached.
    ///
    /// **After this the old key is gone from this client**, which is why
    /// it is the last thing it does. Empty where there is no prior key to
    /// seal with.
    #[must_use]
    pub fn seal_old_lines(&self) -> Vec<SealedLine> {
        self.call_plain("seal_old_lines", || {
            self.handle.with_blocking(|c| {
                c.seal_old_lines()
                    .into_iter()
                    .map(|(patron, seal)| SealedLine {
                        patron: id_of(&patron),
                        seal,
                    })
                    .collect()
            })
        })
    }

    /// **The chain proving my series under `patron`** (`wire-format.md`
    /// §4.6.1), presented when it is asked for and propagated to nobody.
    #[must_use]
    pub fn present_chain(&self, patron: Id) -> Vec<Vec<u8>> {
        self.call_plain("present_chain", || match keyhash(&patron) {
            None => Vec::new(),
            Some(p) => self.handle.with_blocking(move |c| c.present_chain(&p)),
        })
    }
}
