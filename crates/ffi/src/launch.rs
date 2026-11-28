//! **The launch across the boundary** (`light-client-requirements.md` §10;
//! `rhtn-launch`): the composition and the provider adapters are the
//! crate's, the HTTP exchange is the shell's — a phone has the system's
//! trust roots and its own connection class, and the kernel ships no
//! bundle by design — so the shell hands in a [`ProviderTransport`] and
//! gets back values to draw.  No credential is held here: the shell reads
//! and writes the kernel's provider credentials through
//! [`crate::client::Participant::provider_credentials`].

use crate::types::Refused;
use std::sync::Arc;

/// One HTTP exchange's outcome, as the shell made it.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct Exchange {
    /// The status, or 0 where the request did not complete.
    pub status: u16,
    /// The body's text, or the failure's words where `status` is 0.
    pub body: String,
}

/// One header to send.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct Header {
    /// The header's name.
    pub name: String,
    /// Its value.
    pub value: String,
}

/// The shell's HTTP client, as the crate drives it.
#[uniffi::export(with_foreign)]
pub trait ProviderTransport: Send + Sync {
    /// Make the request and answer with its status and body; a request
    /// that did not complete answers status 0 and the failure's words.
    fn exchange(
        &self,
        method: String,
        url: String,
        headers: Vec<Header>,
        body: Option<String>,
    ) -> Exchange;
}

struct Over(Arc<dyn ProviderTransport>);

impl rhtn_launch::Transport for Over {
    fn exchange(
        &self,
        method: &str,
        url: &str,
        headers: &[(&str, &str)],
        body: Option<&str>,
    ) -> Result<(u16, String), String> {
        let hs = headers
            .iter()
            .map(|(n, v)| Header {
                name: (*n).to_string(),
                value: (*v).to_string(),
            })
            .collect();
        let e = self.0.exchange(
            method.to_string(),
            url.to_string(),
            hs,
            body.map(String::from),
        );
        if e.status == 0 {
            return Err(e.body);
        }
        Ok((e.status, e.body))
    }
}

/// A region the provider offers.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct LaunchRegion {
    /// Its slug, as a plan names it.
    pub slug: String,
    /// Its name, for a person.
    pub name: String,
    /// Whether it takes new machines now.
    pub available: bool,
}

/// A size the provider offers.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct LaunchSize {
    /// Its slug, as a plan names it.
    pub slug: String,
    /// Memory, in megabytes.
    pub memory_mb: u64,
    /// Virtual processors.
    pub vcpus: u64,
    /// The provider's monthly price, in its currency.
    pub monthly: f64,
    /// The regions it is offered in.
    pub regions: Vec<String>,
}

/// Where a machine stands.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct LaunchStanding {
    /// The provider's status word.
    pub status: String,
    /// The public IPv4, once assigned.
    pub ipv4: Option<String>,
    /// Whether the provider says it is running.
    pub active: bool,
}

/// The providers this build drives, by the names credentials are filed
/// under.
#[uniffi::export]
pub fn launch_providers() -> Vec<String> {
    rhtn_launch::provider_names()
        .into_iter()
        .map(String::from)
        .collect()
}

/// A provider's display name and autonomous system, or none for a name
/// this build does not drive.
#[uniffi::export]
pub fn launch_provider_asn(provider: String) -> Option<u64> {
    rhtn_launch::provider(&provider).map(|p| p.asn())
}

/// Where an operator makes a provider's token: its own page, for the
/// shell to open; none for a name this build does not drive.
#[uniffi::export]
pub fn launch_token_page(provider: String) -> Option<String> {
    rhtn_launch::provider(&provider).map(|p| p.token_page().to_string())
}

/// The steps on that page, for the shell to show beside it.
#[uniffi::export]
pub fn launch_token_walkthrough(provider: String) -> Vec<String> {
    rhtn_launch::provider(&provider)
        .map(|p| {
            p.token_walkthrough()
                .iter()
                .map(|s| (*s).to_string())
                .collect()
        })
        .unwrap_or_default()
}

/// The registry pulled from unless the operator names another.
#[uniffi::export]
pub fn launch_registry_default() -> String {
    rhtn_launch::REGISTRY_DEFAULT.to_string()
}

/// **The version of the runner this client carries**, which a machine's
/// is compared against (`rhtn_launch::runner_version`).
#[uniffi::export]
pub fn launch_runner_version() -> u32 {
    rhtn_launch::runner_version()
}

/// The once-run script for a machine: the operator's public material as
/// hex, the token as 64 hex digits, the registry and the tag.
///
/// **`ssh_public_line` is the operator's own way in**: pass
/// `Participant::host_control_public_key`, so the machine takes the key
/// this identity derives and a device restored from the phrase controls
/// it again (`rhtn_crypto::ssh`). Given none, the machine takes no key.
///
/// **`runner_restricted_line` is the instance's own door back to its
/// host**: `Participant::host_runner_authorized_line`, which the host
/// binds to the package runner and nothing else, so an operator installs
/// a resource through their client rather than a shell. Given none, the
/// machine carries neither that key nor the runner.
///
/// **`host_key` is the machine's own ssh host key** ([`launch_host_key`]),
/// for a machine a node is being moved to: the one its sender pins.
/// Given none, the machine makes its own.
#[uniffi::export]
pub fn launch_user_data(
    material_hex: String,
    token_hex: String,
    registry: String,
    tag: String,
    ssh_public_line: Option<String>,
    runner_restricted_line: Option<String>,
    host_key: Option<HostKey>,
) -> String {
    let image = rhtn_launch::Image { registry, tag };
    let mut script = rhtn_launch::user_data(
        &material_hex,
        &token_hex,
        &image,
        rhtn_launch::QUIC_PORT,
        ssh_public_line.as_deref(),
        runner_restricted_line.as_deref(),
    );
    if let Some(k) = host_key {
        script.push_str(&rhtn_launch::host_key_section(
            &k.private_key,
            &k.public_line,
        ));
    }
    script
}

/// **A machine's ssh host key, minted here** for a machine a node is
/// moved to (`rhtn_launch::host_key_section`): the private half goes into
/// that machine's script and nowhere else, and the public line is what
/// the machine the node leaves pins.
#[derive(Clone, PartialEq, Eq, uniffi::Record)]
pub struct HostKey {
    /// The OpenSSH private key, for the machine's script alone.
    pub private_key: String,
    /// `ssh-ed25519 <base64>`, for the sender to pin.
    pub public_line: String,
}

impl std::fmt::Debug for HostKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HostKey")
            .field("public_line", &self.public_line)
            .finish_non_exhaustive()
    }
}

/// A fresh host key ([`HostKey`]).
#[uniffi::export]
#[must_use]
pub fn launch_host_key() -> HostKey {
    let seed = zeroize::Zeroizing::new(rhtn_transport::tls::random_bytes::<32>());
    let k = rhtn_crypto::ssh::HostControlKey::from_seed_named(&seed, "rhtn-host");
    HostKey {
        private_key: k.private_key.to_string(),
        public_line: rhtn_crypto::ssh::public_line_bare(&k.public_bytes),
    }
}

fn provider_named(provider: &str) -> Result<Box<dyn rhtn_launch::Provider>, Refused> {
    rhtn_launch::provider(provider)
        .ok_or_else(|| Refused::new(format!("{provider} is not a provider this build drives")))
}

/// The regions a provider offers.
#[uniffi::export]
pub fn launch_regions(
    provider: String,
    transport: Arc<dyn ProviderTransport>,
    credential: String,
) -> Result<Vec<LaunchRegion>, Refused> {
    let p = provider_named(&provider)?;
    let rs = p
        .regions(&Over(transport), &credential)
        .map_err(Refused::new)?;
    Ok(rs
        .into_iter()
        .map(|r| LaunchRegion {
            slug: r.slug,
            name: r.name,
            available: r.available,
        })
        .collect())
}

/// The sizes a provider offers.
#[uniffi::export]
pub fn launch_sizes(
    provider: String,
    transport: Arc<dyn ProviderTransport>,
    credential: String,
) -> Result<Vec<LaunchSize>, Refused> {
    let p = provider_named(&provider)?;
    let ss = p
        .sizes(&Over(transport), &credential)
        .map_err(Refused::new)?;
    Ok(ss
        .into_iter()
        .map(|s| LaunchSize {
            slug: s.slug,
            memory_mb: s.memory_mb,
            vcpus: s.vcpus,
            monthly: s.monthly,
            regions: s.regions,
        })
        .collect())
}

/// **Why a launched machine's node is not answering**
/// (`rhtn_launch::silence`): what to tell the operator, as lines, once
/// the client has opened two sockets and looked at a clock.
///
/// **The sockets are the shell's**, because a plain TCP connect is one
/// line there and this crate holds no network of its own; the reading of
/// them is here, so both clients say the same thing and the saying is
/// tested.
#[uniffi::export]
pub fn launch_silence(
    ssh: bool,
    surface: bool,
    waited_secs: u64,
    gave_up: bool,
    host: String,
    provider: String,
    id: String,
) -> Vec<String> {
    let p = rhtn_launch::silence::Probed {
        ssh,
        surface,
        waited_secs,
        gave_up,
    };
    rhtn_launch::silence::said(&p, &host, &provider, &id)
}

/// **The label a silent instance is remembered under**, so the list says
/// what is wrong after the operator has stopped watching.
#[uniffi::export]
pub fn launch_silence_label(ssh: bool, surface: bool, waited_secs: u64, gave_up: bool) -> String {
    rhtn_launch::silence::label(&rhtn_launch::silence::Probed {
        ssh,
        surface,
        waited_secs,
        gave_up,
    })
    .to_string()
}

/// **What a provider's refusal says of the token itself**, where it is
/// one (`rhtn_launch::credential_said`): the provider no longer accepts
/// it, or it does not allow the act. A shell shows this with the steps
/// for making a token, and any other refusal as the provider worded it.
#[uniffi::export]
#[must_use]
pub fn launch_credential_said(refusal: String) -> Option<String> {
    rhtn_launch::credential_said(&refusal)
}

/// **What a machine's own record of its first boot comes to**
/// (`rhtn_launch::silence::boot`) [author, 2026-11-28]: read by the
/// client over the machine's ssh ([`launch_boot_status_command`]), so its
/// person is told which step failed and what it said rather than handed a
/// command.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct BootSaid {
    /// What to tell the operator, as lines.
    pub lines: Vec<String>,
    /// Whether the boot failed for good: nothing further is coming unless
    /// it is run again ([`launch_boot_retry_command`]).
    pub failed: bool,
    /// The label the instance is remembered under.
    pub label: String,
}

/// Read a first-boot record; nothing where the text is not one.
#[uniffi::export]
#[must_use]
pub fn launch_boot_said(
    record: String,
    host: String,
    provider: String,
    id: String,
) -> Option<BootSaid> {
    let b = rhtn_launch::silence::boot(&record)?;
    Some(BootSaid {
        lines: rhtn_launch::silence::said_of_boot(&b, &host, &provider, &id),
        failed: b.failed(),
        label: rhtn_launch::silence::label_of_boot(&b).to_string(),
    })
}

/// The command that prints a machine's first-boot record.
#[uniffi::export]
#[must_use]
pub fn launch_boot_status_command() -> String {
    rhtn_launch::silence::BOOT_STATUS_COMMAND.to_string()
}

/// The command that runs a machine's first boot again.
#[uniffi::export]
#[must_use]
pub fn launch_boot_retry_command() -> String {
    rhtn_launch::silence::BOOT_RETRY_COMMAND.to_string()
}

/// How long a first boot may reasonably take before a wait stops being
/// progress (`rhtn_launch::silence::FIRST_BOOT_SECS`).
#[uniffi::export]
pub fn launch_first_boot_seconds() -> u64 {
    rhtn_launch::silence::FIRST_BOOT_SECS
}

/// Create the machine: the provider's id for it comes back.
#[uniffi::export]
#[allow(clippy::too_many_arguments)]
pub fn launch_create(
    provider: String,
    transport: Arc<dyn ProviderTransport>,
    credential: String,
    region: String,
    size: String,
    registry: String,
    tag: String,
    name: String,
    user_data: String,
) -> Result<String, Refused> {
    let p = provider_named(&provider)?;
    let mut plan = rhtn_launch::Plan::new(&region, &size);
    plan.image = rhtn_launch::Image { registry, tag };
    p.launch(&Over(transport), &credential, &plan, &name, &user_data)
        .map(|l| l.id)
        .map_err(Refused::new)
}

/// Where a machine stands now.
#[uniffi::export]
pub fn launch_standing(
    provider: String,
    transport: Arc<dyn ProviderTransport>,
    credential: String,
    id: String,
) -> Result<LaunchStanding, Refused> {
    let p = provider_named(&provider)?;
    p.standing(&Over(transport), &credential, &id)
        .map(|s| LaunchStanding {
            status: s.status,
            ipv4: s.ipv4,
            active: s.active,
        })
        .map_err(Refused::new)
}

/// Destroy a machine at the provider.
#[uniffi::export]
pub fn launch_destroy(
    provider: String,
    transport: Arc<dyn ProviderTransport>,
    credential: String,
    id: String,
) -> Result<(), Refused> {
    let p = provider_named(&provider)?;
    p.destroy(&Over(transport), &credential, &id)
        .map_err(Refused::new)
}
