//! **The operator's side of a node's administration surface**
//! (`rhtn_daemon::administration`): fetch the transport key an instance
//! minted, check the proof that it is that instance's, sign a run over it,
//! and hand back the run and the two records §4.4 says an instance cannot
//! sign for itself.
//!
//! **This is the provisioning page's work, as an instrument.** In a product
//! it is the light client that does this — `infra-client-requirements.md`
//! §8.3 has the client ship the provisioning pages, because they must work
//! before any node exists — and the page is not written yet. What is here
//! drives the same surface over the same routes, so a node can be stood up
//! and signed on a development machine.
//!
//! **It is the one thing in this binary that changes a state.** Everything
//! else `rhtn` does is read-only by §9.2's class; this crosses no protocol
//! request at all, being out-of-band administration (§8.2), and what it
//! hands over carries the operator's own signature.

use crate::surface::{self, At};
use rhtn_crypto::SigningIdentity;
use rhtn_crypto::delegation::issue_run;
use rhtn_node::resolution::{NetworkPoint, anchor_entry, endpoint_record};
use std::net::SocketAddr;
use std::time::Duration;

/// How long one exchange with the surface may take.
const TIMEOUT: Duration = Duration::from_secs(15);

/// What `enrol` was asked to do.
pub struct Ask {
    /// Where the surface is: its socket's path on this machine, or the
    /// machine it is on ([`crate::surface::at`]).
    pub at: String,
    /// The token the configuration carried, 32 bytes of hex: what an
    /// enrolment checks the fetch's proof under. A renewal needs none.
    pub token: Option<[u8; 32]>,
    /// How many credentials the run carries. Each is 48 hours
    /// (`wire-format.md` §8.2), so the default is a fortnight.
    pub credentials: usize,
    /// The address to name in an endpoint record, where one is wanted.
    pub endpoint: Option<SocketAddr>,
    /// **Where the machine is, where the caller knows it** [author,
    /// 2026-11-06]: the provider's autonomous system and that provider's
    /// own name for the place, which ride in both records signed below so
    /// a horizon can be ordered by the pair later (design §3.4,
    /// `light-client-requirements.md` §6). `node launch` fills it, having
    /// chosen both; a hand-enrolled machine was told neither.
    pub place: Option<(u64, Option<String>)>,
}

/// **Renew a run before it lapses** (`infra-client-requirements.md` §7):
/// the instance says where its run ends, and the next run opens exactly
/// there, contiguous as §8.2 requires. **Only over a transport key this
/// identity has already signed for** [author, 2026-11-28]: the instance
/// shows the last credential of its run, and the next run is signed over
/// the key that credential delegates, from where it ends, once this
/// identity's own signature on it has checked. So a renewal needs no
/// token, and a key that is not this instance's gets no signature of
/// this operator's.
///
/// **And the anchor entry is re-signed where the subtree has moved under
/// it** [author, 2026-10-26]. §4.4 has the entry re-signed "when the
/// subtree size does [change]", and the size is the instance's own count
/// rather than a number its operator could know ([`Seen::subtree`]): so
/// the renewal, which is the visit an operator already makes, compares
/// the count against what the entry claims and signs a new one at the
/// next counter over the addresses the old one named. The endpoint record
/// is not touched — an address change is the operator's to state, and
/// nothing here knows one happened.
pub fn renew(me: &SigningIdentity, ask: &Ask) -> Result<String, String> {
    let to = Reached::of(me, ask)?;
    let mut out = String::new();
    let (seen, _) = fetched(&to)?;
    let Some(shown) = &seen.credential else {
        return Err(format!(
            "the instance at {} holds no run to renew: `node enrol` signs its first",
            ask.at
        ));
    };
    // **this identity's own signature, over the key it is offered**: a
    // credential anybody could have copied still names only the key its
    // holder has, so a run signed over that key is worth nothing to
    // anybody else
    let held = rhtn_crypto::verify::delegation(std::slice::from_ref(&me.public), shown)
        .ok()
        .filter(|d| d.keyhash == me.public.keyhash && d.key == seen.key)
        .ok_or_else(|| {
            format!(
                "**nothing was signed**: what answered at {} shows no credential of this \
                 identity's over the key it offers",
                to.at
            )
        })?;
    out.push_str(&format!(
        "transport key {}, already signed for; the run ends at {} and the next opens there\n",
        hex(&seen.key),
        held.not_after
    ));
    let run = issue_run(me, &seen.key, held.not_after, ask.credentials);
    for (i, d) in run.iter().enumerate() {
        let said = push(&to, "/node/run", d)?;
        out.push_str(&format!("credential {} of {}: {said}\n", i + 1, run.len()));
    }
    out.push_str(&reanchored(me, &to, ask, &seen)?);
    Ok(out)
}

/// The anchor entry, re-signed where the instance's count differs from
/// what its entry claims; a line saying so either way.
fn reanchored(
    me: &SigningIdentity,
    to: &Reached,
    ask: &Ask,
    seen: &Seen,
) -> Result<String, String> {
    let Some((claims, seqno, points)) = &seen.anchor else {
        return Ok("no anchor entry is signed here: `node enrol` signs the first\n".into());
    };
    if *claims == seen.subtree {
        return Ok(format!(
            "anchor entry: it claims a subtree of {claims} and counts {}, so it stands\n",
            seen.subtree
        ));
    }
    // the addresses the standing entry names, so a re-signing moves the
    // size and nothing else; where it named none, the one in hand
    let points: Vec<NetworkPoint> = if points.is_empty() {
        vec![point_of(
            ask.endpoint.unwrap_or(to.serves),
            ask.place.as_ref(),
        )]
    } else {
        points.clone()
    };
    // **and the place, where the operator states one** [author,
    // 2026-11-06]: *"I see no reason it shouldn't, seems like it would aid
    // in error correction and upgradability for the entry to accept new
    // fields after upgrade."*  A node launched before the pair existed, or
    // placed wrongly, is corrected at the visit its operator already
    // makes. **The addresses are not changed here** — a different address
    // is its own act (`infra-client-requirements.md` §4.4) — and a zone
    // beside the same address is not one. Stated replaces carried, so a
    // wrong ASN can be corrected rather than only filled in.
    let points: Vec<NetworkPoint> = match &ask.place {
        Some(place) => points.into_iter().map(|p| placed(p, place)).collect(),
        None => points,
    };
    // **the same series, or it supersedes nothing**: a sequence number
    // orders two entries only within one series (`wire-format.md` §2.3)
    let next = seqno
        .counter
        .checked_add(1)
        .ok_or("the entry's counter is at its last")?;
    let entry = anchor_entry(
        me,
        &points,
        seen.subtree,
        rhtn_archive::tx::Seqno {
            series: seqno.series,
            counter: next,
        },
    );
    let said = push(to, "/node/anchor-entry", &entry)?;
    Ok(format!(
        "anchor entry re-signed at seqno {next}: a subtree of {} where it claimed {claims}: \
         {said}\n",
        seen.subtree
    ))
}

/// What the fetch said.
struct Seen {
    key: [u8; 32],
    /// The last credential of the run it holds, as it showed it.
    credential: Option<Vec<u8>>,
    /// The subtree this instance counts beneath itself now (§4.4).
    subtree: u64,
    /// What its anchor entry claims, the sequence number it carries and
    /// the points it names, where one is signed.
    anchor: Option<(u64, rhtn_archive::tx::Seqno, Vec<NetworkPoint>)>,
}

/// The fetch with its proof checked under `token`, which an enrolment
/// does first: nothing has been signed for this instance yet, so the
/// token its configuration carried is all that says the key is its own.
fn checked(to: &Reached, token: &[u8; 32], out: &mut String) -> Result<Seen, String> {
    let (seen, (nonce, shown)) = fetched(to)?;
    let addr = &to.at;
    let key_hex = hex(&seen.key);
    let want = hex(&rhtn_daemon::administration::proof(
        token, &nonce, &seen.key,
    ));
    if want != shown {
        return Err(format!(
            "**the proof did not check**: something answered at {addr} that does not hold the \
             token this configuration carried, so the key it offered is not this instance's. \
             Nothing was signed.\n  offered {key_hex}\n  proof   {shown}\n  expected {want}"
        ));
    }
    out.push_str(&format!("transport key {key_hex}, proof checks\n"));
    Ok(seen)
}

/// The fetch: what the instance said, and the nonce it was asked under
/// with the proof it showed.
fn fetched(to: &Reached) -> Result<(Seen, ([u8; 16], String)), String> {
    let nonce: [u8; 16] = rhtn_transport::tls::random_bytes::<16>();
    let (code, got) = to.ask("GET", &format!("/node?nonce={}", hex(&nonce)), b"")?;
    if code != 200 {
        return Err(format!("the surface refused the fetch:\n{got}"));
    }
    let key_hex = field(&got, "transport").ok_or("the answer carries no transport key")?;
    let shown = field(&got, "proof").ok_or("the answer carries no proof")?;
    let key: [u8; 32] = unhex(&key_hex)
        .and_then(|b| b.try_into().ok())
        .ok_or("the transport key is not 32 bytes of hex")?;
    let credential = field(&got, "credential").and_then(|h| unhex(&h));
    let subtree = field(&got, "subtree")
        .and_then(|s| s.parse::<u64>().ok())
        .unwrap_or(0);
    let anchor = match (
        field(&got, "anchor-claims").and_then(|s| s.parse::<u64>().ok()),
        field(&got, "anchor-seqno").and_then(|s| s.parse::<u32>().ok()),
    ) {
        (Some(claims), Some(counter)) => {
            let points: Vec<NetworkPoint> = field(&got, "anchor-points")
                .unwrap_or_default()
                .split(',')
                .filter(|p| !p.is_empty())
                .filter_map(unhex)
                .filter_map(|b| NetworkPoint::decode_bytes(&b).ok())
                .collect();
            // **the same series, or it supersedes nothing**: a sequence
            // number orders two entries only within one series
            // (`wire-format.md` §2.3), so a re-signing stays in the one
            // the standing entry carries
            let series = field(&got, "anchor-series")
                .and_then(|s| s.parse::<u32>().ok())
                .unwrap_or(0);
            Some((claims, rhtn_archive::tx::Seqno { series, counter }, points))
        }
        _ => None,
    };
    Ok((
        Seen {
            key,
            credential,
            subtree,
            anchor,
        },
        (nonce, shown),
    ))
}

/// Run the exchange, and say what happened at each step.
pub fn enrol(me: &SigningIdentity, ask: &Ask) -> Result<String, String> {
    let to = Reached::of(me, ask)?;
    let mut out = String::new();

    // **the fetch, and the proof over it.** A nonce of this caller's
    // choosing is what makes the answer unreplayable, and the token it is
    // checked under is what makes the key this instance's rather than
    // whatever answered (`rhtn_daemon::administration`).
    let token = ask
        .token
        .ok_or("an enrolment names --token, the one the instance's configuration carried")?;
    let seen = checked(&to, &token, &mut out)?;

    // **the records first and the run last**: taking the run is what ends
    // the instance's wait, and the node then reads the two records from the
    // paths its configuration names (§4.4)
    if let Some(ep) = ask.endpoint {
        let point = point_of(ep, ask.place.as_ref());
        let record = endpoint_record(me, std::slice::from_ref(&point), seqno(1));
        let said = push(&to, "/node/endpoint-record", &record)?;
        out.push_str(&format!("endpoint record naming {ep}: {said}\n"));
    }
    // **the anchor entry is always signed at enrolment** [author,
    // 2026-10-25], with the subtree a fresh instance has beneath it
    {
        let size = rhtn_node::resolution::FRESH_SUBTREE;
        let point = point_of(ask.endpoint.unwrap_or(to.serves), ask.place.as_ref());
        let entry = anchor_entry(me, std::slice::from_ref(&point), size, seqno(1));
        let said = push(&to, "/node/anchor-entry", &entry)?;
        out.push_str(&format!(
            "anchor entry, a subtree of {size} beneath it: {said}\n"
        ));
    }
    let run = issue_run(me, &seen.key, now(), ask.credentials);
    for (i, d) in run.iter().enumerate() {
        let said = push(&to, "/node/run", d)?;
        out.push_str(&format!("credential {} of {}: {said}\n", i + 1, run.len()));
    }
    out.push_str("\nthe node is enrolled\n");
    Ok(out)
}

/// **A surface, and what reaching it takes**: where it is, the key a
/// machine is reached with, and the address the node on it serves at,
/// which an anchor entry names where the operator named no other.
struct Reached {
    at: At,
    key: rhtn_crypto::ssh::HostControlKey,
    serves: SocketAddr,
}

impl Reached {
    fn of(me: &SigningIdentity, ask: &Ask) -> Result<Reached, String> {
        let at = surface::at(&ask.at)?;
        // the node's own port on the machine named, or on this one
        let ip = match &at {
            At::Machine(m) => m.parse().unwrap_or(std::net::IpAddr::from([127, 0, 0, 1])),
            At::Socket(_) => std::net::IpAddr::from([127, 0, 0, 1]),
        };
        Ok(Reached {
            at,
            key: me.host_control_key(),
            serves: SocketAddr::new(ip, rhtn_launch::QUIC_PORT),
        })
    }

    fn ask(&self, method: &str, path: &str, body: &[u8]) -> Result<(u16, String), String> {
        surface::exchange(&self.at, Some(&self.key), method, path, body, TIMEOUT)
    }
}

/// One PUT, and the first line of what came back.
fn push(to: &Reached, path: &str, body_bytes: &[u8]) -> Result<String, String> {
    let (code, text) = to.ask("PUT", path, body_bytes)?;
    let said = text.lines().next().unwrap_or("").to_string();
    if code != 200 {
        return Err(format!("{path}: {code} {said}"));
    }
    Ok(said)
}

/// The same point, in the place stated: the ASN, and the zone beside it
/// where one was given (`wire-format.md` §4.4). Stated replaces carried.
fn placed(p: NetworkPoint, place: &(u64, Option<String>)) -> NetworkPoint {
    let (asn, zone) = place;
    let p = NetworkPoint { zone: None, ..p }.with_asn(*asn);
    match zone {
        Some(z) => p.with_zone(z.clone()),
        None => p,
    }
}

fn point_of(a: SocketAddr, place: Option<&(u64, Option<String>)>) -> NetworkPoint {
    let bare = match a.ip() {
        std::net::IpAddr::V4(v4) => NetworkPoint::new(v4.octets(), Some(u64::from(a.port()))),
        // a v6 instance is a case this instrument does not carry: the point
        // encoding is the node's and this is a bench tool, said rather than
        // guessed at
        std::net::IpAddr::V6(_) => NetworkPoint::new([127, 0, 0, 1], Some(u64::from(a.port()))),
    };
    // the zone rides beside the ASN and never without it (§4.4)
    match place {
        Some((asn, Some(zone))) => bare.with_asn(*asn).with_zone(zone.clone()),
        Some((asn, None)) => bare.with_asn(*asn),
        None => bare,
    }
}

fn seqno(counter: u32) -> rhtn_archive::tx::Seqno {
    rhtn_archive::tx::Seqno { series: 0, counter }
}

fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// One `name value` line of an answer's body.
fn field(response: &str, name: &str) -> Option<String> {
    response
        .lines()
        .find_map(|l| l.strip_prefix(&format!("{name} ")))
        .map(|v| v.trim().to_string())
}

/// The token or any other fixed-width hex an argument carries.
pub fn hex32(s: &str) -> Option<[u8; 32]> {
    unhex(s)?.try_into().ok()
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn unhex(s: &str) -> Option<Vec<u8>> {
    if !s.len().is_multiple_of(2) || s.is_empty() {
        return None;
    }
    (0..s.len() / 2)
        .map(|i| u8::from_str_radix(&s[i * 2..i * 2 + 2], 16).ok())
        .collect()
}
