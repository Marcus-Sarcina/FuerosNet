//! **H1: launching an instance at a hosting provider**
//! (`light-client-requirements.md` §10; `infra-client-requirements.md`
//! §8.2, §8.3; PRD-11; OPS-020).
//!
//! What `packaging/local.sh` does on one machine, done at a provider: mint
//! the enrolment token, compose the configuration the instance cannot
//! supply for itself (the entrypoint invents none), hand both to a fresh
//! virtual machine as the script it runs once, and wait for the address
//! to come back.  The machine installs a container engine, pulls the image
//! from the registry and runs it; the instance mints its transport key and
//! waits; and the enrolment that already exists signs the run over that
//! key once the proof checks.
//!
//! **One shape for every provider that fits**: a machine from an image, a
//! region and a size, given a script, giving back a public IPv4 (design
//! §17.3 demands one).  DigitalOcean's API is the shape the budget
//! providers copy, so it was the first [`Provider`]; [`Hetzner`] is the
//! second and the proof that the shape travels — four of its differences
//! are named in its own documentation, each a place where believing the
//! first provider would have been wrong.  Vultr and BitLaunch copy the
//! same shape; Njalla speaks it in another dialect; AWS and GCP speak the
//! same primitive under heavier signing.
//!
//! **No network of its own.**  Every provider speaks HTTPS, and where a
//! trust root comes from is the platform's: the kernel ships none by
//! design, a phone has the system's, a desktop has the operating system's.
//! So this crate composes requests and reads answers over a [`Transport`]
//! the caller supplies — the shell's own connection class on Android, a
//! TLS client over the system roots on a desktop, a socket in a test — and
//! holds no credential: what a provider is spoken to with is the kernel's
//! to keep, in the backup under the identity (design §13.7.1, ARC-28), and
//! the operator's recourse for a leaked one is the provider's console
//! [author, 2026-10-25].  No broker stands between the client and the
//! provider.
//!
//! **The credential is a token the operator makes at the provider's own
//! console and pastes** [author, 2026-10-25]: no application is
//! registered with any provider on the project's behalf, so the client
//! ships nothing that names the project to a provider and nothing of the
//! project's stands between the operator and the provider.  An
//! authorisation flow was tried and withdrawn the same day: DigitalOcean
//! refuses the exchange without the application's secret, and a secret
//! in a shipped client is public.  What the adapter supplies instead is
//! where the token is made and the steps there
//! ([`Provider::token_page`], [`Provider::token_walkthrough`]), so a
//! client can open the page and show the steps beside it.

#![warn(missing_docs)]

/// **Why a launched machine's node is not answering**: what a client can
/// establish from two sockets and a clock, and what to tell the operator
/// when the answer is that the node did not start.
pub mod silence;

/// **HTTPS over the system's trust roots**: a desktop client's transport
/// to a provider, compiled where the `tls` feature asks for it.
#[cfg(feature = "tls")]
pub mod tls;

use serde_json::{Value, json};

/// **Where a launched instance keeps what it hosts**
/// (`infra-client-requirements.md` §9, §9.3): the hosting file the
/// operator adds a package to, and the directory a package's block and
/// log are provisioned under.  **Both are named and both start empty**
/// [2026-10-31]: an instance whose configuration named neither could host
/// nothing at all, and nothing but a reprovisioning would change that —
/// where an empty hosting file is a true statement, as the empty `peers`
/// file beside it is, and installing a package is then the operator
/// writing one entry and the node re-reading it.
pub const HOSTING: &str = "/var/lib/rhtn/hosting";
/// The state directory [`HOSTING`] names for the same reason.
pub const HOSTED_STATE: &str = "/var/lib/rhtn/state";

/// **Where an instance keeps the rows its operator asserts about its
/// horizon** (`rhtn_daemon::horizon`), named and created for the same
/// reason the two above are: an instance whose configuration named none
/// would refuse every such act, and nothing but a reprovisioning would
/// change that.
pub const HORIZON: &str = "/var/lib/rhtn/horizon";

/// **The socket an instance's administration surface listens on**
/// [author, 2026-11-27]: in the state directory the image mounts from the
/// host, so the operator's client reaches it at this path through the ssh
/// session it opens to the machine, and a hosted package, which shares
/// the machine's network and not this directory, cannot reach it at all.
pub const SURFACE_SOCKET: &str = "/var/lib/rhtn/admin.sock";

/// **Where the host keeps the one program an instance may run on it**
/// (`rhtn_crypto::ssh::RUNNER_PROGRAM`, which the key's own
/// `authorized_keys` entry names).
pub const RUNNER_PATH: &str = "/usr/local/bin/rhtn-package-runner";

/// **Where the instance finds its own host's shell** [author,
/// 2026-11-02]: the loopback they share, because the node runs
/// `--network=host`, and the port a provider's image answers ssh on.
///
/// What it is for is `rhtn_daemon::runner`: the node asks its host to
/// pull and start a package its operator installed, with the restricted
/// key the client injects for that act. A configuration naming none has
/// a node that installs nothing, which is what every instance launched
/// before this line was.
pub const HOST_SHELL: &str = "127.0.0.1:22";

/// **The root password's expiry, cleared** [author, 2026-11-02].
///
/// **The second attempt at this door, and the first was wrong about where
/// the expiry comes from.** A provider that creates a machine with no key
/// of its own sets a root password and marks it expired, so the first
/// login must change it — and that blocks a key-authenticated command
/// before it runs, with *"password change required but no TTY
/// available"*. On 2026-11-02 the script gained `chpasswd: expire: false`
/// against it, and a machine launched that afternoon refused a shell the
/// same way.
///
/// **Because `chpasswd.expire` only governs a password cloud-init itself
/// set.** The cloud-config carries none, so there is nothing for that
/// setting to decline to expire; the password and its expiry are the
/// provider's, written outside cloud-init's view. The setting stays —
/// it is correct about this script's own intent — but it was never the
/// thing holding the door.
///
/// So the expiry is cleared where it actually lives, in the shadow file,
/// as the first thing the machine does: the aging maximum removed and the
/// last-change date set to today, which is what PAM reads. **The password
/// is still no way in** — `ssh_pwauth: false` stands, and the key the
/// launch installs is the only door. This only stops a credential nobody
/// chose from locking out the one its operator did.
pub const CLEAR_EXPIRY: &str = "chage -M -1 -d $(date +%Y-%m-%d) root || true";

/// **The machine takes Debian's security updates by itself** [author,
/// 2026-11-20] (`infra-client-requirements.md` §9): nobody may ever open a
/// shell on it to apply one. The script upgrades what the image shipped
/// with at first boot (`package_upgrade`) and installs
/// `unattended-upgrades`, left in its stock Debian configuration, which
/// takes the release's security archive; this line turns its periodic run on
/// the way Debian documents, by answering the package's own question and
/// reconfiguring it, which writes `/etc/apt/apt.conf.d/20auto-upgrades`.
/// It runs among the commands the machine runs once, after the packages
/// are installed, so the package is there to be reconfigured. A failure
/// here stops nothing after it.
pub const ENABLE_SECURITY_UPDATES: &str = "echo unattended-upgrades \
     unattended-upgrades/enable_auto_updates boolean true | debconf-set-selections \
     && dpkg-reconfigure -f noninteractive unattended-upgrades || true";

/// **The machine's filesystem allows a package's storage to be sealed**
/// [author, 2026-11-22] (`infra-client-requirements.md` §9.4): ext4's
/// `encrypt` feature on the filesystem the node's state is on, which the
/// kernel lets the node use for a directory of its own and nothing else.
/// Set while mounted, it changes nothing until a directory is sealed, and
/// a failure here stops nothing after it: a node on a filesystem that
/// cannot seal says so at installation.
pub const ENABLE_SEALING: &str =
    "tune2fs -O encrypt \"$(findmnt -no SOURCE -T /var/lib/rhtn)\" || true";

/// **The runner, as the repository holds it** (`packaging/package-runner.sh`):
/// carried into the machine by the script it runs once, so the vocabulary
/// an instance may ask for is one file, versioned with this crate and
/// readable on the host it lands on.
pub const PACKAGE_RUNNER: &str = include_str!("../../packaging/package-runner.sh");

/// **The program a machine fetches and starts its node with**
/// (`packaging/first-boot.sh`) [author, 2026-11-28]: each step that
/// reaches the network tried a bounded number of times, and what happened
/// written as one line at [`BOOT_STATUS`], which the operator's client
/// reads over the machine's own ssh ([`silence::boot`]) rather than
/// handing its person a command.
pub const FIRST_BOOT: &str = include_str!("../../packaging/first-boot.sh");

/// Where [`FIRST_BOOT`] is installed on the machine.
pub const FIRST_BOOT_PATH: &str = "/usr/local/bin/rhtn-first-boot";

/// **Where a machine keeps the one line that says how its first boot
/// stands**: outside the node's own state, which a move carries away.
pub const BOOT_STATUS: &str = "/var/lib/rhtn-boot/status";

/// **The runner's version**, as its own `RUNNER_VERSION=` line says: what a
/// client compares a machine's against to say a newer runner is available
/// [author, 2026-11-16]. A runner that names none is version 1, which is
/// every runner launched before the line existed.
#[must_use]
pub fn runner_version() -> u32 {
    runner_version_of(PACKAGE_RUNNER)
}

/// The version a runner's text names, or 1 where it names none.
#[must_use]
pub fn runner_version_of(text: &str) -> u32 {
    text.lines()
        .find_map(|l| l.strip_prefix("RUNNER_VERSION=")?.trim().parse().ok())
        .unwrap_or(1)
}

/// The port the node serves on: `wire-format.md` §4.4's default, so an
/// endpoint record may omit it.
pub const QUIC_PORT: u16 = 7431;
/// The image's fixed uid (`packaging/Containerfile`), which the state
/// volume is chowned to before the container runs.
pub const IMAGE_UID: u32 = 10001;
/// **Where the image is pulled from unless the operator names another**
/// [author, 2026-11-03]: Docker Hub, which is built to serve pulls at a
/// rate a launch path produces and the project's own forge is not.
///
/// **It is not the forge's registry, and the reason is not visibility**
/// [bench, 2026-11-03]. The image there is public, but the registry's
/// token endpoint sits behind a bot challenge — `ggcr.io/v2/` answers
/// `401` naming the realm `gitgud.io/jwt/auth`, and that realm answers an
/// anonymous pull scope with `403` and an interstitial page. No container
/// engine passes it, so `podman pull` fails in `cloud-init` and the
/// machine comes up with no node: twice, before the cause was found
/// ([`silence`]). A launch is for an operator with no shell, so the one
/// thing the pull may not need is a credential.
///
/// The forge still holds every commit-tagged image beside the code that
/// built it, which is what traces a rented host back to a tree.
pub const REGISTRY_DEFAULT: &str = "docker.io/sarcina";
/// The image's name under the registry.
pub const IMAGE: &str = "rhtnd";
/// The tag pulled unless another is named.
pub const TAG_DEFAULT: &str = "latest";
/// The distribution a machine is launched from unless the plan names an
/// image: Debian, which carries podman.  Which release is the
/// provider's to say, asked at launch ([`Provider::machine_images`],
/// [`newest_debian`]) rather than named here, since a slug named here
/// outlives the provider's offer of it (DigitalOcean refused
/// `debian-12-x64` as "an invalid image" on 2026-10-25).
pub const MACHINE_DISTRIBUTION: &str = "Debian";

/// A machine image the provider offers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MachineImage {
    /// Its slug, as a plan names it.
    pub slug: String,
    /// The distribution, as the provider names it.
    pub distribution: String,
    /// Its name, for a person.
    pub name: String,
    /// **Whether it runs on the 64-bit x86 machines this launch asks
    /// for.**  Each provider says so in its own way — a suffix on the
    /// slug at DigitalOcean, a field at Hetzner — and the adapter reads
    /// its own; what this flow needs is one answer, because an image of
    /// the wrong architecture is accepted at the plan and refused at the
    /// machine.
    pub amd64: bool,
}

/// The newest Debian among `images` that runs on this flow's machines, by
/// the release number its slug carries after `debian-`; none where there
/// is no such Debian.
///
/// **The slug's spelling is the provider's**, which is why the release is
/// read off the front rather than matched whole: DigitalOcean writes
/// `debian-13-x64` and Hetzner writes `debian-13`, and a pattern fitted
/// to one of them silently finds nothing at the other.
pub fn newest_debian(images: &[MachineImage]) -> Option<String> {
    images
        .iter()
        .filter(|i| i.amd64 && i.distribution.eq_ignore_ascii_case(MACHINE_DISTRIBUTION))
        .filter_map(|i| {
            let rest = i.slug.strip_prefix("debian-")?;
            let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
            digits.parse::<u32>().ok().map(|v| (v, i.slug.clone()))
        })
        .max()
        .map(|(_, slug)| slug)
}

/// A fresh enrolment token as 64 hex digits, from `random`: written into
/// the instance's configuration and never sent (`rhtn_crypto::enrolment`).
pub fn token_hex(random: &[u8; 32]) -> String {
    random.iter().map(|b| format!("{b:02x}")).collect()
}

/// **What one member's queue may hold on a launched node**: 256 MB
/// [author, 2026-11-25], the figure this client's sizing guidance is
/// worked from. A per-node policy value, freely tunable (design §14.1.6,
/// §21.1.1); this is what a launch writes, and an operator may write
/// another.
pub const QUEUE_CAP_BYTES: usize = 256 << 20;

/// **The instance's configuration**, the one `local.sh` writes and the
/// daemon requires: the operator it speaks as, the paths under its state
/// directory, the address it serves on, and the administration surface's
/// socket with the token its first fetch is proved under.  Every field is
/// a choice the operator makes (`infra-client-requirements.md` §1); these
/// are this client's.
pub fn node_config(token_hex: &str, quic: u16) -> String {
    let cap = QUEUE_CAP_BYTES;
    format!(
        "operator = \"/var/lib/rhtn/operator.material\"\n\
         transport-key = \"/var/lib/rhtn/transport.key\"\n\
         delegations = \"/var/lib/rhtn/delegations\"\n\
         endpoint-record = \"/var/lib/rhtn/endpoint.record\"\n\
         anchor-entry = \"/var/lib/rhtn/anchor.entry\"\n\
         listen = \"0.0.0.0:{quic}\"\n\
         queue = \"/var/lib/rhtn/queue\"\n\
         queue-cap = {cap}\n\
         keys = \"/var/lib/rhtn/keys\"\n\
         topology = \"/var/lib/rhtn/topology\"\n\
         archive = \"/var/lib/rhtn/archive\"\n\
         grants = \"/var/lib/rhtn/grants\"\n\
         horizon = \"/var/lib/rhtn/horizon\"\n\
         resources = \"/var/lib/rhtn/hosting\"\n\
         state = \"/var/lib/rhtn/state\"\n\
         heartbeat = 60\n\
         ingestion = \"unverified-gossip\"\n\
         [allowance]\n\
         requests = 120\n\
         seconds = 60\n\
         [administration]\n\
         listen = \"{SURFACE_SOCKET}\"\n\
         token = \"{token_hex}\"\n\
         host-shell = \"{HOST_SHELL}\"\n\
         [federation]\n\
         store = \"/var/lib/rhtn/federation\"\n"
    )
}

/// **What a provider's refusal says of the credential itself**, where it
/// is one [author, 2026-11-28]: a token the provider no longer accepts
/// (it answered 401) or one that does not allow the act (403). Nothing
/// for any other refusal, which is about the request and is shown as the
/// provider worded it.
///
/// A token expires, and an operator who meets that as the provider's own
/// sentence has to work out that the remedy is a new token; this says so,
/// and a client shows the steps for making one beside it
/// (`light-client-requirements.md` §10).
///
/// `refusal` is what a [`Provider`] returned: `<name> answered <status>`,
/// with the provider's own words after it where it gave any.
#[must_use]
pub fn credential_said(refusal: &str) -> Option<String> {
    let (name, rest) = refusal.split_once(" answered ")?;
    let status: u16 = rest
        .split(|c: char| !c.is_ascii_digit())
        .next()?
        .parse()
        .ok()?;
    match status {
        401 => Some(format!(
            "{name} no longer accepts this token: it expired, was cancelled, or was mistyped. \
             Make a new one there and paste it here."
        )),
        403 => Some(format!(
            "{name} accepted this token and it does not allow this. Make one there with the \
             access the steps name, and paste it here."
        )),
        _ => None,
    }
}

/// Where the image is pulled from and how it is run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Image {
    /// The registry host and path.
    pub registry: String,
    /// The tag pulled.
    pub tag: String,
}

impl Default for Image {
    fn default() -> Self {
        Image {
            registry: REGISTRY_DEFAULT.into(),
            tag: TAG_DEFAULT.into(),
        }
    }
}

impl Image {
    /// The reference the engine pulls.
    pub fn reference(&self) -> String {
        format!(
            "{}/{IMAGE}:{}",
            self.registry.trim_end_matches('/'),
            self.tag
        )
    }
}

/// **The script the machine runs once, as cloud-init user-data**: the
/// engine installed, the machine upgraded and set to install its security
/// updates by itself ([`ENABLE_SECURITY_UPDATES`]), the configuration and the operator's public material
/// written, the state directory handed to the image's uid, and the
/// container started on the host's network and restarted with the machine.
/// The operator's seed is in none of it (design §23.3).
///
/// **And the operator's own way in** [author, 2026-10-31]:
/// `ssh_public_line` is installed as root's `authorized_keys`, so the
/// operator has a shell on the machine they rented — which installing a
/// package needs (`infra-client-requirements.md` §9) and nothing else
/// provided. It is the key `rhtn_crypto::ssh` derives from the signing
/// seed, so **it comes back with the phrase**: a machine launched from a
/// device since lost is controlled from a device restored from the
/// phrase, with nothing kept anywhere in between. Given none, the machine
/// takes no key and the operator's shell is whatever the provider offers.
///
/// **It is written here rather than registered with the provider**: every
/// provider's key registry is its own, and a key in the script is the same
/// key at every provider this crate drives. The public half is not a
/// secret, and the script already carries the enrolment token, which is.
///
/// **And the password is taken out of the way** [found on the bench,
/// 2026-11-02]. A provider that creates a machine with no key of its own
/// registered sets a root password and marks it expired, so the first
/// login must change it — which blocks a key-authenticated command before
/// it runs, with *password change required but no TTY available*, and no
/// amount of key material gets past it. So the script turns password
/// expiry off, and password authentication off with it: the key installed
/// above is the way in, and a password nobody set is not a second one.
pub fn user_data(
    operator_material_hex: &str,
    token_hex: &str,
    image: &Image,
    quic: u16,
    ssh_public_line: Option<&str>,
    runner_restricted_line: Option<&str>,
) -> String {
    let conf: String = node_config(token_hex, quic)
        .lines()
        .map(|l| format!("      {l}\n"))
        .collect();
    // the operator's own key, where they have one: root's, since that is
    // who the provider's image gives a shell to
    // **two keys, and what each may do** [author, 2026-11-02]: the
    // operator's own, which is a shell, and the runner's, which the line
    // below binds to `rhtn-package-runner` and nothing else — the one an
    // instance is handed for an act (`rhtn_crypto::ssh`).
    let keys: Vec<String> = [ssh_public_line, runner_restricted_line]
        .into_iter()
        .flatten()
        .map(|l| format!("\x20     {}\n", l.trim()))
        .collect();
    let ssh: String = if keys.is_empty() {
        String::new()
    } else {
        format!(
            "\x20 - path: /root/.ssh/authorized_keys\n\
             \x20   permissions: '0600'\n\
             \x20   content: |\n{}",
            keys.concat()
        )
    };
    // **the runner itself, as the repository holds it**: one definition,
    // readable where it runs and versioned where it is written
    let runner: String = match runner_restricted_line {
        None => String::new(),
        Some(_) => format!(
            "\x20 - path: {RUNNER_PATH}\n\
             \x20   permissions: '0755'\n\
             \x20   content: |\n{}",
            PACKAGE_RUNNER
                .lines()
                .map(|l| format!("\x20     {l}\n"))
                .collect::<String>()
        ),
    };
    // **the program that fetches and starts the node, and its record's
    // first line**, written before any package is installed, so a client
    // that looks early reads what the machine is doing
    let first_boot: String = format!(
        "\x20 - path: {FIRST_BOOT_PATH}\n\
         \x20   permissions: '0755'\n\
         \x20   content: |\n{}\
         \x20 - path: {BOOT_STATUS}\n\
         \x20   permissions: '0644'\n\
         \x20   content: |\n\
         \x20     installing-engine\n",
        FIRST_BOOT
            .lines()
            .map(|l| format!("\x20     {l}\n"))
            .collect::<String>()
    );
    format!(
        "#cloud-config\n\
         package_update: true\n\
         package_upgrade: true\n\
         packages:\n\
         \x20 - podman\n\
         \x20 - unattended-upgrades\n\
         ssh_pwauth: false\n\
         chpasswd:\n\
         \x20 expire: false\n\
         write_files:\n\
         \x20 - path: /var/lib/rhtn/rhtnd.conf\n\
         \x20   permissions: '0600'\n\
         \x20   content: |\n\
         {conf}\
         \x20 - path: /var/lib/rhtn/operator.material\n\
         \x20   permissions: '0644'\n\
         \x20   content: |\n\
         \x20     {operator_material_hex}\n\
         \x20 - path: {HOSTING}\n\
         \x20   permissions: '0600'\n\
         \x20   content: |\n\
         \x20     # the packages this instance hosts: none yet\n\
         {ssh}\
         {runner}\
         {first_boot}\
         runcmd:\n\
         \x20 - {CLEAR_EXPIRY}\n\
         \x20 - mkdir -p {HOSTED_STATE}\n\
         \x20 - mkdir -p {HORIZON}\n\
         \x20 - chown -R {IMAGE_UID}:{IMAGE_UID} /var/lib/rhtn\n\
         \x20 - chmod 0700 /var/lib/rhtn\n\
         \x20 - chmod 0700 /root/.ssh\n\
         \x20 - {ENABLE_SECURITY_UPDATES}\n\
         \x20 - {ENABLE_SEALING}\n\
         \x20 - systemctl enable --now podman-restart.service\n\
         \x20 - {FIRST_BOOT_PATH} {}\n",
        image.reference()
    )
}

/// **The machine's own ssh host key, chosen by the operator's client**
/// rather than by the machine: the section `cloud-init` takes it from,
/// appended after [`user_data`]'s script, whose top-level keys may come in
/// any order.
///
/// **Why the client chooses it** [2026-11-16]: a node moved to this
/// machine arrives over ssh from the machine it is leaving, carrying its
/// transport key (`infra-client-requirements.md` §9.4), and the sender
/// must know the receiver is this machine and not whatever answered the
/// address. A key the client minted and handed over is one the sender can
/// pin before the first byte, where a key the machine generated could
/// only be trusted on first use. The provider sees it in the script, as
/// it sees the machine.
pub fn host_key_section(private_key: &str, public_line: &str) -> String {
    let private: String = private_key
        .lines()
        .map(|l| format!("\x20   {l}\n"))
        .collect();
    format!(
        "ssh_deletekeys: true\n\
         ssh_genkeytypes: []\n\
         ssh_keys:\n\
         \x20 ed25519_private: |\n{private}\
         \x20 ed25519_public: {}\n",
        public_line.trim()
    )
}

/// One HTTP exchange, as the platform makes it: the method, the full URL,
/// the headers to send, the body where there is one; back come the status
/// and the body's text.  A transport failure is a string in the caller's
/// words.
pub trait Transport {
    /// The exchange: status and body back, or why not.
    fn exchange(
        &self,
        method: &str,
        url: &str,
        headers: &[(&str, &str)],
        body: Option<&str>,
    ) -> Result<(u16, String), String>;
}

/// What to launch: where, how big, from which machine image, running
/// which node image.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    /// The provider's region slug.
    pub region: String,
    /// The provider's size slug.
    pub size: String,
    /// The provider's machine image, or none for the newest Debian the
    /// provider offers, found at launch.
    pub machine_image: Option<String>,
    /// The node image to run.
    pub image: Image,
}

impl Plan {
    /// A plan at the default images.
    pub fn new(region: &str, size: &str) -> Plan {
        Plan {
            region: region.into(),
            size: size.into(),
            machine_image: None,
            image: Image::default(),
        }
    }
}

/// A region the provider offers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Region {
    /// Its slug, as the plan names it.
    pub slug: String,
    /// Its name, for a person.
    pub name: String,
    /// Whether it takes new machines now.
    pub available: bool,
}

/// A size the provider offers.
#[derive(Debug, Clone, PartialEq)]
pub struct Size {
    /// Its slug, as the plan names it.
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

/// A machine the provider created: its id there, for the standing and
/// the destroy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Launched {
    /// The provider's id for the machine.
    pub id: String,
}

/// Where a machine stands: the provider's status word and its public IPv4
/// once it has one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Standing {
    /// The provider's status word.
    pub status: String,
    /// The public IPv4, once assigned.
    pub ipv4: Option<String>,
    /// Whether the provider says it is running: what a poll waits for.
    pub active: bool,
}

/// One hosting provider, as this flow drives it.
pub trait Provider {
    /// The provider's name, for a person.
    fn name(&self) -> &'static str;
    /// The provider's autonomous system, for PRD-11's ordering.
    fn asn(&self) -> u64;
    /// Where an operator makes the token this adapter is spoken to with:
    /// the provider's own page, for a client to open.
    fn token_page(&self) -> &'static str;
    /// The steps on that page, for a client to show beside it: what to
    /// choose so the token can do what the launch needs and no more.
    fn token_walkthrough(&self) -> &'static [&'static str];
    /// The machine images offered: the distributions, not an operator's
    /// own.
    fn machine_images(
        &self,
        t: &dyn Transport,
        credential: &str,
    ) -> Result<Vec<MachineImage>, String>;
    /// The regions offered.
    fn regions(&self, t: &dyn Transport, credential: &str) -> Result<Vec<Region>, String>;
    /// The sizes offered.
    fn sizes(&self, t: &dyn Transport, credential: &str) -> Result<Vec<Size>, String>;
    /// Create a machine running `user_data` once.
    fn launch(
        &self,
        t: &dyn Transport,
        credential: &str,
        plan: &Plan,
        name: &str,
        user_data: &str,
    ) -> Result<Launched, String>;
    /// Where a machine stands now.
    fn standing(&self, t: &dyn Transport, credential: &str, id: &str) -> Result<Standing, String>;
    /// Destroy a machine.
    fn destroy(&self, t: &dyn Transport, credential: &str, id: &str) -> Result<(), String>;
}

/// The providers this crate drives, by the name a credential is filed
/// under; `None` for a name it does not know.
pub fn provider(name: &str) -> Option<Box<dyn Provider>> {
    match name.to_ascii_lowercase().as_str() {
        "digitalocean" => Some(Box::new(DigitalOcean::default())),
        "hetzner" => Some(Box::new(Hetzner::default())),
        _ => None,
    }
}

/// Every provider's name, in the order a chooser lists them before
/// PRD-11's ordering is applied.
pub fn provider_names() -> Vec<&'static str> {
    vec!["digitalocean", "hetzner"]
}

/// The steps on DigitalOcean's token page, as a client shows them.  The
/// scopes are the launch's needs and nothing beyond: a droplet made, read
/// while it boots and destroyed when the operator says; the regions and
/// sizes read to choose from.
const DIGITALOCEAN_TOKEN_STEPS: &[&str] = &[
    "Sign in, or sign up; DigitalOcean asks for a payment method before it makes a machine.",
    "Under API, Tokens, choose Generate New Token.",
    "Name the token for this client and give it an expiry: the client holds it until then, and you make another the same way afterwards.",
    "Under Scopes choose Custom Scopes and tick, under droplet: create, read and delete; under image: read; under regions: read; under sizes: read. Full Access also works and gives the token more than the launch needs.",
    "Generate it, copy the token shown (it is shown once), and paste it here.",
];

/// **DigitalOcean**, API v2: a bearer token, JSON in and out, a droplet
/// from an image, a region and a size with `user_data`, and its public
/// IPv4 in `networks.v4` once `status` is `active`.
#[derive(Debug, Clone)]
pub struct DigitalOcean {
    /// The API's base URL; a test's server stands in.
    pub base: String,
}

impl Default for DigitalOcean {
    fn default() -> Self {
        DigitalOcean {
            base: "https://api.digitalocean.com".into(),
        }
    }
}

impl DigitalOcean {
    /// One request, the provider's own `message` surfaced where it
    /// refused: a refusal is an answer with words in it.
    fn ask(
        &self,
        t: &dyn Transport,
        credential: &str,
        method: &str,
        path: &str,
        body: Option<&str>,
    ) -> Result<Value, String> {
        let auth = format!("Bearer {credential}");
        let mut headers: Vec<(&str, &str)> =
            vec![("Authorization", &auth), ("Accept", "application/json")];
        if body.is_some() {
            headers.push(("Content-Type", "application/json"));
        }
        let (status, text) = t.exchange(method, &format!("{}{path}", self.base), &headers, body)?;
        if !(200..300).contains(&status) {
            let why = serde_json::from_str::<Value>(&text)
                .ok()
                .and_then(|v| v.get("message").and_then(|m| m.as_str()).map(String::from));
            return Err(match why {
                Some(w) => format!("DigitalOcean answered {status}: {w}"),
                None => format!("DigitalOcean answered {status}"),
            });
        }
        if text.trim().is_empty() {
            return Ok(Value::Null);
        }
        serde_json::from_str(&text).map_err(|e| format!("DigitalOcean's answer did not read: {e}"))
    }
}

impl Provider for DigitalOcean {
    fn name(&self) -> &'static str {
        "DigitalOcean"
    }

    fn asn(&self) -> u64 {
        14061
    }

    fn token_page(&self) -> &'static str {
        "https://cloud.digitalocean.com/account/api/tokens/new"
    }

    fn token_walkthrough(&self) -> &'static [&'static str] {
        DIGITALOCEAN_TOKEN_STEPS
    }

    fn machine_images(
        &self,
        t: &dyn Transport,
        credential: &str,
    ) -> Result<Vec<MachineImage>, String> {
        let v = self.ask(
            t,
            credential,
            "GET",
            "/v2/images?type=distribution&per_page=200",
            None,
        )?;
        Ok(v["images"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|i| {
                        Some(MachineImage {
                            amd64: i["slug"].as_str()?.ends_with("-x64"),
                            slug: i["slug"].as_str()?.to_string(),
                            distribution: i["distribution"].as_str().unwrap_or("").to_string(),
                            name: i["name"].as_str().unwrap_or("").to_string(),
                        })
                    })
                    .collect()
            })
            .unwrap_or_default())
    }

    fn regions(&self, t: &dyn Transport, credential: &str) -> Result<Vec<Region>, String> {
        let v = self.ask(t, credential, "GET", "/v2/regions?per_page=200", None)?;
        Ok(v["regions"]
            .as_array()
            .map(|rs| {
                rs.iter()
                    .filter_map(|r| {
                        Some(Region {
                            slug: r["slug"].as_str()?.to_string(),
                            name: r["name"].as_str().unwrap_or("").to_string(),
                            available: r["available"].as_bool().unwrap_or(false),
                        })
                    })
                    .collect()
            })
            .unwrap_or_default())
    }

    fn sizes(&self, t: &dyn Transport, credential: &str) -> Result<Vec<Size>, String> {
        let v = self.ask(t, credential, "GET", "/v2/sizes?per_page=200", None)?;
        Ok(v["sizes"]
            .as_array()
            .map(|ss| {
                ss.iter()
                    .filter(|s| s["available"].as_bool() != Some(false))
                    .filter_map(|s| {
                        Some(Size {
                            slug: s["slug"].as_str()?.to_string(),
                            memory_mb: s["memory"].as_u64().unwrap_or(0),
                            vcpus: s["vcpus"].as_u64().unwrap_or(0),
                            monthly: s["price_monthly"].as_f64().unwrap_or(0.0),
                            regions: s["regions"]
                                .as_array()
                                .map(|a| {
                                    a.iter()
                                        .filter_map(|x| x.as_str().map(String::from))
                                        .collect()
                                })
                                .unwrap_or_default(),
                        })
                    })
                    .collect()
            })
            .unwrap_or_default())
    }

    fn launch(
        &self,
        t: &dyn Transport,
        credential: &str,
        plan: &Plan,
        name: &str,
        user_data: &str,
    ) -> Result<Launched, String> {
        let image = match &plan.machine_image {
            Some(i) => i.clone(),
            None => newest_debian(&self.machine_images(t, credential)?).ok_or_else(|| {
                "DigitalOcean lists no Debian image to this token; a token with custom scopes needs image: read"
                    .to_string()
            })?,
        };
        let body = json!({
            "name": name,
            "region": plan.region,
            "size": plan.size,
            "image": image,
            "ipv6": false,
            "monitoring": false,
            "tags": ["rhtn"],
            "user_data": user_data,
        });
        let v = self.ask(
            t,
            credential,
            "POST",
            "/v2/droplets",
            Some(&body.to_string()),
        )?;
        let id = v["droplet"]["id"]
            .as_u64()
            .ok_or("the answer named no droplet id")?;
        Ok(Launched { id: id.to_string() })
    }

    fn standing(&self, t: &dyn Transport, credential: &str, id: &str) -> Result<Standing, String> {
        let v = self.ask(t, credential, "GET", &format!("/v2/droplets/{id}"), None)?;
        let d = &v["droplet"];
        let status = d["status"].as_str().unwrap_or("unknown").to_string();
        let ipv4 = d["networks"]["v4"].as_array().and_then(|nets| {
            nets.iter()
                .find(|n| n["type"].as_str() == Some("public"))
                .and_then(|n| n["ip_address"].as_str().map(String::from))
        });
        Ok(Standing {
            active: status == "active",
            status,
            ipv4,
        })
    }

    fn destroy(&self, t: &dyn Transport, credential: &str, id: &str) -> Result<(), String> {
        self.ask(t, credential, "DELETE", &format!("/v2/droplets/{id}"), None)
            .map(|_| ())
    }
}

/// The steps on Hetzner's token page, as a client shows them.  A token
/// is a project's and carries one of two permissions, so the walkthrough
/// names the project and the read-and-write choice rather than scopes
/// Hetzner does not offer.
const HETZNER_TOKEN_STEPS: &[&str] = &[
    "Sign in, or sign up; Hetzner asks for a payment method, and a first-time account can take a while to be cleared for use.",
    "Make a project, or open the one this node belongs in: a token belongs to one project and reaches nothing outside it, which is the narrowest a Hetzner token gets.",
    "In that project open Security, then API tokens, and choose Generate API token.",
    "Name the token for this client and give it Read & Write: the launch creates a machine, reads it while it boots and destroys it when you say, and Read alone cannot.",
    "Generate it, copy the token shown (it is shown once), and paste it here.",
];

/// **Hetzner Cloud**, API v1: a bearer token, JSON in and out, a server
/// from a system image, a location and a server type with `user_data`,
/// and its public IPv4 in `public_net.ipv4.ip` once `status` is
/// `running`.
///
/// **The same shape as DigitalOcean's, in another dialect** — which is
/// what the [`Provider`] trait is for. Four differences are the adapter's
/// to absorb, each a place where believing the first provider would have
/// been wrong: a token is a *project's* rather than an account's; memory
/// is stated in gigabytes and a price in a string of euros, per location;
/// an image's architecture is a field rather than a suffix on its name;
/// and a server type is offered per location, with the ones it has been
/// withdrawn from still listed.
#[derive(Debug, Clone)]
pub struct Hetzner {
    /// The API's base URL; a test's server stands in.
    pub base: String,
}

impl Default for Hetzner {
    fn default() -> Self {
        Hetzner {
            base: "https://api.hetzner.cloud".into(),
        }
    }
}

impl Hetzner {
    /// One request, the provider's own `error.message` surfaced where it
    /// refused.
    fn ask(
        &self,
        t: &dyn Transport,
        credential: &str,
        method: &str,
        path: &str,
        body: Option<&str>,
    ) -> Result<Value, String> {
        let auth = format!("Bearer {credential}");
        let mut headers: Vec<(&str, &str)> =
            vec![("Authorization", &auth), ("Accept", "application/json")];
        if body.is_some() {
            headers.push(("Content-Type", "application/json"));
        }
        let (status, text) = t.exchange(method, &format!("{}{path}", self.base), &headers, body)?;
        if !(200..300).contains(&status) {
            let why = serde_json::from_str::<Value>(&text).ok().and_then(|v| {
                v["error"]["message"]
                    .as_str()
                    .map(String::from)
                    .or_else(|| v["error"]["code"].as_str().map(String::from))
            });
            return Err(match why {
                Some(w) => format!("Hetzner answered {status}: {w}"),
                None => format!("Hetzner answered {status}"),
            });
        }
        if text.trim().is_empty() {
            return Ok(Value::Null);
        }
        serde_json::from_str(&text).map_err(|e| format!("Hetzner's answer did not read: {e}"))
    }
}

impl Provider for Hetzner {
    fn name(&self) -> &'static str {
        "Hetzner"
    }

    fn asn(&self) -> u64 {
        // HETZNER-AS, Hetzner Online GmbH (RIPE, read 2026-10-26)
        24940
    }

    fn token_page(&self) -> &'static str {
        // a token belongs to a project, and the project is chosen on the
        // way: the console's own front door is where the steps start
        "https://console.hetzner.cloud/projects"
    }

    fn token_walkthrough(&self) -> &'static [&'static str] {
        HETZNER_TOKEN_STEPS
    }

    fn machine_images(
        &self,
        t: &dyn Transport,
        credential: &str,
    ) -> Result<Vec<MachineImage>, String> {
        // the distributions, for this flow's architecture, and the page
        // Hetzner's largest: `per_page` tops out at 50 and the system
        // images are a short list
        let v = self.ask(
            t,
            credential,
            "GET",
            "/v1/images?type=system&architecture=x86&status=available&per_page=50",
            None,
        )?;
        Ok(v["images"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|i| {
                        Some(MachineImage {
                            slug: i["name"].as_str()?.to_string(),
                            distribution: i["os_flavor"].as_str().unwrap_or("").to_string(),
                            name: i["description"].as_str().unwrap_or("").to_string(),
                            amd64: i["architecture"].as_str() == Some("x86"),
                        })
                    })
                    .collect()
            })
            .unwrap_or_default())
    }

    fn regions(&self, t: &dyn Transport, credential: &str) -> Result<Vec<Region>, String> {
        let v = self.ask(t, credential, "GET", "/v1/locations", None)?;
        Ok(v["locations"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|l| {
                        let city = l["city"].as_str().unwrap_or("");
                        let country = l["country"].as_str().unwrap_or("");
                        Some(Region {
                            slug: l["name"].as_str()?.to_string(),
                            name: match l["description"].as_str() {
                                Some(d) if !d.is_empty() => format!("{d} ({country})"),
                                _ => format!("{city} ({country})"),
                            },
                            // **Hetzner states availability per server
                            // type, not per location** (each type lists
                            // the locations it is offered in), so a
                            // location is offered and the size listing is
                            // where a choice narrows
                            available: true,
                        })
                    })
                    .collect()
            })
            .unwrap_or_default())
    }

    fn sizes(&self, t: &dyn Transport, credential: &str) -> Result<Vec<Size>, String> {
        let v = self.ask(t, credential, "GET", "/v1/server_types?per_page=50", None)?;
        Ok(v["server_types"]
            .as_array()
            .map(|a| {
                a.iter()
                    // an architecture this flow's image does not run on,
                    // and a type being withdrawn, are both listed: a
                    // chooser offering either offers a launch that fails
                    .filter(|s| s["architecture"].as_str() == Some("x86"))
                    .filter(|s| {
                        s["deprecated"].as_bool() != Some(true) && !s["deprecation"].is_object()
                    })
                    .filter_map(|s| {
                        // where it is offered now, from the type's own
                        // list; the prices' locations where it carries
                        // none
                        let regions: Vec<String> = s["locations"]
                            .as_array()
                            .map(|ls| {
                                ls.iter()
                                    .filter(|l| l["available"].as_bool() != Some(false))
                                    .filter_map(|l| l["name"].as_str().map(String::from))
                                    .collect()
                            })
                            .filter(|r: &Vec<String>| !r.is_empty())
                            .or_else(|| {
                                s["prices"]
                                    .as_array()
                                    .map(|ps| ps.iter().filter_map(l_name).collect())
                            })
                            .unwrap_or_default();
                        // the net monthly price, as a string of euros, at
                        // the cheapest location it is offered in
                        let monthly = s["prices"]
                            .as_array()
                            .map(|ps| {
                                ps.iter()
                                    .filter_map(|p| p["price_monthly"]["net"].as_str())
                                    .filter_map(|n| n.parse::<f64>().ok())
                                    .fold(f64::INFINITY, f64::min)
                            })
                            .filter(|m| m.is_finite())
                            .unwrap_or(0.0);
                        Some(Size {
                            slug: s["name"].as_str()?.to_string(),
                            // gigabytes, and a float: 0.5 is a size
                            // Hetzner has sold
                            memory_mb: (s["memory"].as_f64().unwrap_or(0.0) * 1024.0).round()
                                as u64,
                            vcpus: s["cores"].as_f64().unwrap_or(0.0).round() as u64,
                            monthly,
                            regions,
                        })
                    })
                    .collect()
            })
            .unwrap_or_default())
    }

    fn launch(
        &self,
        t: &dyn Transport,
        credential: &str,
        plan: &Plan,
        name: &str,
        user_data: &str,
    ) -> Result<Launched, String> {
        let image = match &plan.machine_image {
            Some(i) => i.clone(),
            None => newest_debian(&self.machine_images(t, credential)?).ok_or_else(|| {
                "Hetzner lists no Debian image to this token: a token with Read alone cannot read \
                 them"
                    .to_string()
            })?,
        };
        let body = json!({
            "name": name,
            "location": plan.region,
            "server_type": plan.size,
            "image": image,
            "start_after_create": true,
            "user_data": user_data,
            "public_net": { "enable_ipv4": true, "enable_ipv6": false },
            "labels": { "rhtn": "" },
        });
        let v = self.ask(
            t,
            credential,
            "POST",
            "/v1/servers",
            Some(&body.to_string()),
        )?;
        let id = v["server"]["id"]
            .as_u64()
            .ok_or("the answer named no server id")?;
        Ok(Launched { id: id.to_string() })
    }

    fn standing(&self, t: &dyn Transport, credential: &str, id: &str) -> Result<Standing, String> {
        let v = self.ask(t, credential, "GET", &format!("/v1/servers/{id}"), None)?;
        let s = &v["server"];
        let status = s["status"].as_str().unwrap_or("unknown").to_string();
        Ok(Standing {
            active: status == "running",
            ipv4: s["public_net"]["ipv4"]["ip"]
                .as_str()
                .filter(|ip| !ip.is_empty())
                .map(String::from),
            status,
        })
    }

    fn destroy(&self, t: &dyn Transport, credential: &str, id: &str) -> Result<(), String> {
        self.ask(t, credential, "DELETE", &format!("/v1/servers/{id}"), None)?;
        Ok(())
    }
}

/// A price row's location, where it names one.
fn l_name(p: &Value) -> Option<String> {
    p["location"].as_str().map(String::from)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    /// A transport that answers from a script and keeps what it was asked.
    struct Scripted {
        answers: RefCell<Vec<(u16, String)>>,
        asked: RefCell<Vec<(String, String, String)>>,
    }

    impl Scripted {
        fn new(answers: Vec<(u16, &str)>) -> Scripted {
            Scripted {
                answers: RefCell::new(
                    answers
                        .into_iter()
                        .map(|(s, b)| (s, b.to_string()))
                        .rev()
                        .collect(),
                ),
                asked: RefCell::new(Vec::new()),
            }
        }
    }

    impl Transport for Scripted {
        fn exchange(
            &self,
            method: &str,
            url: &str,
            headers: &[(&str, &str)],
            body: Option<&str>,
        ) -> Result<(u16, String), String> {
            let auth = headers
                .iter()
                .find(|(k, _)| *k == "Authorization")
                .map(|(_, v)| v.to_string())
                .unwrap_or_default();
            self.asked.borrow_mut().push((
                format!("{method} {url}"),
                auth,
                body.unwrap_or("").to_string(),
            ));
            self.answers
                .borrow_mut()
                .pop()
                .ok_or("no answer scripted".to_string())
        }
    }

    // acceptance: PRT-08
    // functional: OPS-030
    /// **The machine a node moves to takes the host key its operator's
    /// client minted**, and makes none of its own: the sender pins that
    /// key, so a key generated on first boot would be one it refuses.
    #[test]
    fn a_minted_host_key_is_what_the_machine_takes() {
        let k = rhtn_crypto::ssh::HostControlKey::from_seed_named(&[8u8; 32], "rhtn-host");
        let public = rhtn_crypto::ssh::public_line_bare(&k.public_bytes);
        let section = host_key_section(&k.private_key, &public);
        assert!(
            section.starts_with("ssh_deletekeys: true\nssh_genkeytypes: []\nssh_keys:\n"),
            "{section}"
        );
        assert!(
            section.contains("  ed25519_private: |\n    -----BEGIN OPENSSH PRIVATE KEY-----\n"),
            "{section}"
        );
        assert!(
            section.contains("    -----END OPENSSH PRIVATE KEY-----\n"),
            "{section}"
        );
        assert!(
            section.ends_with(&format!("  ed25519_public: {public}\n")),
            "{section}"
        );
        // every private line is inside the block, none at the margin
        let block: Vec<&str> = section
            .lines()
            .skip_while(|l| !l.starts_with("  ed25519_private"))
            .skip(1)
            .take_while(|l| !l.starts_with("  ed25519_public"))
            .collect();
        assert!(
            !block.is_empty() && block.iter().all(|l| l.starts_with("    ")),
            "{block:?}"
        );
        // and it follows the script as a top-level key
        let script =
            user_data("82a301", "tok", &Image::default(), QUIC_PORT, None, None) + &section;
        assert!(script.starts_with("#cloud-config\n"));
        assert_eq!(script.matches("\nssh_keys:\n").count(), 1);
    }

    // functional: OPS-031
    #[test]
    fn the_configuration_and_the_script_carry_what_the_instance_needs_and_no_seed() {
        let token = "ab".repeat(32);
        let conf = node_config(&token, QUIC_PORT);
        assert!(conf.contains(&format!("token = \"{token}\"")));
        assert!(conf.contains("listen = \"0.0.0.0:7431\""));
        // **the surface is a socket in the node's own state, and no
        // port** [author, 2026-11-27]: reached over the machine's ssh
        assert!(conf.contains("listen = \"/var/lib/rhtn/admin.sock\""));
        assert!(!conf.contains("7449"), "{conf}");
        // **a launched instance can host a package**: the hosting file and
        // the state directory are named, so installing one is an entry
        // written and a re-read rather than a reprovisioning
        assert!(conf.contains("resources = \"/var/lib/rhtn/hosting\""));
        assert!(conf.contains("state = \"/var/lib/rhtn/state\""));
        // one member's queue is capped at the figure the sizing is worked from
        assert!(conf.contains("queue-cap = 268435456\n"), "{conf}");
        // **and it can ask its own host to start one** [author,
        // 2026-11-02]: the loopback the `--network=host` run below shares
        // with the machine, which is what `rhtn_daemon::runner` opens a
        // session to with the key an install carries
        assert!(conf.contains("host-shell = \"127.0.0.1:22\""), "{conf}");
        let image = Image {
            registry: "reg.example/x".into(),
            tag: "abc123".into(),
        };
        let script = user_data("82a301", &token, &image, QUIC_PORT, None, None);
        assert!(script.starts_with("#cloud-config\n"));
        assert!(script.contains("  - podman\n"));
        assert!(script.contains(&format!("      token = \"{token}\"")));
        assert!(script.contains("      82a301\n"));
        assert!(script.contains("chown -R 10001:10001 /var/lib/rhtn"));
        assert!(
            script.contains("- path: /var/lib/rhtn/hosting\n"),
            "{script}"
        );
        assert!(script.contains("mkdir -p /var/lib/rhtn/state"), "{script}");
        // **no key, no authorized_keys**: a launch that installed an empty
        // one would leave a file saying something it does not mean
        assert!(!script.contains("authorized_keys"), "{script}");

        // **and the operator's own way in where they have a key**: the
        // line as `authorized_keys` takes it, and the directory it wants
        let keyed = user_data(
            "82a301",
            &token,
            &image,
            QUIC_PORT,
            Some("ssh-ed25519 AAAAC3Nza... rhtn-host-control"),
            None,
        );
        assert!(
            keyed.contains("  - path: /root/.ssh/authorized_keys\n"),
            "{keyed}"
        );
        assert!(
            keyed.contains("      ssh-ed25519 AAAAC3Nza... rhtn-host-control\n"),
            "{keyed}"
        );
        assert!(keyed.contains("chmod 0700 /root/.ssh"), "{keyed}");
        // **no runner where no runner key is installed**: the program and
        // the key that may run it arrive together or not at all
        assert!(!keyed.contains("rhtn-package-runner"), "{keyed}");

        // **and both keys with the runner**, the operator's as a shell and
        // the instance's bound to the one program [author, 2026-11-02]
        let id = rhtn_crypto::SigningIdentity::from_seeds(&[4u8; 32], &[5u8; 32]);
        let control = id.host_control_key();
        let runner = id.host_runner_key();
        let both = user_data(
            "82a301",
            &token,
            &image,
            QUIC_PORT,
            Some(&control.public_line),
            Some(&runner.restricted_line()),
        );
        assert!(
            both.contains(&format!("     {}\n", control.public_line)),
            "{both}"
        );
        assert!(
            both.contains("     command=\"/usr/local/bin/rhtn-package-runner\""),
            "{both}"
        );
        // the runner's own text lands beside them, indented into the block
        assert!(
            both.contains("- path: /usr/local/bin/rhtn-package-runner\n"),
            "{both}"
        );
        assert!(both.contains("permissions: '0755'"), "{both}");
        assert!(
            both.contains(
                "     #  rhtn-package-runner -- the one program an instance may run on its host."
            ),
            "the runner's own words are carried verbatim"
        );
        // and no line of it escapes the block, which is what a stray
        // unindented line would do to the whole configuration
        for line in both.lines() {
            assert!(
                line.is_empty()
                    || line.starts_with(' ')
                    || line.starts_with("#cloud-config")
                    || line.ends_with(':')
                    || line.starts_with("package_update")
                    || line.starts_with("package_upgrade")
                    || line.starts_with("ssh_pwauth"),
                "a line of the script is outside its block: {line:?}"
            );
        }
        // the seed is in none of it, keyed or not
        assert!(!both.contains("seed"));
        // **and nothing stands between the key and a shell**: a provider
        // that sets an expired root password would block the first
        // key-authenticated command before it ran (found on the bench,
        // 2026-11-02), and a password is not a second way in
        for both in [&script, &keyed] {
            assert!(both.contains("ssh_pwauth: false\n"), "{both}");
            assert!(both.contains("chpasswd:\n  expire: false\n"), "{both}");
            // **and the provider's own expiry cleared, which is the half
            // that was missing** [2026-11-02]: `chpasswd.expire` governs
            // only a password cloud-init set, and the provider's is
            // written outside its view — so the shadow file is where it
            // has to be undone, and first, before anything else the
            // machine does needs a shell
            let cleared = format!("  - {CLEAR_EXPIRY}\n");
            assert!(both.contains(&cleared), "{both}");
            let runcmd = both.find("runcmd:\n").expect("a runcmd block");
            assert!(
                both[runcmd..].starts_with(&format!("runcmd:\n{cleared}")),
                "the expiry is cleared before anything else runs: {both}"
            );
        }
        // the seed is in none of it, keyed or not
        assert!(!keyed.contains("seed"));
        // **and the machine takes its security updates by itself**
        // [author, 2026-11-20], keyed or not: the lists refreshed, what
        // the image shipped upgraded, the service among the packages, and
        // its periodic run turned on among the commands run once, which
        // come after the packages are installed
        for s in [&script, &keyed, &both] {
            assert!(s.contains("\npackage_update: true\n"), "{s}");
            assert!(s.contains("\npackage_upgrade: true\n"), "{s}");
            assert!(
                s.contains("packages:\n  - podman\n  - unattended-upgrades\n"),
                "{s}"
            );
            let runcmd = s.find("runcmd:\n").expect("a runcmd block");
            assert!(
                s[runcmd..].contains(&format!("  - {ENABLE_SECURITY_UPDATES}\n")),
                "{s}"
            );
        }
        assert!(
            ENABLE_SECURITY_UPDATES
                .contains("unattended-upgrades/enable_auto_updates boolean true")
        );
        assert!(ENABLE_SECURITY_UPDATES.contains("dpkg-reconfigure -f noninteractive"));
        // functional: OPS-033 -- the filesystem allows sealing, before the
        // node is started and without stopping anything where it cannot
        for s in [&script, &keyed, &both] {
            let runcmd = s.find("runcmd:\n").expect("a runcmd block");
            let sealing = s[runcmd..]
                .find(&format!("  - {ENABLE_SEALING}\n"))
                .expect("sealing is enabled");
            assert!(
                sealing < s[runcmd..].find(FIRST_BOOT_PATH).expect("the node"),
                "{s}"
            );
        }
        assert!(
            ENABLE_SEALING.starts_with("tune2fs -O encrypt ")
                && ENABLE_SEALING.ends_with("|| true")
        );
        // **the node is fetched and started by the first-boot program**
        // [author, 2026-11-28], the last thing the machine runs once, with
        // the image named: the program installed, and its record's first
        // line written before any package is installed
        assert!(
            script.ends_with("  - /usr/local/bin/rhtn-first-boot reg.example/x/rhtnd:abc123\n"),
            "{script}"
        );
        assert!(
            script.contains("  - path: /usr/local/bin/rhtn-first-boot\n    permissions: '0755'\n"),
            "{script}"
        );
        assert!(
            script.contains(
                "  - path: /var/lib/rhtn-boot/status\n    permissions: '0644'\n    content: |\n      installing-engine\n"
            ),
            "{script}"
        );
        assert!(
            script.contains("      -v /var/lib/rhtn:/var/lib/rhtn \"$IMAGE\""),
            "{script}"
        );
        assert!(!script.contains("seed"));
    }

    // functional: OPS-037
    #[test]
    fn a_refused_credential_is_said_as_one_and_any_other_refusal_is_left_as_worded() {
        let expired = credential_said("Hetzner answered 401: unable to authenticate").unwrap();
        assert!(
            expired.starts_with("Hetzner no longer accepts this token"),
            "{expired}"
        );
        assert!(expired.contains("Make a new one"), "{expired}");
        let narrow = credential_said("DigitalOcean answered 403: You are not authorized").unwrap();
        assert!(
            narrow.starts_with("DigitalOcean accepted this token"),
            "{narrow}"
        );
        // with no words of the provider's after the status
        assert!(credential_said("DigitalOcean answered 401").is_some());
        // a refusal about the request, a transport failure, and text that
        // is not a provider's refusal at all
        for other in [
            "DigitalOcean answered 422: region is unavailable",
            "Hetzner answered 500",
            "no route to host",
            "",
            "DigitalOcean answered: nothing",
        ] {
            assert_eq!(credential_said(other), None, "{other:?}");
        }
    }

    // acceptance: PRT-08
    #[test]
    fn a_launch_posts_the_plan_and_reads_the_id_and_the_address_once_active() {
        let t = Scripted::new(vec![
            (
                200,
                r#"{"images":[{"slug":"ubuntu-24-04-x64","distribution":"Ubuntu","name":"24.04 LTS x64"},{"slug":"debian-12-x64","distribution":"Debian","name":"12 x64"},{"slug":"debian-13-x64","distribution":"Debian","name":"13 x64"},{"slug":"debian-13-arm64","distribution":"Debian","name":"13 arm64"}]}"#,
            ),
            (
                202,
                r#"{"droplet":{"id":123456,"name":"rhtn-1","status":"new"}}"#,
            ),
            (
                200,
                r#"{"droplet":{"id":123456,"status":"active","networks":{"v4":[{"ip_address":"10.0.0.2","type":"private"},{"ip_address":"203.0.113.9","type":"public"}]}}}"#,
            ),
        ]);
        let d = DigitalOcean {
            base: "http://api.test".into(),
        };
        let got = d
            .launch(
                &t,
                "tok",
                &Plan::new("nyc3", "s-1vcpu-1gb"),
                "rhtn-1",
                "#cloud-config\n",
            )
            .unwrap();
        assert_eq!(got.id, "123456");
        let s = d.standing(&t, "tok", "123456").unwrap();
        assert!(s.active);
        assert_eq!(s.ipv4.as_deref(), Some("203.0.113.9"));
        let asked = t.asked.borrow();
        // the machine image is the provider's newest Debian, asked for
        // rather than named
        assert_eq!(
            asked[0].0,
            "GET http://api.test/v2/images?type=distribution&per_page=200"
        );
        assert_eq!(asked[1].0, "POST http://api.test/v2/droplets");
        assert_eq!(asked[1].1, "Bearer tok");
        let sent: Value = serde_json::from_str(&asked[1].2).unwrap();
        assert_eq!(sent["region"], "nyc3");
        assert_eq!(sent["size"], "s-1vcpu-1gb");
        assert_eq!(sent["image"], "debian-13-x64");
        assert_eq!(sent["user_data"], "#cloud-config\n");
        assert_eq!(asked[2].0, "GET http://api.test/v2/droplets/123456");
    }

    #[test]
    fn a_named_machine_image_is_sent_as_named_and_no_debian_is_a_refusal_with_the_scope_said() {
        let t = Scripted::new(vec![(
            202,
            r#"{"droplet":{"id":7,"name":"rhtn-1","status":"new"}}"#,
        )]);
        let d = DigitalOcean {
            base: "http://api.test".into(),
        };
        let mut plan = Plan::new("nyc3", "s-1vcpu-1gb");
        plan.machine_image = Some("debian-12-x64".into());
        d.launch(&t, "tok", &plan, "rhtn-1", "#cloud-config\n")
            .unwrap();
        {
            let asked = t.asked.borrow();
            assert_eq!(asked[0].0, "POST http://api.test/v2/droplets");
            let sent: Value = serde_json::from_str(&asked[0].2).unwrap();
            assert_eq!(sent["image"], "debian-12-x64");
        }

        let t = Scripted::new(vec![(
            200,
            r#"{"images":[{"slug":"ubuntu-24-04-x64","distribution":"Ubuntu","name":"24.04"}]}"#,
        )]);
        let e = d
            .launch(
                &t,
                "tok",
                &Plan::new("nyc3", "s-1vcpu-1gb"),
                "rhtn-1",
                "#cloud-config\n",
            )
            .unwrap_err();
        assert!(e.contains("image: read"), "{e}");
        assert_eq!(newest_debian(&[]), None);
    }

    // acceptance: PRT-08
    /// **Hetzner, in its own dialect** (`Hetzner`): gigabytes of memory,
    /// a price as a string of euros per location, an architecture as a
    /// field, and a server type listed where it is no longer offered.
    #[test]
    fn hetzners_regions_and_sizes_parse_out_of_its_own_spellings() {
        let t = Scripted::new(vec![
            (
                200,
                r#"{"locations":[{"id":1,"name":"fsn1","description":"Falkenstein DC Park 1","country":"DE","city":"Falkenstein","network_zone":"eu-central"},{"id":4,"name":"ash","description":"","country":"US","city":"Ashburn, VA","network_zone":"us-east"}]}"#,
            ),
            (
                200,
                r#"{"server_types":[
                    {"name":"cx22","cores":2,"memory":4.0,"architecture":"x86","deprecated":false,
                     "prices":[{"location":"fsn1","price_monthly":{"net":"4.5900000000","gross":"5.46"}},
                               {"location":"ash","price_monthly":{"net":"5.9900000000","gross":"5.99"}}],
                     "locations":[{"name":"fsn1","available":true},{"name":"ash","available":false}]},
                    {"name":"cax11","cores":2,"memory":4.0,"architecture":"arm","deprecated":false,
                     "prices":[{"location":"fsn1","price_monthly":{"net":"3.7900000000"}}],
                     "locations":[{"name":"fsn1","available":true}]},
                    {"name":"cx11","cores":1,"memory":2.0,"architecture":"x86","deprecated":false,
                     "deprecation":{"unavailable_after":"2026-01-01T00:00:00+00:00","announced":"2025-07-01T00:00:00+00:00"},
                     "prices":[{"location":"fsn1","price_monthly":{"net":"2.8900000000"}}],
                     "locations":[{"name":"fsn1","available":true}]},
                    {"name":"cpx11","cores":2,"memory":0.5,"architecture":"x86",
                     "prices":[{"location":"fsn1","price_monthly":{"net":"3.4900000000"}}]}
                ]}"#,
            ),
        ]);
        let h = Hetzner {
            base: "http://api.test".into(),
        };
        let regions = h.regions(&t, "tok").unwrap();
        assert_eq!(regions.len(), 2);
        assert_eq!(regions[0].slug, "fsn1");
        assert_eq!(regions[0].name, "Falkenstein DC Park 1 (DE)");
        assert_eq!(
            regions[1].name, "Ashburn, VA (US)",
            "a location with no description is named by its city"
        );
        assert!(
            regions.iter().all(|r| r.available),
            "availability is a server type's, per location"
        );

        let sizes = h.sizes(&t, "tok").unwrap();
        let slugs: Vec<&str> = sizes.iter().map(|s| s.slug.as_str()).collect();
        assert_eq!(
            slugs,
            vec!["cx22", "cpx11"],
            "the arm type and the one being withdrawn are not offered"
        );
        assert_eq!(sizes[0].memory_mb, 4096, "gigabytes, stated as such");
        assert_eq!(sizes[0].vcpus, 2);
        assert_eq!(
            sizes[0].monthly, 4.59,
            "the cheapest location's net price, read from its string"
        );
        assert_eq!(
            sizes[0].regions,
            vec!["fsn1".to_string()],
            "where it is offered now, not where it is priced"
        );
        assert_eq!(sizes[1].memory_mb, 512, "half a gigabyte is a size");
        assert_eq!(
            sizes[1].regions,
            vec!["fsn1".to_string()],
            "a type carrying no locations falls back to its prices'"
        );
        let asked = t.asked.borrow();
        assert_eq!(asked[0].1, "Bearer tok");
        assert!(asked[1].0.contains("/v1/server_types"), "{:?}", asked[1].0);
    }

    // acceptance: PRT-08
    #[test]
    fn a_hetzner_launch_posts_its_own_spelling_and_reads_the_address_once_running() {
        let t = Scripted::new(vec![
            (
                200,
                r#"{"images":[{"name":"debian-12","description":"Debian 12","os_flavor":"debian","os_version":"12","architecture":"x86","status":"available"},{"name":"debian-13","description":"Debian 13","os_flavor":"debian","os_version":"13","architecture":"x86","status":"available"},{"name":"ubuntu-24.04","description":"Ubuntu 24.04","os_flavor":"ubuntu","architecture":"x86","status":"available"}]}"#,
            ),
            (
                201,
                r#"{"server":{"id":987654,"status":"initializing","public_net":{"ipv4":null}},"action":{"id":1,"status":"running"}}"#,
            ),
            (
                200,
                r#"{"server":{"id":987654,"status":"running","public_net":{"ipv4":{"id":2,"ip":"203.0.113.40","blocked":false}}}}"#,
            ),
            (
                200,
                r#"{"action":{"id":3,"command":"delete_server","status":"running"}}"#,
            ),
        ]);
        let h = Hetzner {
            base: "http://api.test".into(),
        };
        let got = h
            .launch(
                &t,
                "tok",
                &Plan::new("fsn1", "cx22"),
                "rhtn-1",
                "#cloud-config\n",
            )
            .unwrap();
        assert_eq!(got.id, "987654");
        let s = h.standing(&t, "tok", "987654").unwrap();
        assert!(s.active, "`running` is what this flow waits for");
        assert_eq!(s.ipv4.as_deref(), Some("203.0.113.40"));
        h.destroy(&t, "tok", "987654").unwrap();

        let asked = t.asked.borrow();
        assert!(
            asked[0]
                .0
                .contains("/v1/images?type=system&architecture=x86"),
            "the images are asked for this flow's architecture: {:?}",
            asked[0].0
        );
        assert_eq!(asked[1].0, "POST http://api.test/v1/servers");
        let sent: Value = serde_json::from_str(&asked[1].2).unwrap();
        assert_eq!(sent["location"], "fsn1", "a location, not a region");
        assert_eq!(sent["server_type"], "cx22", "a server type, not a size");
        assert_eq!(
            sent["image"], "debian-13",
            "the newest Debian the provider offers, in the provider's own spelling"
        );
        assert_eq!(sent["start_after_create"], true);
        assert_eq!(sent["public_net"]["enable_ipv4"], true);
        assert_eq!(sent["public_net"]["enable_ipv6"], false);
        assert_eq!(sent["user_data"], "#cloud-config\n");
        assert_eq!(asked[2].0, "GET http://api.test/v1/servers/987654");
        assert_eq!(asked[3].0, "DELETE http://api.test/v1/servers/987654");
    }

    #[test]
    fn a_hetzner_refusal_carries_its_own_words() {
        let t = Scripted::new(vec![(
            401,
            r#"{"error":{"code":"unauthorized","message":"unable to authenticate"}}"#,
        )]);
        let h = Hetzner {
            base: "http://api.test".into(),
        };
        let e = h.regions(&t, "nope").unwrap_err();
        assert_eq!(e, "Hetzner answered 401: unable to authenticate");
    }

    #[test]
    fn the_newest_debian_is_found_in_either_providers_spelling_and_never_for_another_machine() {
        let image = |slug: &str, dist: &str, amd64: bool| MachineImage {
            slug: slug.into(),
            distribution: dist.into(),
            name: slug.into(),
            amd64,
        };
        // DigitalOcean's spelling, with an arm image beside it
        let d = vec![
            image("debian-12-x64", "Debian", true),
            image("debian-13-x64", "Debian", true),
            image("debian-14-arm64", "Debian", false),
            image("ubuntu-24-04-x64", "Ubuntu", true),
        ];
        assert_eq!(newest_debian(&d).as_deref(), Some("debian-13-x64"));
        // Hetzner's
        let h = vec![
            image("debian-12", "debian", true),
            image("debian-13", "debian", true),
            image("debian-13", "debian", false),
            image("ubuntu-24.04", "ubuntu", true),
        ];
        assert_eq!(newest_debian(&h).as_deref(), Some("debian-13"));
        assert_eq!(newest_debian(&[]), None);
        assert_eq!(
            newest_debian(&[image("debian-13", "debian", false)]),
            None,
            "an image this flow's machines cannot run is not a candidate"
        );
    }

    // acceptance: PRT-08
    #[test]
    fn the_token_page_is_the_providers_own_and_the_steps_name_the_scopes_the_launch_needs() {
        let p = provider("digitalocean").unwrap();
        assert!(
            p.token_page()
                .starts_with("https://cloud.digitalocean.com/")
        );
        let steps = p.token_walkthrough().join(" ");
        for scope in [
            "droplet: create, read and delete",
            "image: read",
            "regions: read",
            "sizes: read",
        ] {
            assert!(steps.contains(scope), "{scope}");
        }
        assert!(steps.contains("paste"));
    }

    #[test]
    fn regions_and_sizes_parse_and_a_refusal_carries_the_providers_words() {
        let t = Scripted::new(vec![
            (
                200,
                r#"{"regions":[{"slug":"nyc3","name":"New York 3","available":true},{"slug":"x","name":"gone","available":false}]}"#,
            ),
            (
                200,
                r#"{"sizes":[{"slug":"s-1vcpu-1gb","memory":1024,"vcpus":1,"price_monthly":6.0,"regions":["nyc3"],"available":true},{"slug":"old","available":false}]}"#,
            ),
            (
                401,
                r#"{"id":"unauthorized","message":"Unable to authenticate you"}"#,
            ),
        ]);
        let d = DigitalOcean::default();
        let regions = d.regions(&t, "tok").unwrap();
        assert_eq!(
            regions.iter().map(|r| r.slug.as_str()).collect::<Vec<_>>(),
            ["nyc3", "x"]
        );
        let sizes = d.sizes(&t, "tok").unwrap();
        assert_eq!(sizes.len(), 1);
        assert_eq!(sizes[0].memory_mb, 1024);
        let e = d.regions(&t, "bad").unwrap_err();
        assert!(
            e.contains("401") && e.contains("Unable to authenticate you"),
            "{e}"
        );
    }

    /// **The node's run arguments live in two places and must agree**
    /// [2026-11-04]. `cloud-init` creates the node container at launch;
    /// `package-runner.sh`'s `node-upgrade` recreates it on a new image,
    /// which is how a node is upgraded without losing the address its
    /// operator does not own. If the two drifted, an upgrade would quietly
    /// hand the node a different machine: no state volume, or a network
    /// mode that closes its ports.
    #[test]
    fn the_runner_recreates_the_node_with_the_arguments_cloud_init_used() {
        let script = PACKAGE_RUNNER;
        for arg in [
            "--name \"$RHTN_UP_NODE\"",
            "--restart=always",
            "--network=host",
            "-v /var/lib/rhtn:/var/lib/rhtn",
        ] {
            assert!(
                script.contains(arg),
                "node-upgrade must carry {arg}, as cloud-init does"
            );
        }
        // and the cloud-init line itself still carries them, so this test
        // fails if either side moves
        let image = Image {
            registry: "reg.example/x".into(),
            tag: "abc123".into(),
        };
        let user_data = user_data("82a301", "tok", &image, QUIC_PORT, None, None);
        for arg in [
            "--name rhtnd",
            "--restart=always",
            "--network=host",
            "-v /var/lib/rhtn:/var/lib/rhtn",
        ] {
            assert!(user_data.contains(arg), "cloud-init must carry {arg}");
        }
        // **the pull precedes the removal**: a machine whose node was
        // removed before an image was in hand has no node and no shell
        let up = script.split("node-upgrade)").nth(1).expect("the verb");
        let pull = up.find("pull \"$image\"").expect("it pulls");
        let rm = up.find("rm -f").expect("it removes");
        assert!(pull < rm, "the pull must come before any removal");
    }
}
