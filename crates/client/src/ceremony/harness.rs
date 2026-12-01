use super::*;

/// One message on one path.
#[derive(Debug, Clone)]
pub struct Sent {
    /// Who sent it.
    pub from: Keyhash,
    /// Who it went to.
    pub to: Keyhash,
    /// What was sent.
    pub msg: Msg,
}

/// **An in-process carrier for what crosses a local interface**: every
/// client in one place, every message moved by hand and logged with its
/// path, so a test can say what travelled where.
///
/// **What it may drive** [author, 2026-10-14]: the local exchanges of a
/// meeting ([`Harness::exchanges`]), the adoption on a record already
/// held ([`Harness::adopt`]) and a recovery meeting, which is two people
/// face to face with no node in it. It drove the ceremony's conversation
/// until 2026-10-14, gathering the responses and the signatures itself —
/// which is the kernel's work in production, from arrivals — and the
/// first case moved to the end-to-end path exposed a defect that driver
/// had hidden. The conversation now runs where it runs: beside a node,
/// over the sessions, in `adaptors/tests`.
#[derive(Default)]
pub struct Harness {
    /// Every client on the harness, by keyhash.
    pub clients: BTreeMap<Keyhash, Client>,
    /// Every message moved, in order, with its path.
    pub log: Vec<Sent>,
}

impl Harness {
    /// Put `c` on the harness; its keyhash, which is how it is reached.
    pub fn add(&mut self, c: Client) -> Keyhash {
        let k = c.keyhash();
        self.clients.insert(k, c);
        k
    }

    /// The client `k`.  Panics where the harness holds none, which in a
    /// test is the test's own error.
    pub fn client(&mut self, k: &Keyhash) -> &mut Client {
        self.clients.get_mut(k).expect("a client on the harness")
    }

    pub(super) fn send(&mut self, from: Keyhash, to: Keyhash, msg: Msg) -> Msg {
        // the event names what moved and how much of it, never the bytes.
        // The log beneath keeps the message itself for the tests' path
        // assertions (which bytes reached whom): harness state, in process,
        // and rendered by nothing.
        tracing::debug!(
            target: "harness",
            from = %id8(&from),
            to = %id8(&to),
            msg = crate::diag::msg(&msg),
            bytes = msg.payload().len(),
            "harness.send"
        );
        self.log.push(Sent {
            from,
            to,
            msg: msg.clone(),
        });
        msg
    }

    /// The messages that travelled to `to`.
    pub fn to(&self, to: &Keyhash) -> Vec<&Sent> {
        self.log.iter().filter(|s| s.to == *to).collect()
    }

    /// **The local exchanges of one ceremony** (`wire-format.md` §14.3;
    /// design §7.1 steps 1 to 5): the two intents across the optical
    /// channel, the capture keys crossed
    /// and each party capturing the other.
    ///
    /// **This is what a harness may drive** [author, 2026-10-14]: every
    /// step here is a user's act or a device's — a code shown, a phone
    /// held up, a camera run — and the bytes cross a local interface that
    /// no node takes part in. Everything after it is the conversation,
    /// which the kernel drives from arrivals and which the adaptors'
    /// tests exercise over real sessions.
    pub fn exchanges(
        &mut self,
        a: Keyhash,
        b: Keyhash,
        a_nominees: Vec<Keyhash>,
        b_nominees: Vec<Keyhash>,
    ) -> Result<(), Abort> {
        let ia = self.client(&a).begin(Some(b), a_nominees, true)?;
        let ib = self.client(&b).begin(Some(a), b_nominees, false)?;
        self.cross(a, b, ia, ib)
    }

    /// The intents, channels and captures, once both sides have begun.
    pub(super) fn cross(
        &mut self,
        a: Keyhash,
        b: Keyhash,
        ia: Intent,
        ib: Intent,
    ) -> Result<(), Abort> {
        let m = self.send(a, b, Msg::Intent(ia));
        let Msg::Intent(i) = &m else { unreachable!() };
        self.client(&b).take_intent(a, i)?;
        let m = self.send(b, a, Msg::Intent(ib));
        let Msg::Intent(i) = &m else { unreachable!() };
        self.client(&a).take_intent(b, i)?;
        // 3. capture keys cross, then each captures the other
        let ka = self.client(&a).capture_key()?;
        let kb = self.client(&b).capture_key()?;
        self.send(a, b, Msg::CaptureKey(ka.clone()));
        self.send(b, a, Msg::CaptureKey(kb.clone()));
        self.client(&b).capture(ka)?;
        self.client(&a).capture(kb)?;
        Ok(())
    }

    /// **The adoption alone, on a presence record already held**
    /// (design §8.2): the patron proposes, both sign, and both take it.
    ///
    /// `pop` is the meeting the adoption rests on, which the caller
    /// brings — a test needs the *evidence* of a ceremony here, and the
    /// ceremony itself is the kernel's to run over the payload path
    /// [author, 2026-10-14].
    pub fn adopt(
        &mut self,
        node: Keyhash,
        patron: Keyhash,
        pop: Txid,
        series: u32,
    ) -> Result<Txid, Abort> {
        let node_back = self.client(&node).back_pointers();
        let body = self.client(&patron).propose_adoption(
            node,
            &node_back,
            Adopting {
                evidence: Evidence::Presence(pop),
                series,
                presented_head: None,
                key_material: None,
                carrying: None,
            },
        )?;
        let m = self.send(patron, node, Msg::AdoptionBody(body));
        let Msg::AdoptionBody(body) = m else {
            unreachable!()
        };
        // **the node checks what it signs**, as it does on a phone: the
        // body arrived from the patron and nothing else vouches for it
        let n_entries = self.client(&node).review_and_sign_adoption(&body)?;
        self.send(node, patron, Msg::Signed(Ok(n_entries.clone())));
        let p_entries = self.client(&patron).sign_body(&body).unwrap();
        let envelope = envelope_from_entries(
            TYPE_ADOPTION,
            &body,
            &[(node, n_entries), (patron, p_entries)],
        );
        let t = self.client(&patron).take_adoption(&envelope)?;
        self.send(patron, node, Msg::Record(envelope.clone()));
        self.client(&node).take_adoption(&envelope)?;
        Ok(t)
    }

    /// A recovery meeting (design §9.1): `subject`, holding its prior key,
    /// meets `verifier`, a prior counterparty of that key, with its new
    /// key.  The meeting opens as a ceremony through capture; then the
    /// verifier is its own querier, the subject's new key consents, the
    /// verifier's person recognises, and the hybrid response goes to the
    /// subject.  No record is produced; the response is what the meeting
    /// yields.
    pub fn run_recovery_meeting(
        &mut self,
        subject: Keyhash,
        verifier: Keyhash,
    ) -> Result<Vec<u8>, Abort> {
        let prior = self.client(&subject).prior_key().ok_or(Abort::NoPriorKey)?;
        let ia = self.client(&subject).begin(Some(verifier), vec![], true)?;
        let ib = self.client(&verifier).begin(Some(subject), vec![], false)?;
        let m = self.send(subject, verifier, Msg::Intent(ia));
        let Msg::Intent(i) = &m else { unreachable!() };
        self.client(&verifier).take_intent(subject, i)?;
        let m = self.send(verifier, subject, Msg::Intent(ib));
        let Msg::Intent(i) = &m else { unreachable!() };
        self.client(&subject).take_intent(verifier, i)?;
        let ks = self.client(&subject).capture_key()?;
        let kv = self.client(&verifier).capture_key()?;
        self.send(subject, verifier, Msg::CaptureKey(ks.clone()));
        self.send(verifier, subject, Msg::CaptureKey(kv.clone()));
        self.client(&verifier).capture(ks)?;
        self.client(&subject).capture(kv)?;
        // the claim, the query, the consent, the recognition
        self.send(subject, verifier, Msg::ClaimPrior(prior));
        let q = self.client(&verifier).recovery_query(prior)?;
        let m = self.send(verifier, subject, Msg::ConsentRequest(q.clone()));
        let Msg::ConsentRequest(q) = m else {
            unreachable!()
        };
        let (consent, _) = self
            .client(&subject)
            .consent(&q)
            .ok_or(Abort::NotRecognised)?;
        let m = self.send(
            subject,
            verifier,
            Msg::Consent {
                query_id: q.query_id(),
                consent,
            },
        );
        let Msg::Consent { consent, .. } = m else {
            unreachable!()
        };
        let resp = self.client(&verifier).recognise(&q, &consent, prior)?;
        let m = self.send(verifier, subject, Msg::RecoveryResponse(resp));
        let Msg::RecoveryResponse(resp) = m else {
            unreachable!()
        };
        self.client(&subject)
            .take_recovery_response(&resp)
            .map_err(Abort::Record)?;
        // the meeting closes without a record
        self.client(&subject).subject.close_window();
        self.client(&subject).abandon();
        self.client(&verifier).subject.close_window();
        self.client(&verifier).abandon();
        Ok(resp)
    }

    /// The recovery adoption (design §9.0; `wire-format.md` §4.1): the
    /// subject assembles the block from what its meetings yielded and its
    /// old key's statement, the patron proposes the adoption and checks
    /// the block against it, both sign, and the old lines are sealed as
    /// the old key's last act before the adoption goes anywhere.
    pub fn run_recovery_adoption(
        &mut self,
        subject: Keyhash,
        patron: Keyhash,
        series: u32,
    ) -> Result<Txid, Abort> {
        let (block, head) = self.client(&subject).recovery_block(&patron)?;
        let m = self.send(
            subject,
            patron,
            Msg::RecoveryProposal {
                block,
                presented_head: head,
            },
        );
        let Msg::RecoveryProposal {
            block,
            presented_head,
        } = m
        else {
            unreachable!()
        };
        let node_back = self.client(&subject).back_pointers();
        let km = self.client(&subject).public.key_material();
        let body = self.client(&patron).propose_adoption(
            subject,
            &node_back,
            Adopting {
                evidence: Evidence::Recovery(block),
                series,
                presented_head,
                key_material: Some(km),
                carrying: None,
            },
        )?;
        let m = self.send(patron, subject, Msg::AdoptionBody(body));
        let Msg::AdoptionBody(body) = m else {
            unreachable!()
        };
        let s_entries = self.client(&subject).sign_body(&body).unwrap();
        self.send(subject, patron, Msg::Signed(Ok(s_entries.clone())));
        let p_entries = self.client(&patron).sign_body(&body).unwrap();
        let envelope = envelope_from_entries(
            TYPE_ADOPTION,
            &body,
            &[(subject, s_entries), (patron, p_entries)],
        );
        // the old key's last act, before the adoption is pushed
        let seals = self.client(&subject).seal_old_lines();
        for (holder, seal) in seals {
            self.send(subject, holder, Msg::Seal(seal));
        }
        let t = self.client(&patron).take_adoption(&envelope)?;
        self.send(patron, subject, Msg::Record(envelope.clone()));
        self.client(&subject).take_adoption(&envelope)?;
        Ok(t)
    }
}

/// The port a `NetworkPoint` means when it names none (`wire-format.md`
/// §7.6; the transport's `NetworkPoint::socket` reads it the same way).
pub(super) const DEFAULT_QUIC_PORT: u64 = 7431;

/// The `NetworkPoint` a `host:port` names, as `wire-format.md` §7.6 encodes
/// one: key 1 the four octets, key 3 the port, absent at the default
/// (§4.4), written with the codec alone so the kernel needs no transport
/// crate for it.
/// `None` for anything but a v4 address.
pub(super) fn point_bytes(address: &str) -> Option<Vec<u8>> {
    use rhtn_codec::encode::*;
    let addr: std::net::SocketAddr = address.parse().ok()?;
    let std::net::IpAddr::V4(ip) = addr.ip() else {
        return None;
    };
    let port = u64::from(addr.port());
    let mut out = Vec::new();
    emit_map_head(&mut out, 1 + (port != DEFAULT_QUIC_PORT) as usize);
    emit_uint(&mut out, 1);
    emit_bstr(&mut out, &ip.octets());
    if port != DEFAULT_QUIC_PORT {
        emit_uint(&mut out, 3);
        emit_uint(&mut out, port);
    }
    Some(out)
}

/// The `host:port` a bare `NetworkPoint` names, as an invitation's `at`
/// carries it: the four octets and the port, the default where it names
/// none (`wire-format.md` §4.4). `None` for bytes that are not one point.
pub(super) fn point_address(point: &[u8]) -> Option<String> {
    use rhtn_codec::cbor::{Item, as_uint, map_get, parse_all};
    rhtn_codec::schema::unsigned_network_point(point).ok()?;
    let item = parse_all(point).ok()?;
    let Item::Map(m) = &item else {
        return None;
    };
    let Some(Item::Bytes(r)) = map_get(m, 1) else {
        return None;
    };
    let ip: [u8; 4] = point[r.clone()].try_into().ok()?;
    let port = map_get(m, 3).and_then(as_uint).unwrap_or(DEFAULT_QUIC_PORT);
    Some(format!("{}:{port}", std::net::Ipv4Addr::from(ip)))
}

/// Strip any signed-record zone (key 4) or ASN (key 2) from a `NetworkPoint`
/// read out of an `EndpointRecord`, returning the canonical zone-free unsigned
/// `NetworkPoint` (§4.4) suitable for unsigned carriages and
/// `GrandpatronNotice`.
pub(super) fn bare_point_from_endpoint(point: &[u8]) -> Option<Vec<u8>> {
    use rhtn_codec::cbor::{Item, as_uint, map_get, parse_all};
    let item = parse_all(point).ok()?;
    let Item::Map(m) = &item else {
        return None;
    };
    let Some(Item::Bytes(r)) = map_get(m, 1) else {
        return None;
    };
    let ip: [u8; 4] = point[r.clone()].try_into().ok()?;
    let port = map_get(m, 3).and_then(as_uint).unwrap_or(DEFAULT_QUIC_PORT);
    point_bytes(&format!("{}:{port}", std::net::Ipv4Addr::from(ip)))
}

/// The names of the relations [`Client::durable_parts`] writes.
pub const RELATION_ARCHIVE: &str = "archive";
/// The store relation.
pub const RELATION_STORE: &str = "store";
/// The payload relation: keys, sessions, agreements, attachments.
pub const RELATION_PAYLOAD: &str = "payload";
/// The horizon relation: what was seen, and the snapshot.
pub const RELATION_HORIZON: &str = "horizon";
/// The delegations relation.
pub const RELATION_DELEGATIONS: &str = "delegations";
/// The holder relation: whose this is, the provider credential, the application secret.
pub const RELATION_HOLDER: &str = "holder";
/// Every relation, in the order written.
pub const RELATIONS: [&str; 6] = [
    RELATION_ARCHIVE,
    RELATION_STORE,
    RELATION_PAYLOAD,
    RELATION_HORIZON,
    RELATION_DELEGATIONS,
    RELATION_HOLDER,
];
/// The version word every relation carries first.
pub const RELATION_VERSION: u64 = 1;

pub(super) enum HeldSeen {
    Fact(Txid, u64),
    Act(Vec<u8>),
}

/// What a stored state parses to before any of it lands.
pub(super) struct Parsed {
    pub(super) owner: Option<[u8; 32]>,
    pub(super) recs: Vec<Vec<u8>>,
    pub(super) store: ClientStore,
    pub(super) payload: PayloadState,
    pub(super) held: Vec<HeldSeen>,
    pub(super) snap: rhtn_archive::topology::Snapshot,
    pub(super) delegations: Vec<u8>,
    pub(super) provider: Option<Vec<u8>>,
    pub(super) application_secret: Option<Zeroizing<[u8; 32]>>,
}

impl Parsed {
    /// The same reading for the one blob and for the relations: each item
    /// with the bytes it indexes into.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn read(
        archive: &rhtn_codec::cbor::Item,
        ab: &[u8],
        store: &rhtn_codec::cbor::Item,
        sb: &[u8],
        payload: &rhtn_codec::cbor::Item,
        pb: &[u8],
        seen: &rhtn_codec::cbor::Item,
        snapshot: &rhtn_codec::cbor::Item,
        hb: &[u8],
        delegations: &rhtn_codec::cbor::Item,
        db: &[u8],
        holder: &rhtn_codec::cbor::Item,
        ob: &[u8],
    ) -> Result<Parsed, String> {
        use crate::durable::*;
        let recs: Vec<Vec<u8>> = array(archive)
            .ok_or("records")?
            .iter()
            .map(|x| bytes(ab, x))
            .collect::<Option<_>>()
            .ok_or("records")?;
        let store = ClientStore::decode(&bytes(sb, store).ok_or("store")?).ok_or("store")?;
        let payload =
            PayloadState::decode(&bytes(pb, payload).ok_or("payload")?).ok_or("payload")?;
        let held: Vec<HeldSeen> = array(seen)
            .ok_or("horizon")?
            .iter()
            .map(|x| match x {
                rhtn_codec::cbor::Item::Array(_) => {
                    let pair = array(x)?;
                    if pair.len() != 2 {
                        return None;
                    }
                    Some(HeldSeen::Fact(fixed::<32>(hb, &pair[0])?, uint(&pair[1])?))
                }
                _ => bytes(hb, x).map(HeldSeen::Act),
            })
            .collect::<Option<_>>()
            .ok_or("horizon")?;
        let snap =
            rhtn_archive::topology::Snapshot::decode(&bytes(hb, snapshot).ok_or("snapshot")?)
                .ok_or("snapshot")?;
        let delegations = bytes(db, delegations).ok_or("delegations")?;
        let (owner, provider, application_secret) = match holder {
            rhtn_codec::cbor::Item::Array(a) if a.len() == 2 || a.len() == 3 => {
                let parts = array(holder).ok_or("holder")?;
                let owner = Some(fixed::<32>(ob, &parts[0]).ok_or("owner")?);
                let provider = optional(&parts[1], |it| bytes(ob, it)).ok_or("provider")?;
                let secret = if a.len() == 3 {
                    optional(&parts[2], |it| fixed::<32>(ob, it))
                        .ok_or("application secret")?
                        .map(Zeroizing::new)
                } else {
                    None
                };
                (owner, provider, secret)
            }
            rhtn_codec::cbor::Item::Bytes(_) => {
                (None, Some(bytes(ob, holder).ok_or("provider")?), None)
            }
            _ => (None, None, None),
        };
        Ok(Parsed {
            owner,
            recs,
            store,
            payload,
            held,
            snap,
            delegations,
            provider,
            application_secret,
        })
    }
}

/// **The identities this client knows, and the delegations its horizon
/// holds** (`wire-format.md` §§7.8, 8.2): what a node key is verified
/// under, a launched instance signing it with the key its operator
/// delegated rather than an identity key it does not hold.
pub(super) struct Delegated<'a> {
    pub(super) ids: &'a [Identity],
    pub(super) horizon: &'a crate::horizon::Horizon,
}

impl rhtn_crypto::verify::Lookup for Delegated<'_> {
    fn identity(&self, keyhash: &[u8]) -> Option<&Identity> {
        self.ids.iter().find(|i| i.keyhash == keyhash)
    }

    fn delegated_key(&self, keyhash: &[u8]) -> Option<[u8; 32]> {
        let k: Keyhash = keyhash.try_into().ok()?;
        self.horizon.delegation(&k).map(|d| d.key)
    }
}
