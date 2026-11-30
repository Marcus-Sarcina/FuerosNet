use super::*;

/// The envelope a presence record travels in, from the body every signer
/// signed and each signer's entry (`wire-format.md` §3.2).  **A signer
/// that does not name a keyhash is refused, not dropped**: an envelope
/// quietly built without one would be refused by every archive it reached
/// as a record short a signature, with nothing to say which.
#[uniffi::export]
pub fn presence_envelope(body: Vec<u8>, entries: Vec<SignedEntries>) -> Result<Vec<u8>, Refused> {
    let e = signer_entries(entries)?;
    Ok(rhtn_archive::tx::envelope_from_entries(
        rhtn_archive::tx::TYPE_PRESENCE,
        &body,
        &e,
    ))
}

/// The envelope a peering travels in, over its body and the two peers'
/// entries.
#[uniffi::export]
pub fn peering_envelope(body: Vec<u8>, entries: Vec<SignedEntries>) -> Result<Vec<u8>, Refused> {
    let e = signer_entries(entries)?;
    Ok(rhtn_archive::tx::envelope_from_entries(
        rhtn_archive::tx::TYPE_PEERING,
        &body,
        &e,
    ))
}

/// The envelope an adoption travels in.
#[uniffi::export]
pub fn adoption_envelope(body: Vec<u8>, entries: Vec<SignedEntries>) -> Result<Vec<u8>, Refused> {
    let e = signer_entries(entries)?;
    Ok(rhtn_archive::tx::envelope_from_entries(
        rhtn_archive::tx::TYPE_ADOPTION,
        &body,
        &e,
    ))
}

/// A subnet id from the boundary, where one was named.
pub(super) fn subnet_of(subnet: Option<Id>) -> Result<Option<Keyhash>, Refused> {
    match subnet {
        Some(s) => Ok(Some(
            keyhash(&s).ok_or_else(|| Refused::new("a subnet is 32 bytes"))?,
        )),
        None => Ok(None),
    }
}

pub(super) fn signer_entries(
    entries: Vec<SignedEntries>,
) -> Result<Vec<(Keyhash, Vec<u8>)>, Refused> {
    entries
        .into_iter()
        .enumerate()
        .map(|(i, s)| {
            keyhash(&s.signer)
                .map(|k| (k, s.entries))
                .ok_or_else(|| Refused::new(format!("signer {i} is not a 32-byte keyhash")))
        })
        .collect()
}

pub(super) fn basis_of(b: u32) -> Result<rhtn_client::selection::SelectionBasis, Refused> {
    match b {
        0 => Ok(rhtn_client::selection::SelectionBasis::Met),
        1 => Ok(rhtn_client::selection::SelectionBasis::InHorizon),
        2 => Ok(rhtn_client::selection::SelectionBasis::Reachable),
        3 => Ok(rhtn_client::selection::SelectionBasis::Discretionary),
        _ => Err(Refused::new(format!(
            "{b} is not a selection basis (`wire-format.md` §5.5 fixes 0 to 3)"
        ))),
    }
}

#[uniffi::export]
impl Platform {
    /// The platform's nine objects, handed over once — the ninth,
    /// diagnostics, hears nothing from a releasable build — and the
    /// engine's two models with the camera's frame geometry; both models
    /// empty is the reference stand-in (design §22.2).
    #[uniffi::constructor]
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        camera: Arc<dyn crate::device::Camera>,
        clock: Arc<dyn crate::device::Clock>,
        random: Arc<dyn crate::device::Random>,
        operator: Arc<dyn crate::device::Operator>,
        notices: Arc<dyn crate::device::Notices>,
        storage: Arc<dyn crate::device::Storage>,
        custody: Arc<dyn crate::device::Custody>,
        diagnostics: Arc<dyn crate::device::Diagnostics>,
        yunet: Vec<u8>,
        sface: Vec<u8>,
        frame_width: u32,
        frame_height: u32,
    ) -> Platform {
        platform(
            camera,
            clock,
            random,
            operator,
            notices,
            storage,
            custody,
            diagnostics,
            yunet,
            sface,
            frame_width,
            frame_height,
        )
    }
}

/// So a shell need not hold `Arc` itself.
#[allow(clippy::too_many_arguments)]
pub fn platform(
    camera: Arc<dyn crate::device::Camera>,
    clock: Arc<dyn crate::device::Clock>,
    random: Arc<dyn crate::device::Random>,
    operator: Arc<dyn crate::device::Operator>,
    notices: Arc<dyn crate::device::Notices>,
    storage: Arc<dyn crate::device::Storage>,
    custody: Arc<dyn crate::device::Custody>,
    diagnostics: Arc<dyn crate::device::Diagnostics>,
    yunet: Vec<u8>,
    sface: Vec<u8>,
    frame_width: u32,
    frame_height: u32,
) -> Platform {
    // **the engine is the shell's to supply and the kernel's to run**:
    // the two models' bytes and the camera's frame geometry; both models
    // absent is the reference stand-in, and a model that does not load
    // is said and then the stand-in, never a half-engine
    let engine = if yunet.is_empty() && sface.is_empty() {
        None
    } else {
        match rhtn_engine::SFace::from_onnx(
            &yunet,
            &sface,
            frame_width as usize,
            frame_height as usize,
            rhtn_engine::Thresholds::default(),
        ) {
            Ok(e) => Some(Arc::new(e)),
            Err(why) => {
                tracing::warn!(target: "platform", %why, "platform.engine.refused");
                None
            }
        }
    };
    Platform {
        camera,
        clock,
        random,
        operator,
        notices,
        storage,
        custody,
        diagnostics,
        engine,
    }
}

/// **Whether an instance's proof is the one its token produces**
/// (`rhtn_crypto::enrolment`): the check a provisioning page runs before
/// anything is signed.
///
/// `infra-client-requirements.md` §8.2 has the operator reach their own
/// instance out of band, and the hazard is substitution — something else
/// answering at that address would offer *its* transport key, and a run
/// signed over it would delegate this identity to a stranger. The token is
/// known to the operator who wrote the configuration and to the instance
/// that read it, and is used as a MAC key and never sent.
///
/// **A page that cannot check this must not sign.** Nothing below this
/// line is reversible: a run is a credential, and the far side keeps it.
#[uniffi::export]
pub fn enrolment_proof_checks(
    token: Vec<u8>,
    nonce: Vec<u8>,
    transport_key: Vec<u8>,
    shown: Vec<u8>,
) -> Result<bool, Refused> {
    let token: [u8; 32] = token
        .as_slice()
        .try_into()
        .map_err(|_| Refused::new("an enrolment token is 32 bytes"))?;
    let key: [u8; 32] = transport_key
        .as_slice()
        .try_into()
        .map_err(|_| Refused::new("a transport key is 32 bytes"))?;
    if nonce.len() != rhtn_crypto::enrolment::NONCE_BYTES {
        return Err(Refused::new(format!(
            "a nonce is {} bytes",
            rhtn_crypto::enrolment::NONCE_BYTES
        )));
    }
    Ok(rhtn_crypto::enrolment::checks(&token, &nonce, &key, &shown))
}

/// What a dataset hand-over came to on the device that took it
/// (`rhtn_client::ceremony::Reconciled`): counts the shell shows, and
/// nothing of the content.
#[derive(uniffi::Record, Debug, Clone, Copy, PartialEq, Eq)]
pub struct DatasetTaken {
    /// Records appended to the archive.
    pub records: u64,
    /// Contacts inserted.
    pub contacts: u64,
    /// Everything else inserted: capture rows, late responses,
    /// disclosure sets, profiles, direct hints.
    pub other: u64,
    /// Records that did not verify or did not chain.
    pub refused: u64,
}

/// **A transfer waiting on this person** (`wire-format.md` §7.10.4).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct TransferAsk {
    /// What names it, for [`Participant::answer_transfer`].
    pub id: Id,
    /// The node moving.
    pub node: Id,
    /// The patron it moves from.
    pub former: Id,
    /// The patron it moves to.
    pub new_patron: Id,
    /// What this person is asked.
    pub asks: TransferAsks,
}

/// **What a transfer asks of the person it waits on** (design §6.2.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum TransferAsks {
    /// As the former patron: to release `node` to `new_patron`.
    Release,
    /// As the new patron: to take `node` from `former`.
    Take,
    /// As the node: to sign the adoption under `new_patron`.
    Move,
}

/// **One invitation to send**: where to send it, and what to send.
///
/// The address is the member's own, given at the adoption, and leaves this
/// device only toward that member (`light-client-requirements.md` §1.5).
#[derive(uniffi::Record)]
pub struct Invite {
    /// **Whose invitation this is**, hex: the member the link indexes.
    ///
    /// Here so a shell can remember it has already sent to them for a
    /// given node without parsing a link it did not compose, and without
    /// keying that memory on the address — the one field here that
    /// identifies a person outside this network.
    pub who: String,
    /// The address its subject gave — a number, an address.
    pub to: String,
    /// The `fueros://attach` link, composed by the kernel.
    pub link: String,
}

/// **An invitation to serve from a node, read and placed**
/// (`rhtn_client::invitation`).
///
/// **The node's key is not in the link and is not here from it.** A
/// member's node is its patron's and the patron is in the member's own
/// archive, so what a link carries is an address and an **index** into the
/// memberships this device holds — which is checked, never believed. So a
/// link cannot introduce a patron and cannot point at a stranger.
#[derive(uniffi::Record)]
pub struct Invited {
    /// Where the node answers, as an address and a port.
    pub at: String,
    /// What the inviter calls themselves. **A claim and never a fact.**
    pub as_label: Option<String>,
    /// **The key that must answer there**, from this device's own records:
    /// the patron whose node this is. Absent where the invitation could
    /// not be placed, and `why` says what to tell the person.
    pub node: Option<String>,
    /// Where several memberships could be meant, the patrons to choose
    /// between — hex, in the order the kernel holds them.
    pub choose: Vec<String>,
    /// What to tell the person where there is nothing to agree to: a
    /// patron this device is not under, an identity that is not the one
    /// running here, or no patron at all. Empty where [`Invited::node`] or
    /// [`Invited::choose`] is the answer.
    pub why: String,
    /// The subnet the invitation named, hex: a hint, checked against what
    /// this device holds where it is used.
    pub subnet: Option<String>,
}

/// **Read an invitation**, or refuse it in the words the person is told.
#[uniffi::export]
pub fn invitation_say(text: String) -> String {
    match rhtn_client::invitation::parse(&text) {
        Ok(_) => String::new(),
        Err(e) => e.say(),
    }
}

/// Bytes as lower-case hex, in this file's own idiom.
pub(super) fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// **One row of this client's own horizon, ready to post to a node it
/// operates** (`rhtn_client::model::HorizonRow`): every field already in
/// the form the administration surface reads, so a shell composes a body
/// and does not compose a protocol.
///
/// **Hex, because this ends up in a form.** The surface takes
/// `application/x-www-form-urlencoded` like the acts beside it, so a shell
/// posts these as they are.
#[derive(uniffi::Record)]
pub struct HorizonRow {
    /// The subordinate, 64 hex digits.
    pub node: String,
    /// The patron, 64 hex digits.
    pub patron: String,
    /// The series the adoption opened.
    pub series: u32,
    /// The adoption that opened it, 64 hex digits.
    pub adoption: String,
    /// The patron's clock on that adoption.
    pub from: u64,
    /// The subnet the locator named, where it named one.
    pub anchor: Option<String>,
    /// The patron's slot the locator claimed, where it claimed one.
    pub slot: Option<u8>,
    /// The member's key material, hex: what lets the node authenticate the
    /// member when it connects, which a keyhash cannot do alone.
    pub material: String,
    /// This client's own counter for the row.
    pub revision: u64,
}

/// **A package offered for installation, as a link or a code carries it**
/// (`rhtn_client::offering`; `light-client-requirements.md` §10).
#[derive(uniffi::Record)]
pub struct PackageOffering {
    /// What the operator reads: the distributor's own label, **and a claim
    /// rather than a checked fact** — nothing here compares it against the
    /// image or the manifest.
    pub name: String,
    /// The image reference the machine will pull.
    pub image: String,
    /// The authority suggested for it, which the operator may change.
    pub authority: String,
    /// The port suggested, where one is suggested.
    pub port: Option<u16>,
    /// **The package's own manifest**, which is what the operator is
    /// admitting: show it before the act (§9.1's supply chain).
    pub manifest: String,
}

/// **Read an offering**, or refuse it with the words a person is told.
///
/// **It authorises nothing.** What comes back fills a screen its reader
/// confirms: there is no resource identity here, no owner, no instance and
/// no key, because the format has no such field — an offering naming one
/// is read without it.
#[uniffi::export]
pub fn package_offering_read(text: String) -> Result<PackageOffering, Refused> {
    let o = rhtn_client::offering::parse(&text).map_err(|r| Refused::new(r.say()))?;
    Ok(PackageOffering {
        name: o.name,
        image: o.image,
        authority: o.authority,
        port: o.port,
        manifest: o.manifest,
    })
}

/// **Compose one**, which is what a distributor does — exported so this
/// project can offer its own test application through the same definition
/// a client reads, rather than a second one written beside it.
#[uniffi::export]
pub fn package_offering_compose(offering: PackageOffering) -> String {
    rhtn_client::offering::compose(&rhtn_client::offering::Offering {
        name: offering.name,
        image: offering.image,
        authority: offering.authority,
        port: offering.port,
        manifest: offering.manifest,
    })
}

/// **A fresh identity for a resource, of which only the keyhash is kept**
/// (`infra-client-requirements.md` §9.4).
///
/// An install names the resource the package is hosted as, and an offering
/// cannot carry one — the identity is the operator's to mint, and they
/// should not be typing sixty-four hex digits. So one is minted here and
/// **the secret halves are dropped**, which is what `packaging/testapp.sh`
/// has always done for the same reason.
///
/// **What that is and is not.** For a socket-backed package the resource
/// keyhash is an identifier its host hands out and its members name; the
/// key an instance *signs* with is a different thing, provisioned per
/// instance at its creation and written into the hosting file as its
/// public half (`resource-requirements.md` §3.3,
/// `infra-client-requirements.md` §9.3). The node carries that signature
/// and does not verify it in this version, so nothing here needs the
/// secret — and when verification arrives, provisioning that key is the
/// work that arrives with it, not a key this client should have kept.
#[uniffi::export]
pub fn fresh_resource_keyhash() -> String {
    let (ed, pq) = (
        rhtn_transport::tls::random_bytes::<32>(),
        rhtn_transport::tls::random_bytes::<32>(),
    );
    let id = rhtn_crypto::SigningIdentity::from_seeds(&ed, &pq);
    id.public
        .keyhash
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// **The keyhash a seed pair names**, lower-case hex: what a device calls
/// one of the identities it holds ([author, 2026-11-07]: several at once,
/// since a key rotation replaces the key one subnet knows and leaves the
/// others live).
///
/// **Needed before a kernel is opened on them.** A shell holding several
/// identities has to name each one's storage, and the name is its
/// keyhash — so it must be derivable from the seeds alone, without
/// starting anything. Takes the 64 bytes a shell seals: the Ed25519 seed
/// and the ML-DSA seed, in that order.
///
/// **Derives and keeps nothing.** The identity it builds lives for the
/// length of the call and the seeds are the caller's.
#[uniffi::export]
pub fn keyhash_of_seeds(seeds: Vec<u8>) -> Result<String, Refused> {
    if seeds.len() != 64 {
        return Err(Refused::new(
            "a seed pair is 64 bytes: the Ed25519 seed and the ML-DSA seed",
        ));
    }
    let (ed, pq): ([u8; 32], [u8; 32]) = (
        seeds[..32].try_into().expect("32 of 64"),
        seeds[32..].try_into().expect("32 of 64"),
    );
    let id = rhtn_crypto::SigningIdentity::from_seeds(&ed, &pq);
    Ok(id
        .public
        .keyhash
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect())
}

/// **A `NetworkPoint` for an instance at this address** (`wire-format.md`
/// §4.4), encoded, for the two records below.
///
/// IPv4 only, said rather than guessed at: the point encoding carries four
/// octets, and a provisioning page handed a v6 address should say so to
/// its operator rather than quietly name a different host.
///
/// **The provider and the zone go in where the caller knows them**
/// [author, 2026-11-06]: a launch does — it chose them both — and the next
/// operator's ordering is only as good as what the records carry
/// (`light-client-requirements.md` §6). Both are self-asserted and
/// validated nowhere (design §17.3), and **a zone without an ASN is
/// dropped**, the pair being the unit and a provider's own word meaning
/// nothing apart from it.
#[uniffi::export]
pub fn network_point(
    host: String,
    port: u16,
    asn: Option<u64>,
    zone: Option<String>,
) -> Result<Vec<u8>, Refused> {
    let v4: std::net::Ipv4Addr = host
        .parse()
        .map_err(|_| Refused::new(format!("`{host}` is not an IPv4 address")))?;
    let mut point = rhtn_transport::session::NetworkPoint::new(v4.octets(), Some(u64::from(port)));
    if let Some(asn) = asn {
        point = point.with_asn(asn);
        if let Some(zone) = zone.filter(|z| !z.is_empty() && z.len() <= 32) {
            point = point.with_zone(zone);
        }
    }
    let mut out = Vec::new();
    point.encode(&mut out);
    Ok(out)
}

/// **The IPv4 address an encoded `NetworkPoint` names** (`wire-format.md`
/// §4.4), dotted, or nothing where the bytes are not a point: read here
/// by the codec's own decoder, so no shell keeps a second parser of it.
#[uniffi::export]
pub fn network_point_ip(point: Vec<u8>) -> Option<String> {
    let p = rhtn_transport::session::NetworkPoint::decode_bytes(&point).ok()?;
    Some(std::net::Ipv4Addr::from(p.ip).to_string())
}

/// **The same point at another IPv4 address**, for re-signing a moved
/// node's records: the address replaced, and the ASN, the zone and the
/// port it was signed with kept as they were.
#[uniffi::export]
pub fn network_point_at(point: Vec<u8>, host: String) -> Result<Vec<u8>, Refused> {
    let mut p = rhtn_transport::session::NetworkPoint::decode_bytes(&point)
        .map_err(|_| Refused::new("those bytes are not a network point"))?;
    let v4: std::net::Ipv4Addr = host
        .parse()
        .map_err(|_| Refused::new(format!("`{host}` is not an IPv4 address")))?;
    p.ip = v4.octets();
    Ok(p.encode_bytes())
}

impl Participant {
    /// **Write a post and hand it over** (`light-client-requirements.md`
    /// §4.5): signed by the identity where this device holds its seed and
    /// under its delegated key where it does not, kept in the pool, and
    /// carried to the node serving this client in the subnet. A post the
    /// node did not take is forgotten, so the pool never shows as posted
    /// what nobody else holds.
    pub(super) fn board_write(
        &self,
        subnet: &[u8],
        reach: Option<(u64, u64)>,
        thread: Option<[u8; 32]>,
        title: Option<String>,
        text: String,
    ) -> Result<(), Refused> {
        let subnet = keyhash(subnet).ok_or_else(|| Refused::new("a subnet is 32 bytes"))?;
        let device = self.net.delegated_signer();
        let msgs = self
            .handle
            .with_blocking(move |c| {
                let delegated = device.as_ref().map(|(signer, delegation)| {
                    (
                        signer as &dyn rhtn_crypto::signer::Sign1,
                        delegation.as_slice(),
                    )
                });
                c.board_post(delegated, &subnet, reach, thread, title.as_deref(), &text)
            })
            .map_err(Refused::new)?;
        let post: Option<Vec<u8>> = msgs.iter().find_map(|m| match m {
            rhtn_client::ceremony::Msg::BoardPost { bytes, .. } => {
                rhtn_archive::board::BoardPost::decode(bytes)
                    .ok()
                    .map(|f| f.post)
            }
            _ => None,
        });
        if let Err(e) = self.net.board_carry(msgs) {
            if let Some(post) = post {
                self.handle
                    .with_blocking(move |c| c.board_forget(&subnet, &post));
            }
            return Err(e);
        }
        self.save()
    }

    /// **Ask `node` for the icon of each resource there, once a run**
    /// (`rhtn_client::ceremony::ICON_PATH`) [author, 2026-11-23,
    /// 2026-11-25]: after a sweep, for what it found that has not been
    /// asked. **The node answers from the file each package's installation
    /// delivered**, so this reaches no resource the person has not opened
    /// and runs nothing of one. An answer not delivered is asked again at
    /// the next sweep, and a node that stops answering ends the round.
    pub(super) fn icons_at(&self, node: rhtn_model::Keyhash) {
        let wanted = self.handle.with_blocking(move |c| c.icons_wanted(node));
        for r in wanted {
            let msg = self.handle.with_blocking(move |c| c.icon_request(node, r));
            let Ok(answers) = self.net.carry_for_answer(vec![msg]) else {
                return;
            };
            let Some(reply) = answers.into_iter().next() else {
                continue;
            };
            if let Ok((0, body)) = self
                .handle
                .with_blocking(move |c| c.take_resource_response(&reply))
            {
                self.handle
                    .with_blocking(move |c| c.take_icon(r, body.as_deref()));
            }
        }
    }

    /// Carry one request to a resource and read what came back, once.
    pub(super) fn carry_to_resource(
        &self,
        node: rhtn_model::Keyhash,
        resource: rhtn_model::Keyhash,
        msg: rhtn_client::ceremony::Msg,
    ) -> Result<ResourceAnswer, Refused> {
        let answers = self.net.carry_for_answer(vec![msg])?;
        let reply = answers
            .into_iter()
            .next()
            .ok_or_else(|| Refused::new("the node hosting it answered nothing"))?;
        let (status, body) = self
            .handle
            .with_blocking(move |c| c.take_resource_response(&reply))
            .map_err(Refused::new)?;
        // **the HTTP message is read here.** `wire-format.md` §11.2
        // names the hazard a second parser creates on the node's side
        // of this exchange — two parties disagreeing where one
        // message ends — and a shell parsing what the kernel handed
        // it raw would be that second parser on this side.
        let mut answer = ResourceAnswer {
            status,
            page: None,
            unreadable: None,
            ask: None,
        };
        let Some(bytes) = body else {
            return Ok(answer);
        };
        match rhtn_client::resource::answer(&bytes) {
            Err(e) => answer.unreadable = Some(e.say()),
            // **an ask is read, not shown**: the body is the question,
            // taken by the kernel under a number
            Ok(a) if a.shape == rhtn_client::resource::Shape::Ask => {
                let body = a.body;
                match self
                    .handle
                    .with_blocking(move |c| c.take_utility_ask(node, resource, &body))
                {
                    Ok((id, ask)) => {
                        answer.ask = Some(UtilityAsk {
                            id,
                            utility: ask.utility.name().into(),
                            purpose: ask.purpose,
                            retention: ask.retention,
                            resource,
                            node,
                            payload: ask.payload,
                            precision: ask.precision,
                            media: ask.media,
                            channel: ask.channel,
                            seconds: ask.seconds,
                        })
                    }
                    Err(m) => {
                        answer.unreadable =
                            Some(format!("the resource's ask could not be read: {}", m.say()))
                    }
                }
            }
            Ok(a) => {
                answer.page = Some(ResourcePage {
                    http_status: a.http_status as u32,
                    media: a.media,
                    charset: a.charset,
                    shape: match a.shape {
                        rhtn_client::resource::Shape::Page => PageShape::Page,
                        rhtn_client::resource::Shape::Text => PageShape::Text,
                        rhtn_client::resource::Shape::Other | rhtn_client::resource::Shape::Ask => {
                            PageShape::Other
                        }
                    },
                    policy: a.policy,
                    runs_script: a.runs_script,
                    body: a.body,
                })
            }
        }
        Ok(answer)
    }
}
