//! The daemon's lifecycle: start a node from a configuration, serve until
//! signalled, and stop without losing what was accepted.
//!
//! Everything a peer observes is decided in `rhtn-node`, `rhtn-transport`
//! and the crates beneath them. What is decided here is only when those
//! crates are handed their state and when they are asked to write it back.

use crate::config::Config;
use rhtn_archive::Keyhash;
use rhtn_archive::topology::{Restored, Snapshot};
use rhtn_crypto::{Identity, SigningIdentity};
use rhtn_node::node_keys::NodeKeyService;
use rhtn_node::resolution::AnchorTable;
use rhtn_node::runtime::{LiveNode, RateLimit};
use rhtn_node::store::TopologyStore;
use rhtn_node::view::NodeView;
use rhtn_resources::Limits;
use rhtn_transport::session::NodeConfig;
use rhtn_transport::tls::Pins;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

/// The derived view, kept in the topology directory beside the records it
/// is a fold of.  A store copied without it simply replays.
const DERIVED: &str = "derived";
/// The downline table's file, beside the derived state (design §15.2.2).
const DOWNLINE: &str = "downline";
/// The local map's file, beside the downline table's (design §15.2.3).
const LOCAL_MAP: &str = "local-map";
/// The directory the board's queue is kept in (design §14.4).
const BOARD: &str = "board";

/// Why a daemon would not start.  Every one of these is reported and none
/// is worked around: a node that repairs its own configuration serves
/// something its operator did not write.
#[derive(Debug)]
pub enum Startup {
    /// The identity file is absent, the wrong length, or readable by
    /// somebody other than its owner.
    Identity(String),
    /// A peer this node must authenticate could not be pinned.
    Peers(String),
    /// State that must survive a restart could not be read.
    State(String),
    /// A package the configuration named could not be hosted.
    Hosting(String),
}

impl std::fmt::Display for Startup {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Startup::Identity(s) => write!(f, "identity: {s}"),
            Startup::Peers(s) => write!(f, "peers: {s}"),
            Startup::State(s) => write!(f, "state: {s}"),
            Startup::Hosting(s) => write!(f, "hosting: {s}"),
        }
    }
}

impl std::error::Error for Startup {}

impl Startup {
    /// The variant's name, for a diagnostic field: which of the four
    /// refusals it was, without the path or the message.
    pub fn variant(&self) -> &'static str {
        match self {
            Startup::Identity(_) => "Identity",
            Startup::Peers(_) => "Peers",
            Startup::State(_) => "State",
            Startup::Hosting(_) => "Hosting",
        }
    }
}

/// The two seeds an identity is derived from, in order: the classical one
/// and the post-quantum one (design §5.1).  Sixty-four bytes, and a file
/// of any other length is refused rather than padded or truncated.
pub const IDENTITY_BYTES: usize = 64;

/// Read the node's identity.
///
/// **It is never generated here.** A node that mints a key when its file
/// is missing serves under an identity nobody has adopted, its subordinates
/// cannot reach it, and its operator is not told any of that.
///
/// On Unix the file must not be readable by group or other. A signing key
/// the rest of the host can read is not this node's alone, and the check
/// costs nothing.
pub fn read_identity(path: &Path) -> Result<SigningIdentity, Startup> {
    let bytes =
        std::fs::read(path).map_err(|e| Startup::Identity(format!("{}: {e}", path.display())))?;
    if bytes.len() != IDENTITY_BYTES {
        return Err(Startup::Identity(format!(
            "{} is {} bytes, not {IDENTITY_BYTES}",
            path.display(),
            bytes.len()
        )));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(path)
            .map_err(|e| Startup::Identity(format!("{}: {e}", path.display())))?
            .permissions()
            .mode();
        if mode & 0o077 != 0 {
            return Err(Startup::Identity(format!(
                "{} is readable beyond its owner (mode {:o})",
                path.display(),
                mode & 0o777
            )));
        }
    }
    let (ed, pq): ([u8; 32], [u8; 32]) = (
        bytes[..32].try_into().unwrap(),
        bytes[32..].try_into().unwrap(),
    );
    Ok(SigningIdentity::from_seeds(&ed, &pq))
}

/// Read the peers this node authenticates: one hex `KeyMaterial` blob per
/// line, blank lines and `#` comments ignored.
///
/// **A keyhash alone cannot be pinned.** The transport authenticates a
/// peer by its raw public key (`wire-format.md` §9.1), so what a node must
/// hold is the key material itself; the keyhash is derived from it and
/// checked against it. There is no fetch path for material a node lacks,
/// which is why it is configuration and not discovery.
pub fn read_peers(path: &Path) -> Result<Vec<Identity>, Startup> {
    let text = std::fs::read_to_string(path)
        .map_err(|e| Startup::Peers(format!("{}: {e}", path.display())))?;
    let mut out = Vec::new();
    for (i, raw) in text.lines().enumerate() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let bytes =
            hex_bytes(line).ok_or_else(|| Startup::Peers(format!("line {}: not hex", i + 1)))?;
        let id = Identity::from_key_material(&bytes)
            .ok_or_else(|| Startup::Peers(format!("line {}: not a KeyMaterial array", i + 1)))?;
        out.push(id);
    }
    Ok(out)
}

fn hex_bytes(s: &str) -> Option<Vec<u8>> {
    if !s.len().is_multiple_of(2) {
        return None;
    }
    (0..s.len() / 2)
        .map(|i| u8::from_str_radix(&s[i * 2..i * 2 + 2], 16).ok())
        .collect()
}

/// A running daemon: the node, and the state it must write back.
pub struct Service {
    /// What rings a client's doorbell (`crate::doorbell`).
    bell: crate::doorbell::Bell,
    /// The running node.
    pub node: Arc<LiveNode>,
    /// Where the node keys and the topology store are kept.  Held so
    /// shutdown writes them to the same places startup read them from.
    keys: std::path::PathBuf,
    topology: std::path::PathBuf,
    archive: std::path::PathBuf,
    /// Whether this node runs a backend of its own for any resource, which
    /// is what an operator is told (`infra-client-requirements.md` §10.6).
    /// True when the hosting file bound at least one package.
    hosts_resources: bool,
    /// The upstream session, held for as long as the daemon runs: dropping
    /// it ends the attachment.
    _upstream: Option<rhtn_transport::session::Session>,
    /// The credential an instance runs under, and where its run is read
    /// from; none for a node holding its seed.
    credential: Option<(Arc<rhtn_transport::tls::Credential>, std::path::PathBuf)>,
    /// What this node presents in a handshake, for the federation carrier
    /// ([`crate::federation`]): the same key the protocol's transport
    /// presents.
    presenter: rhtn_transport::tls::Presenter,
    /// The count last noticed to the operator, so a notice is raised once
    /// per count.
    noticed: std::sync::Mutex<Option<usize>>,
    /// Told when an act on the operator's surface asks this node to stop,
    /// so the act takes the shutdown that exists rather than inventing one.
    stopping: Arc<tokio::sync::Notify>,
    /// The two operator-signed records' paths, so the page can say which
    /// sequence number it is serving (`infra-client-requirements.md` §4.4).
    endpoint_record: Option<std::path::PathBuf>,
    anchor_entry: Option<std::path::PathBuf>,
    /// The operator's surface, where the configuration asked for one
    /// ([`crate::administration`]): held so it ends with the service, since
    /// a listener outliving the node it administers would hold the port
    /// against the next one.
    surface: Option<tokio::task::JoinHandle<()>>,
}

impl Drop for Service {
    /// **The surface ends with the service.** A dropped `JoinHandle`
    /// detaches rather than cancels, which in a process that is exiting
    /// makes no difference and in a test that builds a service and drops it
    /// leaves the port held against the next one.
    fn drop(&mut self) {
        if let Some(task) = &self.surface {
            task.abort();
        }
    }
}

/// The operator is told while this many credentials or fewer remain in
/// the run: two weeks of 48-hour credentials, well before the last one
/// (`infra-client-requirements.md` §7).  A default, not a rule.
pub const NOTICE_AT_CREDENTIALS: usize = 7;

/// How often an instance waiting for its first credential looks again.
const PROVISIONING_POLL: Duration = Duration::from_secs(1);

/// The operator's `KeyMaterial` from a hex file: the identity an instance
/// speaks as.
pub fn read_operator(path: &Path) -> Result<Identity, Startup> {
    let text = std::fs::read_to_string(path)
        .map_err(|e| Startup::Identity(format!("{}: {e}", path.display())))?;
    let bytes = hex_bytes(text.trim())
        .ok_or_else(|| Startup::Identity(format!("{}: not hex", path.display())))?;
    Identity::from_key_material(&bytes).ok_or_else(|| {
        Startup::Identity(format!(
            "{}: not a KeyMaterial (`wire-format.md` §2.2)",
            path.display()
        ))
    })
}

/// The instance's transport keypair: read from `path`, or minted there
/// when absent, with the public half written beside it as `.pub` for the
/// operator's client to sign over.  Only that half leaves the instance
/// (`infra-client-requirements.md` §7) [author, 2026-09-21].
pub fn transport_credential(
    path: &Path,
    operator: &Identity,
) -> Result<Arc<rhtn_transport::tls::Credential>, Startup> {
    use rhtn_transport::tls::Credential;
    let cred = match std::fs::read(path) {
        Ok(bytes) => {
            let seed: [u8; 32] = bytes.as_slice().try_into().map_err(|_| {
                Startup::Identity(format!("{}: a transport key is 32 bytes", path.display()))
            })?;
            Credential::from_seed(&seed, operator.keyhash)
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            let seed = rhtn_transport::tls::random_bytes::<32>();
            // created 0600 and never wider, and a failure to narrow it is
            // a failure, not a shrug
            #[cfg(unix)]
            {
                use std::io::Write;
                use std::os::unix::fs::OpenOptionsExt;
                use std::os::unix::fs::PermissionsExt;
                let mut f = std::fs::OpenOptions::new()
                    .write(true)
                    .create(true)
                    .truncate(true)
                    .mode(0o600)
                    .open(path)
                    .map_err(|e| Startup::Identity(format!("{}: {e}", path.display())))?;
                f.write_all(&seed)
                    .map_err(|e| Startup::Identity(format!("{}: {e}", path.display())))?;
                std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))
                    .map_err(|e| Startup::Identity(format!("{}: {e}", path.display())))?;
            }
            #[cfg(not(unix))]
            std::fs::write(path, seed)
                .map_err(|e| Startup::Identity(format!("{}: {e}", path.display())))?;
            Credential::from_seed(&seed, operator.keyhash)
        }
        Err(e) => return Err(Startup::Identity(format!("{}: {e}", path.display()))),
    };
    let public: String = cred.public().iter().map(|b| format!("{b:02x}")).collect();
    let pub_path = path.with_extension("pub");
    std::fs::write(&pub_path, format!("{public}\n"))
        .map_err(|e| Startup::Identity(format!("{}: {e}", pub_path.display())))?;
    Ok(Arc::new(cred))
}

/// Take every credential in `dir` into the run, verified under the
/// operator; one that is not the operator's, not over this key, or not a
/// delegation is reported and left.  Returns how many the run holds.
pub fn read_run(
    dir: &Path,
    cred: &rhtn_transport::tls::Credential,
    operator: &Identity,
) -> Result<usize, Startup> {
    std::fs::create_dir_all(dir).map_err(|e| Startup::State(format!("{}: {e}", dir.display())))?;
    let mut names: Vec<_> = std::fs::read_dir(dir)
        .map_err(|e| Startup::State(format!("{}: {e}", dir.display())))?
        .flatten()
        .map(|e| e.path())
        .collect();
    names.sort();
    for p in names {
        let Ok(bytes) = std::fs::read(&p) else {
            continue;
        };
        if let Err(e) = cred.add(std::slice::from_ref(operator), &bytes) {
            crate::say!("rhtnd: {}: not taken into the run: {e}", p.display());
        }
    }
    Ok(cred.issued().len())
}

/// How many credentials of the run are still ahead of `now`, the one in
/// force included.
fn credentials_remaining(cred: &rhtn_transport::tls::Credential, now: u64) -> usize {
    cred.issued().iter().filter(|i| i.not_after > now).count()
}

/// **A record's path the configuration names, where the file is not there
/// yet, is no record rather than a refusal** [2026-10-25].  The operator's
/// client writes the endpoint record and the anchor entry through the
/// surface once it has signed them, and an operator who claims no subtree
/// never writes an entry at all; the path says where one will go.  The
/// first instance launched from a phone enrolled with no subtree claimed,
/// took its run, and then refused every start with "anchor.entry: No such
/// file or directory" until this read.  A file that is there and does not
/// read is still a refusal.
fn not_yet_written(p: &std::path::Path) -> Option<&std::path::Path> {
    p.exists().then_some(p)
}

impl Service {
    /// Start a node from `cfg`.
    ///
    /// The order is not arbitrary. Consumable state is read before the
    /// first session can be accepted, because a node that serves before it
    /// has loaded its one-time pools reissues keys it already served
    /// (`wire-format.md` §7.8), and one that serves before it has loaded
    /// its topology store replays a forwarding wave into every cycle in
    /// its horizon (`infra-client-requirements.md` §4.3).
    pub async fn start(cfg: &Config, peers: &Path) -> Result<Service, Startup> {
        // the surface re-reads the hosting file when a sealed package is
        // reopened on its operator's session (`sealing`)
        let reopened = Arc::new(tokio::sync::Notify::new());
        tracing::info!(
            target: "daemon",
            step = "start",
            delegated = cfg.identity.is_none(),
            listen = %cfg.listen,
            upstream = cfg.upstream.is_some(),
            "daemon.lifecycle"
        );
        // **the surface its hosted instances reach their own storage
        // over, bound before anything is hosted** ([`crate::host`]):
        // where it bound is part of what the relationships exchange tells
        // an instance, and hosting is applied below, so a surface raised
        // after that would have been told to nobody.  Bound even where
        // this node hosts nothing yet, because the operator may bind a
        // package over the administration surface at any time after.
        let packages = crate::host::HostSurface::bind()
            .await
            .map_err(|e| Startup::Hosting(format!("the surface for hosted packages: {e}")))?;
        tokio::spawn(packages.clone().serve());

        // the seed, or the credential an instance holds instead of it
        // (design §23.3)
        // the surface, and the slot the running node goes into for it, are
        // carried out of the arm that raises them: a node holding its seed
        // has neither
        let (public, signer, credential, surface, serving_node, stopping) = match (
            &cfg.identity,
            &cfg.operator,
        ) {
            (Some(path), _) => {
                let me = Arc::new(read_identity(path)?);
                (
                    me.public.clone(),
                    Some(me),
                    None,
                    None,
                    Arc::new(std::sync::Mutex::new(None)),
                    Arc::new(tokio::sync::Notify::new()),
                )
            }
            (None, Some(op)) => {
                let operator = read_operator(op)?;
                let key = cfg
                    .transport_key
                    .as_ref()
                    .ok_or_else(|| Startup::Identity("an instance names `transport-key`".into()))?;
                let dir = cfg
                    .delegations
                    .as_ref()
                    .ok_or_else(|| Startup::Identity("an instance names `delegations`".into()))?;
                let cred = transport_credential(key, &operator)?;
                // provisioning: the public half is out, and the run arrives
                // when the operator's client has signed it.  An instance
                // serves nothing before a credential is in force, and one
                // whose run has lapsed is the same case
                let public_hex: String = cred.public().iter().map(|b| format!("{b:02x}")).collect();
                // **the operator's surface, where they asked for one**
                // ([`crate::administration`]): it hands out the public half
                // above, takes the run signed over it, and takes the two
                // records §4.4 says an instance cannot sign for itself.
                //
                // **Spawned once here and kept for the daemon's life.** Its
                // first phase is this wait, and its second is everything
                // §4.4 and §7 have recurring — a re-signed record when the
                // address moves, a renewed run before the old one lapses —
                // so it binds once and the node is handed to it below
                // rather than it being torn down and raised again on the
                // same port [ruled, author, 2026-10-08].
                let serving_node = Arc::new(std::sync::Mutex::new(None));
                let stopping = Arc::new(tokio::sync::Notify::new());
                let surface = cfg.administration.as_ref().map(|a| {
                    tokio::spawn(
                        crate::administration::Surface {
                            listen: a.listen.clone(),
                            transport: cfg.listen.port(),
                            token: a.token,
                            credential: cred.clone(),
                            operator: operator.clone(),
                            delegations: dir.clone(),
                            endpoint_record: cfg.endpoint_record.clone(),
                            anchor_entry: cfg.anchor_entry.clone(),
                            node: serving_node.clone(),
                            packages: packages.clone(),
                            grants: cfg.grants.clone(),
                            horizon: cfg.horizon.clone(),
                            state: cfg.state.clone(),
                            federation: cfg.federation.as_ref().and_then(|f| f.store.clone()),
                            hosting: cfg.resources.clone().map(|p| (p, Limits::default())),
                            host_shell: a.host_shell,
                            stopping: stopping.clone(),
                            reopened: reopened.clone(),
                        }
                        .serve(),
                    )
                });
                let mut said = false;
                loop {
                    read_run(dir, &cred, &operator)?;
                    if cred.remaining().is_some_and(|r| r > 0) {
                        break;
                    }
                    if !said {
                        crate::say!(
                            "rhtnd: transport key {public_hex}; no credential in force: waiting for the run in {}",
                            dir.display()
                        );
                        said = true;
                    }
                    tokio::time::sleep(PROVISIONING_POLL).await;
                }
                (
                    operator,
                    None,
                    Some((cred, dir.clone())),
                    surface,
                    serving_node,
                    stopping,
                )
            }
            (None, None) => {
                return Err(Startup::Identity(
                    "neither a seed nor an operator to run delegated for".into(),
                ));
            }
        };
        // This node's own public key is in the lookup, and not because the
        // peers file listed it: a node countersigns adoptions of its own
        // subordinates, and one that cannot verify its own signature holds
        // those records unverifiable for want of a key it is holding
        // (`wire-format.md` §3.4).  Asking an operator to list themselves
        // would make a working configuration depend on remembering to.
        tracing::info!(
            target: "daemon",
            step = "identity_loaded",
            me8 = %rhtn_node::diag::id8(&public.keyhash),
            delegated = credential.is_some(),
            "daemon.lifecycle"
        );
        let mut known = vec![public.clone()];
        known.extend(read_peers(peers)?);
        tracing::info!(target: "daemon", step = "peers_read", known = known.len(), "daemon.lifecycle");
        let pins = Pins::new();
        pins.pin_identity(&public);
        for id in &known {
            pins.pin_identity(id);
        }
        let me_keyhash = public.keyhash;
        let party = match &credential {
            Some((c, _)) => rhtn_transport::tls::Party::of(c.clone()),
            None => rhtn_transport::tls::Party::of(signer.clone().expect("a seed or a credential")),
        };
        // consumable state first, and its absence is a first start rather
        // than a failure: a directory that is not there yet is empty
        // kept at its directory rather than snapshotted into it: a node
        // key is written when it is made and unlinked when it goes, so a
        // stop between snapshots neither loses one a queued message needs
        // nor brings back one deleted
        let node_keys = NodeKeyService::at(&cfg.keys, cfg.node_keys.clone())
            .map_err(|e| Startup::State(format!("{}: {e}", cfg.keys.display())))?;
        // the profiles beside the node keys: published to be read, written
        // as they are taken (`wire-format.md` §7.11)
        let profiles = rhtn_node::profiles::ProfileStore::at(&cfg.keys)
            .map_err(|e| Startup::State(format!("{}: {e}", cfg.keys.display())))?;
        let emoji = rhtn_node::emoji::EmojiStore::at(&cfg.keys)
            .map_err(|e| Startup::State(format!("{}: {e}", cfg.keys.display())))?;
        // and the wake endpoints beside both, with the keys the clients
        // lent for them: written as they are registered and unlinked as
        // they are withdrawn, so a restart still rings a client who is
        // away (`infra-client-requirements.md` §6.1)
        let mut wake = rhtn_node::wake::WakeRegister::new();
        wake.at(&cfg.keys);
        let store = match TopologyStore::load(&cfg.topology) {
            Ok(s) => s,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => TopologyStore::new(),
            Err(e) => return Err(Startup::State(format!("{}: {e}", cfg.topology.display()))),
        };
        // **every identity the store's records introduce is a member this
        // node may admit** (`infra-client-requirements.md` §1): pinned again
        // at start, as each was when its record arrived. Known and pinned
        // from the peers file alone, a restarted node refused the member it
        // had learned [bench, 2026-11-12]
        let mut introduced = 0;
        for id in store.introduced() {
            if !known.iter().any(|k| k.keyhash == id.keyhash) {
                pins.pin_identity(&id);
                known.push(id);
                introduced += 1;
            }
        }
        tracing::info!(target: "daemon", step = "members_pinned", introduced, known = known.len(), "daemon.lifecycle");
        std::fs::create_dir_all(&cfg.queue)
            .map_err(|e| Startup::State(format!("{}: {e}", cfg.queue.display())))?;
        let queue = Arc::new(rhtn_node::queue::DirStore::new(&cfg.queue));

        let archive = rhtn_archive::chain::Archive::load(&cfg.archive, me_keyhash)
            .map_err(|e| Startup::State(format!("{}: {e}", cfg.archive.display())))?;

        let mut view = match (&signer, &credential) {
            (Some(me), _) => NodeView::new(me.clone(), position_of(&me_keyhash)),
            (None, Some((c, _))) => {
                NodeView::delegated(public.clone(), c.clone(), position_of(&me_keyhash))
            }
            (None, None) => unreachable!("settled above"),
        };
        view.store = store;
        // so a row an attached client asserts is kept, not only bound
        view.horizon_dir = cfg.horizon.clone();
        // the standing acknowledgement policy: every adoption under one of
        // this node's subordinates, or none (`infra-client-requirements.md`
        // §10.1)
        if cfg.acknowledge {
            view.ack_policy = Some(Arc::new(|_, _| true));
        }
        view.node_keys = node_keys;
        view.profiles = profiles;
        view.emoji = emoji;
        view.wake = wake;
        // this key's own signed history, kept apart from the seen-set: the
        // horizon bounds one and nothing bounds the other [author,
        // 2026-09-13]
        view.archive = archive;
        // the store holds records; the table, the slots and this node's own
        // position are derived from them, and a restart that loaded one
        // without the others would hold relationships it could not route on.
        // The derived state is written out beside the store, so a wake
        // folds in what arrived since rather than replaying the history
        // [author, 2026-09-13]; a snapshot that cannot account for what the
        // store holds is discarded and repaired from the neighbours' replay
        // (design §15.1.1), never folded again from the records in force
        // **the downline table is read before the fold and settled by it**
        // (design §15.2.2): what memos told this node of positions beyond
        // its horizon is in no store, so it is kept beside the derived
        // state, and a file that does not read is refused whole, the
        // table reading shallow until memos fill it again
        if let Some(d) = std::fs::read_to_string(cfg.topology.join(DOWNLINE))
            .ok()
            .and_then(|s| rhtn_node::downline::Downline::decode(&s))
        {
            view.downline = d;
        }
        // and the local map beside it (design §15.2.3), which no store
        // holds either: one that does not read starts again
        if let Some(m) = std::fs::read_to_string(cfg.topology.join(LOCAL_MAP))
            .ok()
            .and_then(|s| rhtn_node::local_map::LocalMap::decode(&s))
        {
            view.local_map = m;
        }
        // **the board's queue, a file a post** (design §14.4): taken up
        // from where it was left, so no number is given twice
        view.board = rhtn_node::board::Queue::new(cfg.board_queue);
        view.open_board(&cfg.topology.join(BOARD))
            .map_err(|e| Startup::State(format!("{}: {e}", cfg.topology.join(BOARD).display())))?;
        let snap = std::fs::read(cfg.topology.join(DERIVED))
            .ok()
            .and_then(|b| Snapshot::decode(&b));
        let restored = view.restore_materialised(snap.as_ref(), &known);
        tracing::info!(
            target: "daemon",
            step = "replayed",
            snapshot = snap.is_some(),
            restored = %match &restored {
                Restored::Current => "Current".to_string(),
                Restored::Extended { folded } => format!("Extended({folded})"),
                Restored::Replayed { replayed } => format!("Replayed({replayed})"),
            },
            "daemon.lifecycle"
        );
        match restored {
            Restored::Replayed { replayed } if snap.is_some() => {
                crate::say!(
                    "rhtnd: the derived state did not match the store; replayed {replayed} records"
                );
            }
            _ => {}
        }
        // **after the fold, never before it.**  `restore_materialised`
        // rebuilds the table from the snapshot and the store, so rows
        // asserted ahead of it would be the first thing it discarded
        // [2026-11-04].
        // **the rows this node's operator asserted about its horizon**
        // ([`crate::horizon`]), taken before anything serves: a member
        // bound by an assertion must be bound at the start, or the first
        // thing it meets is a refusal for a row the operator can see on
        // their own page.  The material is pinned with the row, because a
        // keyhash cannot authenticate a presented key on its own
        // (`Pins::keyhash_for_key` compares against material).
        if let Some(dir) = cfg.horizon.as_deref() {
            let (rows, refused) = rhtn_node::horizon::read_all(dir);
            let mut bound = 0usize;
            let mut tombstones = 0usize;
            for r in &rows {
                if r.retracted {
                    // the revision alone, so an insert in flight from
                    // another of the operator's devices cannot resurrect it
                    view.table
                        .retract(&r.row.node, &r.row.patron, r.row.series, r.row.revision);
                    tombstones += 1;
                    continue;
                }
                view.table.assert(&r.row);
                bound += 1;
                // **pinned and known, both** [2026-11-04]: the pin lets the
                // transport resolve the key this member presents, and
                // `known` — which becomes the node's `ids` below — is what
                // lets it verify what that member *signs*. Giving one
                // without the other bound a member whose bundle and
                // profile the node then refused, which detached it: the
                // bench found it as `pay.refused ["PublishBundle",
                // "PublishProfile"]` after a restart.
                if let Some(id) = r
                    .material
                    .as_deref()
                    .and_then(rhtn_crypto::Identity::from_key_material)
                    && !known.iter().any(|k| k.keyhash == id.keyhash)
                {
                    known.push(id);
                }
                if let Some(m) = &r.material
                    && pins.pin(r.row.node, m).is_err()
                {
                    tracing::warn!(
                        target: "daemon",
                        step = "horizon_material_refused",
                        node8 = %rhtn_node::diag::id8(&r.row.node),
                        "daemon.lifecycle"
                    );
                }
            }
            for e in &refused {
                tracing::warn!(
                    target: "daemon",
                    step = "horizon_row_refused",
                    why = %e,
                    "daemon.lifecycle"
                );
            }
            tracing::info!(
                target: "daemon",
                step = "horizon_read",
                bound,
                tombstones,
                refused = refused.len(),
                "daemon.lifecycle"
            );
        }
        if let Some((patron, _)) = &cfg.upstream {
            view.serving_node = Some(*patron);
        }

        // the packages this node was told to host, admitted before it
        // serves: a node that binds a resource it cannot run answers a
        // request with an unavailable it could have refused at start
        let hosts_resources = match &cfg.resources {
            None => false,
            Some(path) => {
                let limits = Limits::default();
                let mut applied = crate::hosting::apply_in(
                    &mut view.resources,
                    path,
                    limits,
                    cfg.grants.as_deref(),
                    cfg.state.as_deref(),
                    cfg.federation.as_ref().and_then(|f| f.store.as_deref()),
                    &[cfg.listen.port()],
                )
                .map_err(|e| Startup::Hosting(format!("{}: {e}", path.display())))?;
                // where each instance reaches its block and its log, and
                // the secret that says which instance is asking (§9.3)
                applied.over(&packages);
                // and where this machine is reached, for a package that
                // holds a media port on it
                applied.reached(&crate::hosting::reached_at(cfg.endpoint_record.as_deref()));
                let bound = applied.bound;
                // **configuring roles is one of §10.2's four moments**, so
                // the grants this file wrote are expanded now rather than
                // waiting for the topology to move under them
                view.expand_grants();
                // **custody first, then the planes** (`Custody`): a
                // plane keeps what it is handed when it is created, and
                // one created before this would keep nothing
                if let Some(dir) = cfg.federation.as_ref().and_then(|f| f.store.as_ref()) {
                    std::fs::create_dir_all(dir)
                        .map_err(|e| Startup::State(format!("{}: {e}", dir.display())))?;
                    view.federation
                        .keep_in(rhtn_node::federation::Custody::at(dir));
                }
                // the instances' federation relationships, from the same
                // file, so each hosted resource has its plane
                for (res, r) in crate::hosting::relationships(path)
                    .map_err(|e| Startup::Hosting(format!("{}: {e}", path.display())))?
                    .into_iter()
                    // a closed sealed resource has no plane (§9.4)
                    .filter(|(res, _)| !applied.closed.contains(res))
                {
                    view.federation
                        .configure(res, r)
                        .map_err(|e| Startup::Hosting(format!("{}: {e}", path.display())))?;
                }
                for (instance, at) in crate::hosting::locations(path)
                    .map_err(|e| Startup::Hosting(format!("{}: {e}", path.display())))?
                {
                    view.federation
                        .locate(instance, at)
                        .map_err(|e| Startup::Hosting(format!("{}: {e}", path.display())))?;
                }
                // what each instance is told of its host, on the same
                // exchange as its relationships (§9.3)
                for (res, facts) in applied.facts {
                    view.federation.set_host(res, facts);
                }
                let hosted = view.resources.bound();
                view.federation.hosted_now(&hosted);
                // **a node that federates and keeps no custody says so**:
                // every answer it gives a sending node would be a promise
                // it cannot keep across a restart
                if !view.federation.resources().is_empty() && !view.federation.keeping() {
                    crate::say!(
                        "rhtnd: federation: no `[federation] store` is configured, so what this \
                         node takes is held in memory and a restart loses it"
                    );
                }
                // **what it picked up where it left off**: the one line
                // an operator restarting a node wants about the plane
                let (waiting, pending) = view.federation.holding();
                if waiting + pending > 0 {
                    crate::tell!(
                        "rhtnd: federation: {waiting} envelope(s) to deliver and {pending} to \
                         carry, out of custody"
                    );
                }
                tracing::info!(target: "daemon", step = "hosting", bound, "daemon.lifecycle");
                bound > 0
            }
        };

        let mut node_cfg =
            NodeConfig::defaults_for(party.clone(), pins.clone(), cfg.heartbeat_secs);
        node_cfg.listen = Some(cfg.listen);
        node_cfg.queue = queue;
        node_cfg.queue_cap = cfg.queue_cap;
        node_cfg.retention_secs = cfg.delivered_retention_secs;
        // the wall clock, so issuance, outage stamps and the ladder's
        // intervals read time that moves
        node_cfg.clock = Arc::new(|| {
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0)
        });
        let (count, window) = cfg.request_allowance;
        let limits = RateLimit::new(count, Duration::from_secs(window));
        let mut anchors = AnchorTable::new(0, cfg.ingestion);
        // the operator-signed records an instance serves in place of any
        // it would mint (`infra-client-requirements.md` §4.4): each must
        // verify under the operator's identity, and neither ever under the
        // delegated key
        let given_record = match cfg.endpoint_record.as_deref().and_then(not_yet_written) {
            None => None,
            Some(p) => {
                let bytes = std::fs::read(p)
                    .map_err(|e| Startup::State(format!("{}: {e}", p.display())))?;
                let er = rhtn_node::store::EndpointRecord::parse(&bytes)
                    .map_err(|e| Startup::State(format!("{}: {e}", p.display())))?;
                if er.node != me_keyhash || er.signature_checks(&known) != Some(true) {
                    return Err(Startup::State(format!(
                        "{}: not this node's endpoint record signed by its operator",
                        p.display()
                    )));
                }
                // the addresses the record names, compared below against
                // the one actually bound rather than the one configured
                let named: Vec<std::net::SocketAddr> = er
                    .endpoints
                    .iter()
                    .filter_map(|b| rhtn_node::resolution::NetworkPoint::decode_bytes(b).ok())
                    .map(|np| np.socket())
                    .collect();
                Some((bytes, named))
            }
        };
        if let Some(p) = cfg.anchor_entry.as_deref().and_then(not_yet_written) {
            let bytes =
                std::fs::read(p).map_err(|e| Startup::State(format!("{}: {e}", p.display())))?;
            let entry = rhtn_node::resolution::AnchorEntry::parse(&bytes)
                .map_err(|e| Startup::State(format!("{}: {e}", p.display())))?;
            if entry.anchor != me_keyhash || !anchors.offer(entry, &known) {
                return Err(Startup::State(format!(
                    "{}: not this node's anchor entry signed by its operator",
                    p.display()
                )));
            }
        }
        // **other subnets' entries the operator holds out of band**
        // (`Config::anchors`) [2026-11-15]: each offered as a gossiped
        // one would be, so the ingestion model the operator named
        // decides it; one that does not parse or is refused is counted
        // and named, never fatal, since the table is a cache
        if let Some(dir) = cfg.anchors.as_deref().and_then(not_yet_written) {
            let (mut taken, mut refused) = (0usize, 0usize);
            if let Ok(rd) = std::fs::read_dir(dir) {
                for e in rd.flatten() {
                    let parsed = std::fs::read(e.path())
                        .ok()
                        .and_then(|b| rhtn_node::resolution::AnchorEntry::parse(&b).ok());
                    let took = parsed.is_some_and(|entry| anchors.offer(entry, &known));
                    if took {
                        taken += 1;
                    } else {
                        refused += 1;
                        crate::say!(
                            "rhtnd: {}: not an anchor entry this node takes",
                            e.path().display()
                        );
                    }
                }
            }
            tracing::info!(
                target: "daemon",
                step = "anchors_read",
                taken,
                refused,
                "daemon.lifecycle"
            );
        }
        // **a sealed package is reopened on its operator's own session**
        // (`infra-client-requirements.md` §9.4) [author, 2026-11-22]: the
        // closed ones are told to the operator at each attach and to
        // nobody else, and the key comes back on the session whose
        // handshake authenticated them, never over the surface
        if let (Some(root), Some(hosting)) = (cfg.state.clone(), cfg.resources.clone()) {
            let me = public.keyhash;
            let (r, h) = (root.clone(), hosting.clone());
            node_cfg.sealed = Some(Arc::new(move |who| {
                if *who == me {
                    crate::sealing::closed(&r, &h)
                } else {
                    Vec::new()
                }
            }));
            let reopened = reopened.clone();
            node_cfg.on_reopen = Some(Arc::new(move |who, resource, key| {
                if who != me {
                    tracing::info!(target: "daemon", step = "reopen", refused = "not the operator", "daemon.lifecycle");
                    return;
                }
                match crate::sealing::take(&root, &hosting, &resource, &key) {
                    Ok(()) => reopened.notify_one(),
                    Err(why) => crate::say!("rhtnd: a sealed package was not reopened: {why}"),
                }
            }));
        }
        let node = LiveNode::start_with(node_cfg, view, known.clone(), anchors, limits);
        // **a hosted instance's count reaches the member's page, and the
        // member is told it moved** [author, 2026-11-23]: the gateway takes
        // the latest and names whom the principal is, and frame 9 goes to
        // every session that member holds here, carrying nothing
        {
            let (view, sessions) = (node.view.clone(), node.node.clone());
            packages.notices_to(Arc::new(move |instance, principal, count, line| {
                let member = view
                    .lock()
                    .unwrap()
                    .resources
                    .notice(instance, principal, count, line)
                    .map_err(|e| e.to_string())?;
                sessions.send_control(
                    &member,
                    rhtn_archive::catalog::FRAME_PAGE_CHANGED,
                    &rhtn_archive::catalog::page_changed(),
                );
                Ok(())
            }));
        }
        // **a hosted package that imported `rhtn/1:members` may read its own
        // granted in-horizon members** (`infra-client-requirements.md` §9.3,
        // `resource-requirements.md` §3.3), identified solely by pairwise
        // principal (`design` §11.0.2), with their materialised roles and
        // published profile alias if held.
        {
            let view = node.view.clone();
            packages.members_to(Arc::new(move |instance| {
                let v = view.lock().unwrap();
                let subnet = v.primary_subnet();
                v.resources
                    .granted_members(&instance, |m| v.profiles.alias_for(m, subnet.as_ref()))
                    .map_err(|e| e.to_string())
            }));
        }
        // **the record against the address served on** [2026-10-10].  This
        // used to compare against the configured bind, which said "the
        // address has moved" to every containerised node: a node bound to
        // 0.0.0.0 is reached at an address the bind does not name, and a
        // bind on port 0 is served on a port the configuration does not
        // know.  So the bound address is what is compared, a wildcard IP
        // matches any host the record names, and only the port is
        // compared then — which is all the node can know about where it is
        // reached, and the thing a stale record would get wrong
        if let Some((_, named)) = &given_record {
            let bound = node.addr;
            let reached = named.iter().any(|a| {
                a.port() == bound.port() && (bound.ip().is_unspecified() || a.ip() == bound.ip())
            });
            if !reached {
                crate::say!(
                    "rhtnd: the listen address {} is not one the endpoint record names ({}); the address has moved and a new operator-signed record is owed",
                    bound,
                    named
                        .iter()
                        .map(|a| a.to_string())
                        .collect::<Vec<_>>()
                        .join(", ")
                );
            }
        }
        // **the surface's second phase begins here**: with a node in the
        // slot, a record it takes is published at once rather than kept for
        // the next start ([`crate::administration::Surface`]).
        *serving_node.lock().unwrap() = Some(crate::administration::Running {
            node: node.clone(),
            hosts_resources,
        });
        if let Some((bytes, _)) = &given_record {
            node.originate(rhtn_node::store::KIND_ENDPOINT_RECORD, bytes);
        }
        // an instance's credential in force goes to its horizon at once
        // (`wire-format.md` §8.2, §10.1)
        if credential.is_some() {
            let ids = node.ids.lock().unwrap().clone();
            node.view
                .lock()
                .unwrap()
                .push_credential(&node.adjacency, ids.as_slice());
        }

        // **§10.1.3's second repair path**, started here because its
        // interval is the operator's number.  A new adjacency is the
        // first repair path and the node does that itself; this is the
        // one for a frame missed while the session was already up.
        // Zero is an operator saying its links do not lose frames.
        if cfg.reconcile_secs > 0 {
            rhtn_node::runtime::reconcile_every(
                node.view.clone(),
                node.adjacency.clone(),
                Duration::from_secs(cfg.reconcile_secs),
            );
        }

        // upstream, where the configuration names one: a root attaches to
        // nobody (design §14.1.2)
        let upstream = match &cfg.upstream {
            None => None,
            Some((patron, addrs)) => {
                let ccfg = client_config(party.clone(), pins, addrs, patron);
                match node.attach_upstream(&ccfg, *patron).await {
                    rhtn_transport::session::AttachOutcome::Attached(s) => {
                        tracing::info!(
                            target: "daemon",
                            step = "upstream",
                            patron8 = %hex8(patron),
                            attached = true,
                            "daemon.lifecycle"
                        );
                        Some(s)
                    }
                    // an upstream that will not have us is reported and not
                    // fatal: the node still serves what it holds, and a
                    // later attach is the operator's to make
                    other => {
                        tracing::warn!(
                            target: "daemon",
                            step = "upstream",
                            patron8 = %hex8(patron),
                            attached = false,
                            outcome = ?other,
                            "daemon.lifecycle"
                        );
                        crate::say!("rhtnd: upstream {}: {other:?}", hex8(patron));
                        None
                    }
                }
            }
        };
        let presenter = match &credential {
            Some((c, _)) => rhtn_transport::tls::Presenter::Delegated(c.clone()),
            None => rhtn_transport::tls::Presenter::from(
                signer.clone().expect("a seed or a credential"),
            ),
        };
        // the federation listener, where the operator opened one: public,
        // presenting the transport key, taking envelopes for the
        // instances hosted here from other nodes
        if let Some(f) = &cfg.federation
            && let Some(listen) = f.listen
        {
            match crate::federation::listen(listen, &presenter, node.clone()) {
                Ok(bound) => {
                    tracing::info!(target: "daemon", step = "federation", addr = %bound, "daemon.lifecycle");
                    let key: String = presenter
                        .presented_key()
                        .iter()
                        .map(|b| format!("{b:02x}"))
                        .collect();
                    crate::tell!("rhtnd: federation on {bound}, key {key}");
                }
                Err(e) => {
                    return Err(Startup::State(format!("federation.listen {listen}: {e}")));
                }
            }
        }
        let service = Service {
            bell: crate::doorbell::Bell::native(None),
            node,
            presenter,
            keys: cfg.keys.clone(),
            topology: cfg.topology.clone(),
            archive: cfg.archive.clone(),
            hosts_resources,
            _upstream: upstream,
            credential,
            noticed: std::sync::Mutex::new(None),
            stopping,
            endpoint_record: cfg.endpoint_record.clone(),
            anchor_entry: cfg.anchor_entry.clone(),
            surface,
        };
        service.mind_the_run();
        Ok(service)
    }

    /// An instance's run, looked at: new credentials taken from the
    /// directory, the one now in force pushed if it was not, and the
    /// operator told while more than one remains
    /// (`infra-client-requirements.md` §7).  Nothing for a node holding
    /// its seed.
    pub fn mind_the_run(&self) {
        let Some((cred, dir)) = &self.credential else {
            return;
        };
        let operator = self.node.view.lock().unwrap().public.clone();
        let _ = read_run(dir, cred, &operator);
        let ids = self.node.ids.lock().unwrap().clone();
        self.node
            .view
            .lock()
            .unwrap()
            .push_credential(&self.node.adjacency, ids.as_slice());
        let now = self.node.view.lock().unwrap().now();
        let remaining = credentials_remaining(cred, now);
        tracing::info!(
            target: "daemon",
            step = "credentials",
            remaining,
            run_end = cred.run_end().unwrap_or(0),
            "daemon.lifecycle"
        );
        let mut noticed = self.noticed.lock().unwrap();
        if remaining <= NOTICE_AT_CREDENTIALS && *noticed != Some(remaining) {
            *noticed = Some(remaining);
            let end = cred.run_end().unwrap_or(now);
            crate::say!(
                "rhtnd: {remaining} credential{} remain in the run, which ends at {end}: sign the next run",
                if remaining == 1 { "" } else { "s" }
            );
        }
    }

    /// **What this node is, holding and attached to**, for the page it
    /// serves its own operator (`infra-client-requirements.md` §8.1).
    ///
    /// Read under one lock each and nowhere twice: a page showing a count
    /// from one instant beside a count from another describes a state that
    /// never existed, which is the mistake §10.1 names for authorisation
    /// and is no better here.
    pub fn status(&self) -> crate::operator::StatusView {
        crate::operator::StatusView::of(
            &self.node,
            self.credential.as_ref().map(|(c, _)| c),
            self.endpoint_record.as_deref(),
            self.anchor_entry.as_deref(),
        )
    }

    /// What this node's configuration exposes the identities below it to
    /// (`infra-client-requirements.md` §8).  A node always relays payload
    /// for the clients it serves, which is what a serving node is for
    /// (design §14.1.6).
    pub fn exposure(&self) -> crate::operator::ExposureView {
        let view = self.node.view.lock().unwrap();
        let me = view.me();
        let subordinates = view.table.subordinates(&me).len();
        crate::operator::ExposureView::new(
            subordinates,
            true,
            self.hosts_resources,
            view.serving_node.is_some(),
        )
    }

    /// **Ring every doorbell owed**, each on a thread of its own since the
    /// post blocks, and say nothing of any of them
    /// (`infra-client-requirements.md` §6.1: do not log doorbells).
    fn ring_owed(&self) {
        let (owed, now) = {
            let view = self.node.view.lock().unwrap();
            (view.take_rings(), view.now())
        };
        for e in owed {
            let bell = self.bell.clone();
            tokio::task::spawn_blocking(move || {
                let _ = bell.ring(&e, now);
            });
        }
    }

    /// **Routine maintenance** (design §14.1.6, §14.2.4.3): a delivered
    /// message past its retention is removed, and a node key's private half
    /// goes once its grace has run and no queued message is sealed to it.
    /// How many messages and how many keys went.
    pub fn maintain(&self) -> (usize, usize) {
        // the queue first, outside the view: a removal tells the node-key
        // service, which takes the view itself
        let messages = self.node.node.expire();
        let queue = self.node.node.cfg.queue.clone();
        let mut view = self.node.view.lock().unwrap();
        let now = view.now();
        let mut keys = 0;
        for r in view.node_keys.recipients() {
            let held: Vec<u64> = queue.list(&r).iter().map(|m| m.n).collect();
            keys += view.node_keys.prune(&r, &|n| held.contains(&n), now);
        }
        (messages, keys)
    }

    /// **§10.2's periodic pass over the role table**: where a grant's expiry
    /// has passed since the last pass, the grants are re-expanded, so the
    /// rows a lapsed grant wrote go and the sessions they carried end
    /// (§10.5), with no message having arrived
    /// (`resource-requirements.md` §7.1.2). Run on the tick. What was
    /// written and dropped, where a pass ran at all.
    pub fn lapse_grants(&self) -> Option<(usize, usize)> {
        let mut view = self.node.view.lock().unwrap();
        let now = view.now();
        if !view.resources.lapsed(now) {
            return None;
        }
        Some(view.expand_grants())
    }

    /// **One pass of the directive plane** (`rhtn_node::federation`):
    /// each hosted instance told its relationships where it has not been,
    /// handed what waits for it, asked for what it emits, and what it
    /// emits carried to the instances this node hosts. Run on the tick
    /// and after an act on the surface delivers an envelope.
    ///
    /// **A resource is never called while the node's own state is
    /// locked** [2026-10-27]. A pass used to make the backend calls
    /// itself, under `node.view`, so a slow socket service or an
    /// expensive confined package stopped every other thing the node was
    /// doing for as long as it took to answer — and an incoming delivery
    /// could trigger a pass over every hosted instance at once. So each
    /// round plans under the lock, performs the exchanges holding
    /// nothing, and commits under it again; the rounds are bounded, and
    /// one delivery an instance a round keeps a slow instance to its own
    /// round rather than to everyone's.
    /// **One federation pass** (`resource-requirements.md` §3.3): the
    /// rounds this node's own instances owe each other, then what crosses
    /// to other nodes, each outside the view's lock since a far end may
    /// be slow or absent and nothing here waits on it.  What passed, and
    /// what was refused with it.
    pub fn federate(&self) -> rhtn_node::federation::Passed {
        federate_once(&self.node, &self.presenter)
    }

    /// Write back what a restart must find.  Called on the way out, and
    /// safe to call more than once.
    pub fn persist(&self) -> Result<(), std::io::Error> {
        let written = self.write_back();
        tracing::info!(
            target: "daemon",
            step = "persist",
            ok = written.is_ok(),
            "daemon.lifecycle"
        );
        written
    }

    fn write_back(&self) -> Result<(), std::io::Error> {
        // **taken under the lock, written after it**: everything goes
        // into copies at one instant, so the derived state and the store
        // it is a fold of agree, and nothing that needs the view waits on
        // the disk
        let (profiles, archive, store, downline, local_map, derived) = {
            let mut view = self.node.view.lock().unwrap();
            // what is kept of a relationship nobody in the horizon is
            // party to any longer goes before the write
            // (`infra-client-requirements.md` §4.3)
            view.settle_kept();
            (
                view.profiles.clone(),
                view.archive.clone(),
                view.store.persisted(),
                view.downline.encode(),
                view.local_map.encode(),
                view.materialise().encode(),
            )
        };
        profiles.save(&self.keys)?;
        archive.save(&self.archive)?;
        store.save(&self.topology)?;
        std::fs::write(self.topology.join(DOWNLINE), downline)?;
        std::fs::write(self.topology.join(LOCAL_MAP), local_map)?;
        // the derived state last, so it is never newer than the store it
        // claims to be a fold of: a snapshot ahead of its store would be
        // discarded on the next start, which costs a replay, while a
        // snapshot behind is exactly the case the watermark handles
        std::fs::write(self.topology.join(DERIVED), derived)
    }

    /// Serve until signalled, then stop.
    ///
    /// SIGINT and SIGTERM both mean stop. What is in flight finishes on
    /// its own: a delivery half made leaves its message in the store,
    /// which the store contract already guarantees, so the shutdown's only
    /// duty is to write back before the process ends.
    pub async fn run(self) -> Result<(), std::io::Error> {
        let mut term = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())?;
        let mut tick = tokio::time::interval(Duration::from_secs(60));
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        let rings = self.node.view.lock().unwrap().bell.clone();
        let profiles_sync = self.node.view.lock().unwrap().profiles_sync.clone();
        let federating = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let fetching_profiles = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let mut tick_count: u64 = 0;
        let spawn_profile_sync = |node: &Arc<LiveNode>,
                                  guard: &Arc<std::sync::atomic::AtomicBool>,
                                  only_missing: bool| {
            if guard
                .compare_exchange(
                    false,
                    true,
                    std::sync::atomic::Ordering::AcqRel,
                    std::sync::atomic::Ordering::Acquire,
                )
                .is_ok()
            {
                let node = Arc::clone(node);
                let guard = Arc::clone(guard);
                tokio::spawn(async move {
                    let fetched = node.populate_member_profiles(only_missing).await;
                    if fetched > 0 {
                        tracing::info!(
                            target: "daemon",
                            step = "profiles_sync",
                            fetched,
                            only_missing,
                            "daemon.lifecycle"
                        );
                    }
                    guard.store(false, std::sync::atomic::Ordering::Release);
                });
            }
        };
        // Populate any missing aliases for already-granted `rhtn/1:members`
        // members immediately on startup rather than waiting for the first tick.
        spawn_profile_sync(&self.node, &fetching_profiles, true);
        loop {
            tokio::select! {
                // **a doorbell owed is rung now, not on the tick**: the
                // client it is for is away, and the ring is what brings it
                // back (design §14.1.5)
                _ = rings.notified() => {
                    self.ring_owed();
                }
                // Fetch missing `KIND_OWN` display profiles promptly when
                // grants expand or a new peer endpoint arrives.
                _ = profiles_sync.notified() => {
                    spawn_profile_sync(&self.node, &fetching_profiles, true);
                }
                _ = tokio::signal::ctrl_c() => {
                    tracing::info!(target: "daemon", step = "signalled", signal = "SIGINT", "daemon.lifecycle");
                    break;
                }
                _ = term.recv() => {
                    tracing::info!(target: "daemon", step = "signalled", signal = "SIGTERM", "daemon.lifecycle");
                    break;
                }
                // **an act on the operator's surface takes the path a
                // signal takes**, so what is held is written back and
                // nothing in flight is lost
                _ = self.stopping.notified() => {
                    tracing::info!(target: "daemon", step = "signalled", signal = "surface", "daemon.lifecycle");
                    break;
                }
                _ = tick.tick() => {
                    tick_count = tick_count.wrapping_add(1);
                    self.ring_owed();
                    self.mind_the_run();
                    let (messages, keys) = self.maintain();
                    if messages + keys > 0 {
                        tracing::info!(target: "daemon", step = "maintain", messages, keys, "daemon.lifecycle");
                    }
                    // Populate missing granted-member aliases every minute, and
                    // refresh all granted-member aliases every 10 minutes so
                    // alias changes propagate across nodes.
                    spawn_profile_sync(&self.node, &fetching_profiles, !tick_count.is_multiple_of(10));
                    // **federation runs off the async worker threads**: a slow
                    // peer or backend must not stall heartbeats, doorbells, or
                    // signal shutdown; at most one pass runs at a time
                    if federating
                        .compare_exchange(
                            false,
                            true,
                            std::sync::atomic::Ordering::AcqRel,
                            std::sync::atomic::Ordering::Acquire,
                        )
                        .is_ok()
                    {
                        let node = Arc::clone(&self.node);
                        let presenter = self.presenter.clone();
                        let guard = Arc::clone(&federating);
                        tokio::task::spawn_blocking(move || {
                            let passed = federate_once(&node, &presenter);
                            for why in passed.refused {
                                crate::say!("rhtnd: federation: {why}");
                            }
                            guard.store(false, std::sync::atomic::Ordering::Release);
                        });
                    }
                    // a grant whose expiry passed since the last tick
                    // (`infra-client-requirements.md` §10.2's periodic
                    // pass): its rows go now, nothing having arrived
                    if let Some((granted, dropped)) = self.lapse_grants() {
                        tracing::info!(target: "daemon", step = "grants_lapsed", granted, dropped, "daemon.lifecycle");
                    }
                    // the store is written on the tick as well as on the
                    // way out, so a kill that never reaches the handler
                    // loses at most one interval
                    self.persist()?;
                }
            }
        }
        self.persist()
    }
}

/// One federation pass: local delivery/outbox rounds followed by cross-node
/// carry, run outside the view lock (and off Tokio worker threads in
/// [`Service::run`]).
fn federate_once(
    node: &Arc<LiveNode>,
    presenter: &rhtn_transport::tls::Presenter,
) -> rhtn_node::federation::Passed {
    let mut passed = crate::federation::rounds(node);
    // then across to other nodes, outside the lock as well: the far
    // end may be slow or absent, and nothing here waits on it
    let (taken, failed) = crate::federation::carry(node, presenter);
    passed.carried += taken;
    passed.refused.extend(failed);
    if passed.delivered + passed.emitted + passed.carried > 0 || !passed.refused.is_empty() {
        tracing::info!(
            target: "daemon",
            step = "federate",
            delivered = passed.delivered,
            declined = passed.declined,
            emitted = passed.emitted,
            carried = passed.carried,
            refused = passed.refused.len(),
            "daemon.lifecycle"
        );
    }
    passed
}

/// A node with no adoption yet is its own anchor at the empty path: the
/// position a root holds, and what a subordinate carries until its
/// adoption is stored (`wire-format.md` §2.3).
fn position_of(me: &Keyhash) -> rhtn_archive::tx::Locator {
    rhtn_archive::tx::Locator::root(
        *me,
        rhtn_archive::tx::Seqno {
            series: 1,
            counter: 0,
        },
    )
}

fn client_config(
    me: rhtn_transport::tls::Party,
    pins: Pins,
    addrs: &[std::net::SocketAddr],
    patron: &Keyhash,
) -> rhtn_transport::session::ClientConfig {
    let book: std::collections::HashMap<[u8; 32], Vec<std::net::SocketAddr>> =
        std::collections::HashMap::from([(*patron, addrs.to_vec())]);
    let mut bind = rhtn_transport::bind::Binding::default();
    if let Some(c) = me.credential() {
        bind = bind.with_credential(c.clone());
    }
    rhtn_transport::session::ClientConfig {
        me,
        pins,
        bind,
        capabilities: Default::default(),
        attestation: None,
        filter: None,
        sibling_cache: Arc::new(std::sync::Mutex::new(Vec::new())),
        addresses: Arc::new(std::sync::Mutex::new(book)),
        cursors: Default::default(),
        tls: Arc::new(std::sync::Mutex::new(Default::default())),
        connect_timeout: Duration::from_secs(5),
        on_reachability: None,
        log: Default::default(),
    }
}

fn hex8(k: &Keyhash) -> String {
    k[..4].iter().map(|b| format!("{b:02x}")).collect()
}
