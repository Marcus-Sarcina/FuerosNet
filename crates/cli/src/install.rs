//! **Install a package on a node from outside it**, over the one channel
//! an operator reaches their instance on (`rhtn_daemon::administration`,
//! `infra-client-requirements.md` §9.4).
//!
//! **This is the light client's work, as an instrument.** In a product the
//! operator's app makes this act: it holds the signing seed the restricted
//! ssh key is derived from, and §8.3 gives the client the provisioning
//! surface. What is here drives the same routes with the same proof, so an
//! install can be made and watched from a development machine — and so the
//! two are the same procedure rather than two stories.
//!
//! **Nothing here signs anything.** An install is not a protocol act: it
//! writes a hosting entry, relays the package's manifest, and asks the
//! node to ask its own host to start an image. The one piece of key
//! material it touches is the restricted ssh key, derived from the
//! operator's seed and bound by the host's `authorized_keys` to
//! `rhtn-package-runner` and nothing else (`rhtn_crypto::ssh`).

use rhtn_crypto::SigningIdentity;
use std::path::PathBuf;
use std::time::Duration;

/// **How long an install may take.** The node asks its host to pull an
/// image, which is minutes where it is anything; the surface's own bound
/// is `rhtn_daemon::administration::PACKAGE_TIMEOUT`, and this is that
/// with room for the exchange around it.
const SLOW: Duration = Duration::from_secs(320);

/// How long everything else may take.
const QUICK: Duration = Duration::from_secs(15);

/// What an install was asked for.
#[derive(Default)]
pub struct Ask {
    /// Where the surface is: its socket's path on this machine, or the
    /// machine it is on, reached over its ssh ([`crate::surface::at`]).
    pub at: String,
    /// The operator's identity file, which the restricted key is derived
    /// from, and the key a machine is reached with.
    pub identity: Option<PathBuf>,
    /// The resource the package is hosted as. `rhtn keys mint` makes one.
    pub resource: Option<String>,
    /// Who owns it: whose horizon §11's membership gate is evaluated
    /// against. The node's own operator, ordinarily.
    pub owner: Option<String>,
    /// The authority it is reached under, as its `host` header.
    pub authority: Option<String>,
    /// The image the host pulls.
    pub image: Option<String>,
    /// Where it listens on the node's loopback.
    pub port: Option<u16>,
    /// The package's own manifest, which is relayed rather than composed
    /// here (`infra-client-requirements.md` §9.1).
    pub manifest: Option<PathBuf>,
    /// What a person reads in an offering: the package's name; and on an
    /// install, the name its members see it by, the offering's where none
    /// is given.
    pub name: Option<String>,
    /// How many lines of a package's output to read.
    pub lines: Option<usize>,
    /// **A package offering, as a link or a code**
    /// (`rhtn_client::offering`): where one is given it fills the image,
    /// the authority, the port and the manifest, and what it cannot say
    /// is still named here — the resource, its owner, and which instance.
    pub offering: Option<String>,
    /// The roles a grant carries, comma-separated, as the package
    /// declared them.
    pub roles: Option<String>,
    /// Who a grant reaches: a clause of the vocabulary, or `everyone`.
    pub of: Option<String>,
    /// That clause's parameter, where it takes one.
    pub with: Option<String>,
    /// When a grant lapses, in seconds since the epoch.
    pub until: Option<String>,
    /// Which grant a narrowing or a withdrawal names: the number
    /// `node grants` lists it under.
    pub grant: Option<usize>,
    /// How a package is related to another instance: `patron`,
    /// `subordinate` or `kin`.
    pub relation: Option<String>,
    /// The kin group's name, for kin.
    pub group: Option<String>,
    /// The other instance, by its resource keyhash.
    pub instance: Option<String>,
    /// Where another node hosts it: that node's federation listener.
    pub address: Option<String>,
    /// The raw public key that listener presents.
    pub presents: Option<String>,
}

/// Install the package `ask` describes, and say what the node and its
/// host answered.
pub fn install(ask: &Ask) -> Result<String, String> {
    let key = runner_key(ask)?;
    // **an offering fills what a distributor can say and nothing else**:
    // an option given here wins over it, which is the operator overriding
    // a suggestion, and the three things a link cannot carry are still
    // wanted on the command line
    let offered = match &ask.offering {
        None => None,
        Some(text) => Some(rhtn_client::offering::parse(text).map_err(|r| r.say())?),
    };
    if let Some(o) = &offered {
        // **what they are admitting, before the act**: §9.1's supply
        // chain is trusting the package author's judgment about access,
        // so the declaration is read out rather than relayed unseen
        eprintln!("offering  {}", o.name);
        for line in o.manifest.lines() {
            eprintln!("manifest  {line}");
        }
    }
    let or =
        |mine: &Option<String>, theirs: Option<&String>, name: &str| -> Result<String, String> {
            mine.clone()
                .or_else(|| theirs.cloned())
                .ok_or_else(|| format!("`node install` names --{name}, and no offering carried it"))
        };
    let manifest = match (&ask.manifest, &offered) {
        (Some(p), _) => std::fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display()))?,
        (None, Some(o)) => o.manifest.clone(),
        (None, None) => {
            return Err(
                "`node install` names --manifest <file> or --offering <link>, either of \
                        which carries the package's own declaration"
                    .into(),
            );
        }
    };
    let port = ask
        .port
        .or_else(|| offered.as_ref().and_then(|o| o.port))
        .ok_or("`node install` names --port, and no offering carried one")?;
    // **the name members see it by** [author, 2026-11-26]: the operator's,
    // else the offering's, else none and the authority shows
    let name = ask
        .name
        .clone()
        .or_else(|| offered.as_ref().map(|o| o.name.clone()))
        .unwrap_or_default();
    let body = form(&[
        ("name", &name),
        (
            "resource",
            &ask.resource
                .clone()
                .ok_or("`node install` names --resource; `rhtn keys mint` makes one")?,
        ),
        (
            "owner",
            &ask.owner
                .clone()
                .ok_or("`node install` names --owner, which is yours and not an offering's")?,
        ),
        (
            "authority",
            &or(
                &ask.authority,
                offered.as_ref().map(|o| &o.authority),
                "authority",
            )?,
        ),
        (
            "image",
            &or(&ask.image, offered.as_ref().map(|o| &o.image), "image")?,
        ),
        ("port", &port.to_string()),
        ("manifest", &manifest),
        ("key", &key),
    ]);
    act(ask, "/node/package/install", &body, SLOW)
}

/// **What this instance declares it can be asked for**
/// (`rhtn_daemon::acts`), which is what a client draws its own screens
/// from — printed here so the two can be compared.
pub fn acts(ask: &Ask) -> Result<String, String> {
    reach(ask, "GET", "/node/acts", b"", QUICK)
}

/// **Compose a package offering**, which is what a distributor publishes
/// as a link or a code (`rhtn_client::offering`).
///
/// It is here so the format has one definition: what this project offers
/// for its own test application and what a client reads cannot drift
/// apart, because both are that module.
pub fn offer(ask: &Ask) -> Result<String, String> {
    let manifest = match &ask.manifest {
        None => return Err("`node offer` names --manifest <file>".into()),
        Some(p) => std::fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display()))?,
    };
    let o = rhtn_client::offering::Offering {
        name: ask
            .name
            .clone()
            .ok_or("`node offer` names --name, which is what a person reads")?,
        image: ask.image.clone().ok_or("`node offer` names --image")?,
        authority: ask
            .authority
            .clone()
            .ok_or("`node offer` names --authority")?,
        port: ask.port,
        manifest,
    };
    let link = rhtn_client::offering::compose(&o);
    // **read back before it is printed**: a link this composes is a link
    // a client takes, or it is not printed at all
    rhtn_client::offering::parse(&link)
        .map_err(|r| format!("composed and not readable: {}", r.say()))?;
    Ok(format!("{link}\n"))
}

/// Remove one.
pub fn remove(ask: &Ask) -> Result<String, String> {
    let key = runner_key(ask)?;
    let resource = ask
        .resource
        .clone()
        .ok_or("`node remove` names --resource")?;
    let body = form(&[("resource", &resource), ("key", &key)]);
    act(ask, "/node/package/remove", &body, SLOW)
}

/// **Grant a role on a resource** (`infra-client-requirements.md` §10.4):
/// the node's own table, written by its operator, so nobody reaches a
/// package until this is made. `everyone` is the absence of a clause,
/// which is every member of the owner's horizon and nothing further.
pub fn grant(ask: &Ask) -> Result<String, String> {
    let resource = ask
        .resource
        .clone()
        .ok_or("`node grant` names --resource")?;
    let roles = ask
        .roles
        .clone()
        .ok_or("`node grant` names --roles, as the package declared them")?;
    let none = String::new();
    let body = form(&[
        ("resource", &resource),
        ("roles", &roles),
        ("of", ask.of.as_ref().unwrap_or(&"everyone".to_string())),
        ("with", ask.with.as_ref().unwrap_or(&none)),
        ("until", ask.until.as_ref().unwrap_or(&none)),
    ]);
    act(ask, "/node/grant", &body, QUICK)
}

/// **Take a grant the package offers**, by its name: offered by the
/// package, taken by the operator (§10.4).
pub fn template(ask: &Ask) -> Result<String, String> {
    let resource = ask
        .resource
        .clone()
        .ok_or("`node grant-template` names --resource")?;
    let name = ask
        .name
        .clone()
        .ok_or("`node grant-template` names --name, the grant the package offers")?;
    let body = form(&[("resource", &resource), ("name", &name)]);
    act(ask, "/node/grant/template", &body, QUICK)
}

/// **The grants in force on a resource, numbered** as a narrowing and a
/// withdrawal name them. The numbers are positions and move when a grant
/// before one is withdrawn, so a list is read again before the next act.
pub fn grants(ask: &Ask) -> Result<String, String> {
    let resource = ask
        .resource
        .as_ref()
        .ok_or("`node grants` names --resource")?;
    let path = format!("/node/resource/{resource}/grants");
    reach(ask, "GET", &path, b"", QUICK)
}

/// **Narrow a grant by one clause**, the conjunction
/// (`infra-client-requirements.md` §10.3).
pub fn narrow(ask: &Ask) -> Result<String, String> {
    let resource = ask
        .resource
        .clone()
        .ok_or("`node grant-narrow` names --resource")?;
    let at = ask
        .grant
        .ok_or("`node grant-narrow` names --grant, the number `node grants` lists it under")?;
    let of = ask
        .of
        .clone()
        .ok_or("`node grant-narrow` names --of, the clause it adds")?;
    let none = String::new();
    let grant = grant_words(ask, &resource, at)?;
    let body = form(&[
        ("resource", &resource),
        ("grant", &grant),
        ("of", &of),
        ("with", ask.with.as_ref().unwrap_or(&none)),
    ]);
    act(ask, "/node/grant/narrow", &body, QUICK)
}

/// **Set or withdraw one federation relationship** of a package the node
/// installed (`infra-client-requirements.md` §9.2): written into the
/// package's hosting entry and re-read, so the instance is told at once.
pub fn relate(ask: &Ask, adding: bool) -> Result<String, String> {
    let verb = if adding { "relate" } else { "unrelate" };
    let resource = ask
        .resource
        .clone()
        .ok_or(format!("`node {verb}` names --resource"))?;
    let relation = ask.relation.clone().ok_or(format!(
        "`node {verb}` names --relation: patron, subordinate or kin"
    ))?;
    let instance = ask.instance.clone().ok_or(format!(
        "`node {verb}` names --instance, the other resource's keyhash"
    ))?;
    let mut fields = vec![
        ("resource", resource),
        ("relation", relation),
        ("instance", instance),
        ("group", ask.group.clone().unwrap_or_default()),
    ];
    if adding {
        fields.push(("address", ask.address.clone().unwrap_or_default()));
        fields.push(("presents", ask.presents.clone().unwrap_or_default()));
    } else if ask.address.is_some() || ask.presents.is_some() {
        return Err("`node unrelate` names the relationship, not where it is".into());
    }
    let pairs: Vec<(&str, &String)> = fields.iter().map(|(k, v)| (*k, v)).collect();
    act(ask, &format!("/node/package/{verb}"), &form(&pairs), QUICK)
}

/// **Withdraw a grant**, which ends the hosted sessions its rows carried
/// (`infra-client-requirements.md` §10.5).
pub fn drop_grant(ask: &Ask) -> Result<String, String> {
    let resource = ask
        .resource
        .clone()
        .ok_or("`node grant-drop` names --resource")?;
    let at = ask
        .grant
        .ok_or("`node grant-drop` names --grant, the number `node grants` lists it under")?;
    let grant = grant_words(ask, &resource, at)?;
    let body = form(&[("resource", &resource), ("grant", &grant)]);
    act(ask, "/node/grant/drop", &body, QUICK)
}

/// **What the grant `node grants` lists under `n` says**, which is what
/// an act names it by [author, 2026-11-28]: a number is this
/// instrument's convenience, read off a listing made now, and what
/// reaches the node is the grant's own words, so a list that moved since
/// names nothing rather than another grant.
fn grant_words(ask: &Ask, resource: &str, n: impl std::fmt::Display) -> Result<String, String> {
    let listed = reach(
        ask,
        "GET",
        &format!("/node/resource/{resource}/grants"),
        b"",
        QUICK,
    )?;
    listed
        .lines()
        .find_map(|l| l.strip_prefix(&format!("grant {n} ")))
        .map(str::to_string)
        .ok_or_else(|| format!("`node grants` lists no grant {n}"))
}

/// **What the instance itself wrote** through its host's log binding
/// (`infra-client-requirements.md` §9.3), and what the host refused it:
/// the node's own file, the last 64 KiB of it, which needs no key. Not
/// `node logs`, which is the container's process output as its engine
/// kept it.
pub fn log(ask: &Ask) -> Result<String, String> {
    let resource = ask.resource.as_ref().ok_or("`node log` names --resource")?;
    let path = format!("/node/resource/{resource}/log");
    reach(ask, "GET", &path, b"", QUICK)
}

/// What the node's record says it installed, which needs no key.
pub fn packages(ask: &Ask) -> Result<String, String> {
    reach(ask, "GET", "/node/packages", b"", QUICK)
}

/// What the host says is running, or what one package wrote: the runner's
/// own `list` and `logs`, which need the key.
pub fn running(ask: &Ask, logs: bool) -> Result<String, String> {
    let key = runner_key(ask)?;
    let (path, body) = if logs {
        let resource = ask.resource.clone().ok_or("`node logs` names --resource")?;
        let lines = ask.lines.unwrap_or(40).to_string();
        (
            "/node/package/logs",
            form(&[("resource", &resource), ("lines", &lines), ("key", &key)]),
        )
    } else {
        ("/node/package/running", form(&[("key", &key)]))
    };
    act(ask, path, &body, QUICK)
}

/// One act on the surface, reported whole, since what the host said is
/// the half an operator came to read.
fn act(ask: &Ask, path: &str, body: &[u8], budget: Duration) -> Result<String, String> {
    reach(ask, "POST", path, body, budget)
}

/// **One exchange with the surface `ask` names**: its socket on this
/// machine, or through the ssh of the machine it is on, opened with the
/// key the operator's identity derives. The body, or the status and the
/// body where it was a refusal: an act that did not happen is read for
/// why, so the whole of what the node said is carried.
fn reach(
    ask: &Ask,
    method: &str,
    path: &str,
    body: &[u8],
    budget: Duration,
) -> Result<String, String> {
    let at = crate::surface::at(&ask.at)?;
    let key = match (&at, &ask.identity) {
        (crate::surface::At::Machine(_), Some(_)) => Some(identity(ask)?.host_control_key()),
        _ => None,
    };
    let (code, text) = crate::surface::exchange(&at, key.as_ref(), method, path, body, budget)?;
    if code == 200 {
        Ok(text)
    } else {
        Err(format!("{code}\n{text}"))
    }
}

/// **The restricted key, derived rather than stored**
/// (`rhtn_crypto::ssh::host_runner_key`): the private half, which is what
/// opens the one session the host's `authorized_keys` binds to the
/// runner.
///
/// It is read out of the operator's identity file for this act and is in
/// no file of its own.
fn runner_key(ask: &Ask) -> Result<zeroize::Zeroizing<String>, String> {
    Ok(identity(ask)?.host_runner_key().private_key)
}

/// The operator's identity, read from the file the act names.
fn identity(ask: &Ask) -> Result<SigningIdentity, String> {
    let path = ask
        .identity
        .as_ref()
        .ok_or("this act names --identity <file>, which the restricted ssh key is derived from")?;
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    if bytes.len() != crate::keys::IDENTITY_BYTES {
        return Err(format!(
            "{} is {} bytes, not {}",
            path.display(),
            bytes.len(),
            crate::keys::IDENTITY_BYTES
        ));
    }
    let (ed, pq): ([u8; 32], [u8; 32]) = (
        bytes[..32].try_into().unwrap(),
        bytes[32..].try_into().unwrap(),
    );
    Ok(SigningIdentity::from_seeds(&ed, &pq))
}

/// `application/x-www-form-urlencoded`, as the surface reads it.
fn form(fields: &[(&str, &String)]) -> Vec<u8> {
    fields
        .iter()
        .map(|(k, v)| format!("{k}={}", escape(v)))
        .collect::<Vec<_>>()
        .join("&")
        .into_bytes()
}

fn escape(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                (b as char).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}
