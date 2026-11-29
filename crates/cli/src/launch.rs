//! `node launch`, `node destroy`, `node offers`: **H1 from a desktop**
//! (`light-client-requirements.md` §10; `infra-client-requirements.md`
//! §8.3; OPS-020).  The composition and the provider adapters are
//! `rhtn-launch`'s, its HTTPS transport over the operating system's own
//! trust roots among them (`rhtn_launch::tls`); what this file adds is the
//! wait for the machine's address and for its surface, and the hand-off to
//! [`crate::enrol`],
//! which signs the run once the proof checks, exactly as a by-hand
//! enrolment does.
//!
//! **The credential comes from a file the operator names** and is never
//! printed: on a desktop the operator pastes it there from the provider's
//! console.  The kernel-held copy that the phone carries in its backup is
//! the client's; this instrument holds nothing between runs.

use crate::enrol;
use rhtn_crypto::SigningIdentity;
pub use rhtn_launch::tls::TlsTransport;
use rhtn_launch::{Image, Plan, Provider, Standing, Transport};
use std::time::{Duration, Instant};

/// How long a machine gets to come up with an address.
const ADDRESS_WAIT: Duration = Duration::from_secs(5 * 60);
/// How long the instance gets to install, pull the image and open its
/// surface.
const SURFACE_WAIT: Duration = Duration::from_secs(8 * 60);

/// What `node launch` was asked.
pub struct Ask {
    /// The provider's name, as `rhtn_launch::provider` knows it.
    pub provider: String,
    /// The credential the operator holds there.
    pub credential: String,
    /// Where, how big, which images.
    pub plan: Plan,
    /// The machine's name at the provider; one from the token otherwise.
    pub name: Option<String>,
    /// How many 48-hour credentials the run carries.
    pub credentials: usize,
}

/// **Launch, wait, enrol**: the machine created with the composed script,
/// polled for its address, its surface polled until it answers, then the
/// enrolment with the token this instrument minted.  Each step is a line;
/// a step that fails stops the rest and says what is left running.
pub fn launch(me: &SigningIdentity, ask: &Ask) -> Result<String, String> {
    let provider = rhtn_launch::provider(&ask.provider)
        .ok_or_else(|| format!("{} is not a provider this build drives", ask.provider))?;
    let t = TlsTransport::new()?;
    let random = rhtn_transport::tls::random_bytes::<32>();
    let token_hex = rhtn_launch::token_hex(&random);
    let token = enrol::hex32(&token_hex).ok_or("the token did not read back")?;
    let material = hex(&me.public.key_material());
    // **the operator's own way in** (`rhtn_crypto::ssh`): derived from the
    // seed this instrument was handed, so the machine takes a key that
    // comes back wherever the identity does
    let control = me.host_control_key();
    let script = rhtn_launch::user_data(
        &material,
        &token_hex,
        &ask.plan.image,
        rhtn_launch::QUIC_PORT,
        Some(&control.public_line),
        Some(&me.host_runner_key().restricted_line()),
    );
    let name = ask
        .name
        .clone()
        .unwrap_or_else(|| format!("rhtn-{}", &token_hex[..8]));
    let mut said = Vec::new();
    said.push(format!(
        "its ssh key will be {}; `rhtn keys ssh <identity> --private <file>` writes the private half",
        control.public_line
    ));
    let launched = provider.launch(&t, &ask.credential, &ask.plan, &name, &script)?;
    said.push(format!(
        "{} created machine {} in {} as {name}; waiting for its address",
        provider.name(),
        launched.id,
        ask.plan.region
    ));
    let ip = wait_for_address(provider.as_ref(), &t, &ask.credential, &launched.id)
        .ok_or_else(|| {
            format!(
                "{}\nno address within five minutes; machine {} is running at {} and can be destroyed with `node destroy`",
                said.join("\n"),
                launched.id,
                provider.name()
            )
        })?;
    // the surface is a socket on the machine, reached over its ssh
    let surface = ip.clone();
    said.push(format!(
        "address {ip}; waiting for the instance to install, pull the image and open its surface"
    ));
    let enrol_ask = enrol::Ask {
        at: surface.clone(),
        token: Some(token),
        credentials: ask.credentials,
        endpoint: Some(
            format!("{ip}:{}", rhtn_launch::QUIC_PORT)
                .parse()
                .map_err(|_| "the address did not parse")?,
        ),
        // **this instrument chose both, so the records it signs say
        // both** [author, 2026-11-06]: what the next operator can order
        // its own choice by is what these records carry
        // (`light-client-requirements.md` §6)
        place: Some((provider.asn(), Some(ask.plan.region.clone()))),
    };
    let started = Instant::now();
    let mut last = String::new();
    while started.elapsed() < SURFACE_WAIT {
        match enrol::enrol(me, &enrol_ask) {
            Ok(lines) => {
                said.push("its surface answers; enrolled:".into());
                said.push(lines);
                said.push(format!("`node renew <identity> {surface}` renews the run"));
                return Ok(said.join("\n"));
            }
            Err(e) => {
                // a machine still installing is not reached, or refuses a
                // key it has not been given yet, or has no node at its
                // socket; anything else is the enrolment's own refusal
                // and ends this
                if !crate::surface::not_yet(&e) {
                    return Err(format!("{}\n{e}", said.join("\n")));
                }
                // **what the machine says of its own first boot**
                // [author, 2026-11-28], where its ssh answers: a step
                // that failed for good ends the wait with what it said
                let boot = crate::surface::run(
                    &ip,
                    &control,
                    rhtn_launch::silence::BOOT_STATUS_COMMAND,
                    Duration::from_secs(20),
                )
                .ok()
                .and_then(|record| rhtn_launch::silence::boot(&record));
                if let Some(b) = boot.filter(rhtn_launch::silence::Boot::failed) {
                    return Err(format!(
                        "{}\n{}",
                        said.join("\n"),
                        rhtn_launch::silence::said_of_boot(&b, &ip, provider.name(), &launched.id)
                            .join("\n")
                    ));
                }
                last = e;
                std::thread::sleep(Duration::from_secs(10));
            }
        }
    }
    Err(format!(
        "{}\nthe surface did not answer within eight minutes ({last}); the machine is running: enrol it by hand with the token {token_hex}, or `node destroy` it",
        said.join("\n")
    ))
}

fn wait_for_address(
    provider: &dyn Provider,
    t: &dyn Transport,
    credential: &str,
    id: &str,
) -> Option<String> {
    let started = Instant::now();
    while started.elapsed() < ADDRESS_WAIT {
        std::thread::sleep(Duration::from_secs(5));
        if let Ok(Standing {
            active: true,
            ipv4: Some(ip),
            ..
        }) = provider.standing(t, credential, id)
        {
            return Some(ip);
        }
    }
    None
}

/// `node destroy`: the machine at the provider, by its id there.
pub fn destroy(provider: &str, credential: &str, id: &str) -> Result<String, String> {
    let p = rhtn_launch::provider(provider)
        .ok_or_else(|| format!("{provider} is not a provider this build drives"))?;
    let t = TlsTransport::new()?;
    p.destroy(&t, credential, id)?;
    Ok(format!("destroyed machine {id} at {}", p.name()))
}

/// `node offers`: the regions and sizes a provider offers, for choosing.
pub fn offers(provider: &str, credential: &str) -> Result<String, String> {
    let p = rhtn_launch::provider(provider)
        .ok_or_else(|| format!("{provider} is not a provider this build drives"))?;
    let t = TlsTransport::new()?;
    let mut out = vec![format!("{} regions:", p.name())];
    for r in p.regions(&t, credential)? {
        if r.available {
            out.push(format!("  {:<10} {}", r.slug, r.name));
        }
    }
    out.push("sizes, cheapest first:".into());
    let mut sizes = p.sizes(&t, credential)?;
    sizes.sort_by(|a, b| {
        a.monthly
            .partial_cmp(&b.monthly)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    for s in sizes.iter().take(12) {
        out.push(format!(
            "  {:<16} {:>5} MB  {} vcpu  ${:.2}/month",
            s.slug, s.memory_mb, s.vcpus, s.monthly
        ));
    }
    Ok(out.join("\n"))
}

/// A plan from the options, with the image where one was named.
pub fn plan(region: &str, size: &str, registry: Option<&str>, tag: Option<&str>) -> Plan {
    let mut p = Plan::new(region, size);
    p.image = Image {
        registry: registry
            .unwrap_or(rhtn_launch::REGISTRY_DEFAULT)
            .to_string(),
        tag: tag.unwrap_or(rhtn_launch::TAG_DEFAULT).to_string(),
    };
    p
}

/// The token a credential file holds: the operator's own, pasted at
/// `node credential` or written there by hand.
pub fn credential_from(path: &str) -> Result<String, String> {
    let s = std::fs::read_to_string(path).map_err(|e| format!("read {path}: {e}"))?;
    let t = s.trim();
    if t.is_empty() {
        return Err(format!("{path} is empty"));
    }
    Ok(t.to_string())
}

/// **`node credential`: the provider's token page, the steps there, and
/// the token pasted** (`light-client-requirements.md` §10).  No
/// application is registered with any provider and nothing of the
/// project's stands between the operator and the provider: the operator
/// makes a token of their own at the provider's console, scoped and
/// expiring as they choose, and pastes it.  The page is opened in the
/// person's browser and printed as well, the steps are printed beside it,
/// the token is read from `input`, tried at the provider, and written to
/// `out` readable by its owner alone.
pub fn credential(
    provider: &str,
    out: &str,
    input: &mut dyn std::io::BufRead,
) -> Result<String, String> {
    let p = rhtn_launch::provider(provider)
        .ok_or_else(|| format!("{provider} is not a provider this build drives"))?;
    let page = p.token_page();
    eprintln!("make a token at {}'s own page:\n  {page}", p.name());
    for (n, step) in p.token_walkthrough().iter().enumerate() {
        eprintln!("  {}. {step}", n + 1);
    }
    // the person's browser, where one answers; the URL above is the
    // fallback and the record either way
    let _ = std::process::Command::new("xdg-open")
        .arg(page)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn();
    eprint!("paste the token here: ");
    let mut line = String::new();
    input
        .read_line(&mut line)
        .map_err(|e| format!("read the token: {e}"))?;
    let token = line.trim();
    if token.is_empty() {
        return Err("no token was pasted".into());
    }
    let t = TlsTransport::new()?;
    let regions = p.regions(&t, token)?;
    write_private(out, token)?;
    Ok(format!(
        "the token answers at {}: {} regions offered; kept in {out}",
        p.name(),
        regions.len()
    ))
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// Write a credential document readable by its owner alone, as `keys mint`
/// writes an identity: a bearer token is a key.
fn write_private(path: &str, text: &str) -> Result<(), String> {
    #[cfg(unix)]
    {
        use std::io::Write as _;
        use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(path)
            .map_err(|e| format!("write {path}: {e}"))?;
        f.write_all(text.as_bytes())
            .map_err(|e| format!("write {path}: {e}"))?;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))
            .map_err(|e| format!("write {path}: {e}"))?;
        Ok(())
    }
    #[cfg(not(unix))]
    {
        std::fs::write(path, text).map_err(|e| format!("write {path}: {e}"))
    }
}
