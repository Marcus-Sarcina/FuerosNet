//! The operator's configuration: what a node cannot derive and must be told.
//!
//! Every field is something the crates beneath need and no document
//! supplies — where the identity lives, what the node serves on, and the
//! bounds that are the operator's to choose (`infra-client-requirements.md`
//! §1).  Nothing here is protocol: a field that could be derived from the
//! topology would be a second source of truth for it.
//!
//! **The format is TOML** [author, 2026-09-14].  The line-oriented
//! placeholder this replaced could not repeat a key, which is why the
//! packages a node hosts had to live in a file of their own, and its
//! positional values had nowhere to put a name: `allowance`, `upstream`
//! and the resource limits were each a small parser over a string.  They
//! are tables now.
//!
//! **It is strict, for the same reason the HTTP boundary is.** An unknown
//! key, a repeated key, a missing one or a value that does not parse is an
//! error naming its line. An operator who misspells a key is told, rather
//! than served a default they did not choose — and TOML's own message
//! lists the keys it expected, which the placeholder's could not.
//!
//! **What is validated here is what a document fixes or a wire refuses**,
//! never what deserialising already settled: the heartbeat's range, an
//! allowance that would serve nobody, a keyhash's form, and an ingestion
//! boundary that must be named rather than guessed.  Each of those carries
//! the line it was written on, because the fields they check are read
//! through [`toml::Spanned`].

use rhtn_archive::Keyhash;
use rhtn_node::resolution::Ingestion;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use toml::Spanned;

/// A node's configuration as its operator writes it.
///
/// There is no `Default`: a default listen address or queue cap would be a
/// policy choice made by omission, and the operator's obligations are
/// stated as choices (`infra-client-requirements.md` §1).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Config {
    /// Where the node's signing identity is read from, where the node
    /// holds its seed.  It is never generated on start: a node that mints
    /// a key when the file is missing serves under an identity nobody has
    /// adopted, and its operator would not know.  **Absent for an
    /// instance** (design §23.3), which holds a delegated credential and
    /// no seed: then `operator`, `transport_key` and `delegations` are
    /// what it runs on.
    pub identity: Option<PathBuf>,
    /// The operator's `KeyMaterial`, hex, where the node runs delegated:
    /// the identity it speaks as, and what its credentials verify under.
    pub operator: Option<PathBuf>,
    /// Where the instance's own transport keypair is kept (the 32-byte
    /// seed, and its public half beside it as `.pub`).  Minted on the
    /// instance when absent, and only the public half ever leaves it
    /// (`infra-client-requirements.md` §7).
    pub transport_key: Option<PathBuf>,
    /// A directory of credentials the operator's client signed over that
    /// key, one delegation per file, read at start and on every tick: the
    /// run (`wire-format.md` §8.2).
    pub delegations: Option<PathBuf>,
    /// This node's endpoint record, signed by the operator's identity on
    /// the operator's client, given as configuration since an instance
    /// mints none (`infra-client-requirements.md` §4.4).
    pub endpoint_record: Option<PathBuf>,
    /// This node's anchor entry, likewise operator-signed.
    pub anchor_entry: Option<PathBuf>,
    /// **Other subnets' anchor entries the operator holds out of band**
    /// [2026-11-15]: a directory, one entry per file, each offered to the
    /// anchor table at start as a gossiped one would be and under the
    /// same ingestion model (`infra-client-requirements.md` §4.1 keeps
    /// the table for starting points *not* learned out of band; these
    /// are the ones that were).  Absent, or a directory not there yet,
    /// seeds nothing.
    pub anchors: Option<PathBuf>,
    /// The standing acknowledgement policy (design §11.2.1,
    /// `infra-client-requirements.md` §10.1): true acknowledges every
    /// adoption under one of this node's subordinates as it is stored;
    /// absent or false issues none.  A default of none, not a rule.
    pub acknowledge: bool,
    /// The address the node serves QUIC on and answers STUN Binding
    /// requests at (`infra-client-requirements.md` §7, design §14.1.1).
    pub listen: SocketAddr,
    /// The patron this node attaches to, and where to reach it.  Absent at
    /// a root, which attaches to nobody.
    pub upstream: Option<(Keyhash, Vec<SocketAddr>)>,
    /// The out-of-band surface this instance's operator reaches it over,
    /// where they asked for one ([`crate::administration`]): absent means
    /// an operator who will put the run and the records in place by
    /// whatever means they reach the host with, which
    /// `infra-client-requirements.md` §8.2 leaves to them.
    pub administration: Option<Administration>,
    /// Where this node takes envelopes for the instances it hosts from
    /// other nodes ([`crate::federation`]), where the operator opened
    /// one; absent, envelopes for instances here arrive by hand at the
    /// administration surface and envelopes for instances elsewhere wait.
    pub federation: Option<Federation>,
    /// Where the queue's directory store lives, so what was accepted
    /// survives a restart (`infra-client-requirements.md` §2).
    pub queue: PathBuf,
    /// The cap on one recipient's queue, above which the newest is refused
    /// and its sender told (`infra-client-requirements.md` §2, design
    /// §14.1.6).  Absent is uncapped.
    pub queue_cap: Option<usize>,
    /// How long a delivered message is kept from its first delivery, in
    /// seconds: thirty days as shipped and each node's own (design
    /// §14.1.6, §21.1.1).
    pub delivered_retention_secs: u64,
    /// How often a recipient's node key is replaced, and how long the key
    /// before is taken after, in seconds: one day and thirty as shipped,
    /// the node's own (design §14.2.4.3, §21.1.1).
    pub node_keys: rhtn_node::node_keys::NodeKeyConfig,
    /// The bound on the board's queue, in bytes counted in blocks: 100 MB
    /// as shipped and the operator's to set
    /// (`infra-client-requirements.md` §13).
    pub board_queue: usize,
    /// The heartbeat interval this node advertises, in seconds
    /// (`wire-format.md` §8.2 fixes the range at 1 to 3600).
    pub heartbeat_secs: u64,
    /// Seconds between periodic replays to siblings and the patron
    /// (`wire-format.md` §10.1.3's second repair path).
    ///
    /// **The operator's number, like the heartbeat's.** §10.1.3 asks for
    /// the replay and states no interval, because what it costs and what
    /// it is worth are facts about one deployment. Absent, the default
    /// below; zero turns it off, which is an operator saying its links do
    /// not lose frames.
    pub reconcile_secs: u64,
    /// How this node takes anchor entries it did not verify itself
    /// (`infra-client-requirements.md` §4.1).
    pub ingestion: Ingestion,
    /// How many requests one peer may make in a window, and how long the
    /// window is in seconds.  The values are the operator's.
    pub request_allowance: (u32, u64),
    /// Where the node keys, the profiles and the wake endpoints are kept: a
    /// node key's private half is held while a message sealed to it is
    /// queued, so a restart must not lose it (`wire-format.md` §7.8), and
    /// nor may it lose a doorbell (`infra-client-requirements.md` §6.1).
    pub keys: PathBuf,
    /// Where the topology store is kept: it is this node's seen-set, and a
    /// node that forgets it replays a forwarding wave
    /// (`infra-client-requirements.md` §4.3).
    pub topology: PathBuf,
    /// Where this node's own archive is kept.
    ///
    /// **Not the topology store, and not derived from it** [author,
    /// 2026-09-13].  The store holds what this node accepted about others
    /// and its horizon bounds it; the archive is this key's own signed
    /// history from its first transaction, which no horizon bounds
    /// (design §10, `wire-format.md` §3.1).
    pub archive: PathBuf,
    /// Where the packages this node hosts are listed, and who may reach
    /// them (`infra-client-requirements.md` §9, §10).  Absent hosts
    /// nothing, which §9 makes a conforming state rather than a defect:
    /// **not meeting a package's requirements is ordinary capacity**, and
    /// declining to host at all is the same fact.
    pub resources: Option<PathBuf>,
    /// What one request to a hosted package may spend: a memory ceiling in
    /// bytes and an instruction budget.  The values are the operator's; no
    /// document fixes either.
    pub resource_limits: Option<(usize, u64)>,
    /// **Where this node keeps who may reach each resource it hosts**
    /// ([`crate::grants`]): a directory the node owns, one file per
    /// resource.
    ///
    /// **Not in the hosting file, which is the operator's**
    /// [ruled, author, 2026-10-09]. A grant is a table update and an act
    /// on the operator's surface rewrites it, where the node's own
    /// configuration is never rewritten and a change to it needs a
    /// restart or a re-read. Absent, a grant act has nowhere to persist
    /// and says so.
    pub grants: Option<PathBuf>,
    /// **Where this node keeps the rows its operator asserts about its
    /// horizon** ([`crate::horizon`]): a directory the node owns, one file
    /// per row.
    ///
    /// **Not the topology store.** That is this node's seen-set, which a
    /// node that forgets replays a forwarding wave over
    /// (`infra-client-requirements.md` §4.3). These are assertions with no
    /// transaction behind them, which bind a member so it can attach;
    /// the same distinction `archive` already has from `topology`.
    ///
    /// Absent, an act asserting a row has nowhere to persist and refuses
    /// rather than binding a member who would be gone at the next restart.
    pub horizon: Option<PathBuf>,
    /// **Where this node keeps what its hosted packages own**
    /// (`infra-client-requirements.md` §9.3): a storage block per instance
    /// under `blocks/`, a log per instance under `logs/`. Absent, a package
    /// that needs either cannot be hosted here, which §9 makes ordinary
    /// capacity, said at installation.
    pub state: Option<PathBuf>,
    /// Where a field-test build writes its diagnostic events, and down to
    /// which level (`Robot/field-test-diagnostics.md`).  Accepted by every
    /// build so one configuration serves both flavours; a releasable build
    /// says once that it logs nothing and goes on.  Absent logs nothing.
    pub log: Option<LogConfig>,
}

/// The `[administration]` table: where an instance offers the out-of-band
/// surface its operator reaches it over, and the one-time token that
/// authenticates the fetch ([`crate::administration`]).
///
/// **The token is a MAC key and is never sent**, so a configuration
/// carrying one is not a configuration carrying a transport key: its whole
/// power is to answer a fetch of the public half, and nothing it admits
/// inward is admitted by it — the run and the two records carry the
/// operator's own signature.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Administration {
    /// **The socket the surface listens on** [author, 2026-11-27]: a path,
    /// in a directory that is the node's alone. §8.2 puts administration
    /// beside the protocol rather than inside it, and a port would put it
    /// on the network every hosted package shares.
    pub listen: PathBuf,
    /// The token the configuration carries, 32 bytes: what answers a
    /// fetch, and nothing else.
    pub token: [u8; 32],
    /// **Where this instance's own host answers a shell** [author,
    /// 2026-11-02], so the node can ask it to pull and start a package
    /// its operator installed ([`crate::runner`]).
    ///
    /// **Absent, this node installs nothing**, which is the honest state
    /// of a node whose operator gave it no way to reach their machine: a
    /// node that assumed one would be telling its operator an install had
    /// failed for a reason it had invented. It must be a loopback
    /// address, because an instance asks its own host and no other
    /// machine.
    pub host_shell: Option<SocketAddr>,
}

/// The `[federation]` table: where this node listens for envelopes from
/// other nodes, TLS over TCP, presenting the same raw public key the
/// protocol's transport presents ([`crate::federation`]). Public, unlike
/// the administration surface: another operator's node reaches it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Federation {
    /// Where the listener binds, where the operator opened one.
    pub listen: Option<SocketAddr>,
    /// **Where custody is kept** (`rhtn_node::federation::Custody`):
    /// what the node has taken and not yet handed on, written where a
    /// restart finds it. Absent, the planes are in memory and a `2xx`
    /// promises nothing across a restart, which §9.2 tells a node that
    /// federates not to do.
    pub store: Option<PathBuf>,
}

/// The `[log]` table: a file of JSON lines, one event each, and the least
/// severe level written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogConfig {
    /// The file the JSON lines are written to.
    pub path: PathBuf,
    /// The least severe level written.
    pub level: LogLevel,
}

/// The levels `[log] level` takes, from nothing to everything.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogLevel {
    /// Nothing is written.
    Off,
    /// Errors only.
    Error,
    /// Errors and warnings.
    Warn,
    /// Those, and what a running node reports of itself as it runs.
    Info,
    /// Those, and the per-step detail.
    Debug,
    /// Everything.
    Trace,
}

impl LogLevel {
    fn parse(s: &str) -> Option<LogLevel> {
        Some(match s {
            "off" => LogLevel::Off,
            "error" => LogLevel::Error,
            "warn" => LogLevel::Warn,
            "info" => LogLevel::Info,
            "debug" => LogLevel::Debug,
            "trace" => LogLevel::Trace,
            _ => return None,
        })
    }

    /// The level as the configuration spells it.
    pub fn as_str(self) -> &'static str {
        match self {
            LogLevel::Off => "off",
            LogLevel::Error => "error",
            LogLevel::Warn => "warn",
            LogLevel::Info => "info",
            LogLevel::Debug => "debug",
            LogLevel::Trace => "trace",
        }
    }
}

/// Why a configuration was refused: the line it was on, and what was wrong
/// with it.  Line 0 means the file as a whole — and TOML's own errors
/// carry their position inside the message, so a shape error reads as one
/// whether or not this field is set.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Invalid {
    /// The line it was on; 0 means the file as a whole.
    pub line: usize,
    /// What was wrong with it.
    pub what: String,
}

impl std::fmt::Display for Invalid {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.line {
            0 => write!(f, "{}", self.what),
            n => write!(f, "line {n}: {}", self.what),
        }
    }
}

impl std::error::Error for Invalid {}

fn at(line: usize, what: impl Into<String>) -> Invalid {
    Invalid {
        line,
        what: what.into(),
    }
}

/// 32 bytes from 64 hex digits, lower case only: an upper-case or
/// short-form keyhash is a different string and is refused rather than
/// normalised.
/// The enrolment token, which is 32 bytes of hex like a keyhash and means
/// something else entirely: a MAC key, not an identity. Separate from
/// [`keyhash`] so neither reads as the other where it is called.
fn token32(s: &str) -> Option<[u8; 32]> {
    keyhash(s)
}

fn keyhash(s: &str) -> Option<Keyhash> {
    if s.len() != 64
        || !s
            .bytes()
            .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
    {
        return None;
    }
    let mut out = [0u8; 32];
    for (i, b) in out.iter_mut().enumerate() {
        *b = u8::from_str_radix(&s[i * 2..i * 2 + 2], 16).ok()?;
    }
    Some(out)
}

/// The file's own shape, before anything is checked against a document.
///
/// Separate from [`Config`] because the two answer different questions:
/// this one is what TOML can settle by itself, and `Config` is what the
/// crates beneath will be handed.  The fields read through `Spanned` are
/// the ones with a rule over them, so a refusal can say where.
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    identity: Option<PathBuf>,
    operator: Option<PathBuf>,
    #[serde(rename = "transport-key")]
    transport_key: Option<PathBuf>,
    delegations: Option<PathBuf>,
    #[serde(rename = "endpoint-record")]
    endpoint_record: Option<PathBuf>,
    #[serde(rename = "anchor-entry")]
    anchor_entry: Option<PathBuf>,
    anchors: Option<PathBuf>,
    acknowledge: Option<bool>,
    listen: Spanned<String>,
    queue: PathBuf,
    keys: PathBuf,
    topology: PathBuf,
    archive: PathBuf,
    heartbeat: Spanned<u64>,
    reconcile: Option<Spanned<u64>>,
    ingestion: Spanned<String>,
    allowance: Spanned<Allowance>,
    #[serde(rename = "queue-cap")]
    queue_cap: Option<usize>,
    #[serde(rename = "delivered-retention")]
    delivered_retention: Option<Spanned<u64>>,
    #[serde(rename = "node-key-rotation")]
    node_key_rotation: Option<Spanned<u64>>,
    #[serde(rename = "node-key-grace")]
    node_key_grace: Option<Spanned<u64>>,
    #[serde(rename = "board-queue")]
    board_queue: Option<Spanned<usize>>,
    upstream: Option<Spanned<Upstream>>,
    resources: Option<PathBuf>,
    grants: Option<PathBuf>,
    horizon: Option<PathBuf>,
    state: Option<PathBuf>,
    #[serde(rename = "resource-limits")]
    resource_limits: Option<Spanned<Limits>>,
    administration: Option<Spanned<AdministrationTable>>,
    federation: Option<Spanned<FederationTable>>,
    log: Option<Spanned<LogTable>>,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct FederationTable {
    listen: Option<String>,
    store: Option<PathBuf>,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct AdministrationTable {
    listen: String,
    token: String,
    #[serde(rename = "host-shell")]
    host_shell: Option<String>,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct LogTable {
    path: PathBuf,
    level: String,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Allowance {
    requests: u32,
    seconds: u64,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Upstream {
    node: String,
    addresses: Vec<String>,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Limits {
    memory: usize,
    fuel: u64,
}

impl Config {
    /// Read a configuration from `path`.
    pub fn read(path: &Path) -> Result<Config, Invalid> {
        let text =
            std::fs::read_to_string(path).map_err(|e| at(0, format!("{}: {e}", path.display())))?;
        Config::parse(&text)
    }

    /// Parse a configuration.
    ///
    /// Deserialising settles the shape; what follows are the rules a
    /// document states and TOML cannot know.
    pub fn parse(text: &str) -> Result<Config, Invalid> {
        let f: File = toml::from_str(text).map_err(|e| shape(text, &e))?;

        let listen: SocketAddr = f.listen.get_ref().parse().map_err(|_| {
            at(
                line_at(text, &f.listen),
                "`listen` is not an address and port",
            )
        })?;

        let heartbeat_secs = *f.heartbeat.get_ref();
        if !(1..=3600).contains(&heartbeat_secs) {
            return Err(at(
                line_at(text, &f.heartbeat),
                "`heartbeat` is 1 to 3600 seconds (`wire-format.md` §8.2)",
            ));
        }

        // **the node's own numbers, each with the value it ships at**
        // (design §21.1.1): absent is the shipped value, and a setting
        // that leaves nothing working is refused
        let shipped = rhtn_node::node_keys::NodeKeyConfig::default();
        let delivered_retention_secs = match &f.delivered_retention {
            None => rhtn_transport::session::RETENTION_SECS,
            Some(r) if *r.get_ref() > 0 => *r.get_ref(),
            Some(r) => {
                return Err(at(
                    line_at(text, r),
                    "`delivered-retention` is a number of seconds above 0 (design §14.1.6)",
                ));
            }
        };
        let grace_secs = f
            .node_key_grace
            .as_ref()
            .map_or(shipped.grace_secs, |g| *g.get_ref());
        let rotate_secs = match &f.node_key_rotation {
            None if grace_secs < shipped.rotate_secs => shipped.rotate_secs,
            Some(r) if *r.get_ref() > grace_secs => *r.get_ref(),
            _ => {
                let line = f
                    .node_key_rotation
                    .as_ref()
                    .map(|r| line_at(text, r))
                    .or_else(|| f.node_key_grace.as_ref().map(|g| line_at(text, g)))
                    .unwrap_or(0);
                return Err(at(
                    line,
                    "`node-key-rotation` is seconds longer than `node-key-grace` (design §14.2.4.3)",
                ));
            }
        };
        let board_queue = match &f.board_queue {
            None => rhtn_node::board::QUEUE_BYTES,
            Some(b) if *b.get_ref() >= rhtn_node::board::POST_MAX => *b.get_ref(),
            Some(b) => {
                return Err(at(
                    line_at(text, b),
                    format!(
                        "`board-queue` is bytes, at least one post of the largest size ({})",
                        rhtn_node::board::POST_MAX
                    ),
                ));
            }
        };

        // 15 minutes absent a setting: often enough that a missed frame
        // is repaired within an operator's attention span, rare enough
        // that the replay is not the link's main traffic.  Nothing in the
        // documents states it; it is a default, not a rule.
        let reconcile_secs = match &f.reconcile {
            None => 900,
            Some(r) if (0..=86_400).contains(r.get_ref()) => *r.get_ref(),
            Some(r) => {
                return Err(at(
                    line_at(text, r),
                    "`reconcile` is 0 to 86400 seconds, 0 to turn the replay off (`wire-format.md` §10.1.3)",
                ));
            }
        };

        let ingestion = match f.ingestion.get_ref().as_str() {
            "verified-on-acceptance" => Ingestion::VerifiedOnAcceptance,
            "unverified-gossip" => Ingestion::UnverifiedGossip,
            _ => {
                return Err(at(
                    line_at(text, &f.ingestion),
                    "`ingestion` is `verified-on-acceptance` or `unverified-gossip`",
                ));
            }
        };

        let a = f.allowance.get_ref();
        if a.requests == 0 || a.seconds == 0 {
            return Err(at(
                line_at(text, &f.allowance),
                "an `allowance` of zero admits nothing and serves nobody",
            ));
        }
        let request_allowance = (a.requests, a.seconds);

        let upstream = match &f.upstream {
            None => None,
            Some(u) => {
                let n = line_at(text, u);
                let key = keyhash(&u.get_ref().node)
                    .ok_or_else(|| at(n, "`upstream.node` is not 64 lower-case hex digits"))?;
                let addrs: Result<Vec<SocketAddr>, Invalid> = u
                    .get_ref()
                    .addresses
                    .iter()
                    .map(|a| {
                        a.parse::<SocketAddr>()
                            .map_err(|_| at(n, format!("`{a}` is not an address and port")))
                    })
                    .collect();
                let addrs = addrs?;
                if addrs.is_empty() {
                    return Err(at(n, "`upstream` names no address"));
                }
                Some((key, addrs))
            }
        };

        let resource_limits = match &f.resource_limits {
            None => None,
            Some(l) => {
                let (memory, fuel) = (l.get_ref().memory, l.get_ref().fuel);
                if memory == 0 || fuel == 0 {
                    return Err(at(
                        line_at(text, l),
                        "a `resource-limits` of zero admits a package and then runs none of it",
                    ));
                }
                Some((memory, fuel))
            }
        };

        let log = match &f.log {
            None => None,
            Some(l) => {
                let level = LogLevel::parse(&l.get_ref().level).ok_or_else(|| {
                    at(
                        line_at(text, l),
                        "`log.level` is off, error, warn, info, debug or trace",
                    )
                })?;
                Some(LogConfig {
                    path: l.get_ref().path.clone(),
                    level,
                })
            }
        };

        let administration = match &f.administration {
            None => None,
            Some(e) => {
                let n = line_at(text, e);
                // **a path, and never an address**: a surface on a port is
                // on the network every hosted package shares, where
                // arriving proves nothing
                let named = e.get_ref().listen.as_str();
                if named.parse::<SocketAddr>().is_ok() || !named.starts_with('/') {
                    return Err(at(
                        n,
                        "`administration.listen` is the absolute path of a socket, not an address and port: the surface is reached over the machine's own ssh",
                    ));
                }
                let listen = PathBuf::from(named);
                let token = token32(&e.get_ref().token).ok_or_else(|| {
                    at(
                        n,
                        "`administration.token` is 64 lower-case hex digits, 32 bytes",
                    )
                })?;
                // **an instance alone has a run to be handed.** A node
                // holding its seed signs for itself, so the surface would
                // have nothing to admit that it could not already make
                // (`infra-client-requirements.md` §7)
                if f.identity.is_some() {
                    return Err(at(
                        n,
                        "`[administration]` is an instance's: a node naming `identity` holds its seed and signs its own run and records",
                    ));
                }
                // **a loopback address and no other**, which
                // `rhtn_daemon::runner::Shell::of` is the authority on:
                // refused here so an operator meets it in the
                // configuration rather than in an install
                let host_shell = match &e.get_ref().host_shell {
                    None => None,
                    Some(a) => {
                        let addr = a.parse::<SocketAddr>().map_err(|_| {
                            at(n, "`administration.host-shell` is not an address and port")
                        })?;
                        crate::runner::Shell::of(addr)
                            .map_err(|why| at(n, format!("`administration.host-shell`: {why}")))?;
                        Some(addr)
                    }
                };
                Some(Administration {
                    listen,
                    token,
                    host_shell,
                })
            }
        };
        let federation = match &f.federation {
            None => None,
            Some(e) => {
                let n = line_at(text, e);
                let listen = match &e.get_ref().listen {
                    None => None,
                    Some(l) => Some(
                        l.parse::<SocketAddr>()
                            .map_err(|_| at(n, "`federation.listen` is not an address and port"))?,
                    ),
                };
                if listen.is_none() && e.get_ref().store.is_none() {
                    return Err(at(
                        n,
                        "`[federation]` names neither `listen` nor `store`: a table that asks for \
                         nothing is a table to leave out",
                    ));
                }
                Some(Federation {
                    listen,
                    store: e.get_ref().store.clone(),
                })
            }
        };

        // the seed, or the whole of what an instance runs on instead
        match (&f.identity, &f.operator, &f.transport_key, &f.delegations) {
            (Some(_), None, None, None) => {}
            (None, Some(_), Some(_), Some(_)) => {}
            (Some(_), _, _, _) => {
                return Err(at(
                    0,
                    "`identity` names a seed; an instance names `operator`, `transport-key` and `delegations` instead, never both",
                ));
            }
            _ => {
                return Err(at(
                    0,
                    "`identity` has no default: a node holding its seed names it, and an instance names `operator`, `transport-key` and `delegations` in its place",
                ));
            }
        }

        Ok(Config {
            identity: f.identity,
            operator: f.operator,
            transport_key: f.transport_key,
            delegations: f.delegations,
            endpoint_record: f.endpoint_record,
            anchor_entry: f.anchor_entry,
            anchors: f.anchors,
            acknowledge: f.acknowledge.unwrap_or(false),
            administration,
            federation,
            listen,
            upstream,
            queue: f.queue,
            queue_cap: f.queue_cap,
            delivered_retention_secs,
            node_keys: rhtn_node::node_keys::NodeKeyConfig {
                rotate_secs,
                grace_secs,
            },
            board_queue,
            heartbeat_secs,
            reconcile_secs,
            ingestion,
            request_allowance,
            keys: f.keys,
            topology: f.topology,
            archive: f.archive,
            resources: f.resources,
            grants: f.grants,
            horizon: f.horizon,
            state: f.state,
            resource_limits,
            log,
        })
    }
}

/// Turn a deserialiser's complaint into this module's.
///
/// **Only the missing-field wording is rewritten.** Serde says "missing
/// field", which is true and says nothing about why there is no default;
/// the rest of what TOML reports — the key it did not expect, the ones it
/// did, the duplicate, the line and column — is better than anything this
/// module wrote by hand, and is passed through.
fn shape(text: &str, e: &toml::de::Error) -> Invalid {
    let m = e.message();
    let line = e.span().map_or(0, |s| line_of(text, s.start));
    if let Some(rest) = m.strip_prefix("missing field ") {
        return at(line, format!("{rest} is not set, and has no default"));
    }
    at(line, e.to_string())
}

/// The line a spanned value starts on.
fn line_at<T>(text: &str, s: &Spanned<T>) -> usize {
    line_of(text, s.span().start)
}

/// The 1-based line a byte offset falls on.
fn line_of(text: &str, at: usize) -> usize {
    text[..at.min(text.len())]
        .bytes()
        .filter(|b| *b == b'\n')
        .count()
        + 1
}
