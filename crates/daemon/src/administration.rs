//! **The operator's out-of-band surface** (`infra-client-requirements.md`
//! §8): the one channel between an operator's client and the instance they
//! run, carrying the things only their signature can make.
//!
//! **Out of band, and not protocol.** §8.2 settles that administration is
//! reached "the way any other server is reached", and that no request type
//! carries a command and none is owed one. So this is a surface of its own
//! on a socket of its own, speaking HTTP/1.1 through the strict parser the
//! gateway already uses ([`rhtn_node::http`]), and nothing here appears on
//! the wire the protocol defines.
//!
//! **A Unix socket in the node's own state, and no port** [author,
//! 2026-11-27]. The operator's client reaches it through the ssh session
//! it opens to the machine with the key it derives from its seed
//! (`light-client-requirements.md` §10), so the channel is the host's own
//! and encrypted, and arriving on the socket is the authorisation. A
//! hosted package shares the machine's network and not this directory, so
//! it has no way to the surface at all.
//!
//! **It does not read or speak for the node** (§8.1). What crosses inward
//! is an object the *operator* signed, which the node then publishes on its
//! own authority; nothing here composes or signs anything, and the node's
//! own discipline decides whether what arrives is taken.
//!
//! ## Two phases, one surface
//!
//! **Enrolling**, before any credential is in force: the instance has
//! minted a transport keypair nobody gave it
//! ([`crate::service::transport_credential`]) and is waiting for the run
//! its operator's client signs over the public half. It hands that half
//! out and takes the run, and the two records §4.4 says it cannot sign for
//! itself.
//!
//! **Serving**, afterwards, over the same socket and the same routes. **This
//! surface outlives enrolment** [ruled, author, 2026-10-08], and an earlier
//! draft of this module closed it on the argument that a surface outliving
//! what it was for is a standing way in for nothing. That argument was
//! wrong about what it was for: §4.4 has an endpoint record re-signed
//! whenever the address set changes and an anchor entry whenever the
//! subtree size does, §7 has the run renewed before it lapses, and §8.3
//! has the node serve its own administration — **none of which happens
//! once**. An instance whose address moves and has no way to be handed a
//! new record "publishes nothing until [its operator is reachable]", which
//! is the consequence §4.4 says to plan for, and this is the plan.
//!
//! **The run is the commit point, so everything else goes first.**
//! `Credential::add` puts a run in force as it verifies it, which ends the
//! wait in [`crate::service::Service::start`] — and `start` then reads the
//! two records from the paths the configuration names, refusing a path it
//! cannot read. So a page that pushes the run before the records has the
//! node look for a file it has not sent yet. The fetch names what is still
//! wanted for exactly this reason.
//!
//! ## The two legs, and why only one of them needs a secret
//!
//! **Handing a signed thing in needs no authority of its own.** A run is
//! signed by the operator, and [`Credential::add`] verifies that it is the
//! operator's, over *this* transport key, and a delegation. The two records
//! carry the operator's signature over this node's own keyhash, checked
//! here as [`crate::service::Service::start`] checks them. So bytes from
//! any caller are either the operator's or refused, and **no bearer secret
//! guards these routes** — which is what keeps a long-lived surface from
//! being a long-lived credential.
//!
//! **Handing the public half out does.** An on-path answer carrying an
//! attacker's key would have the client sign a run over it, and the
//! attacker would then serve as the operator's node. The only thing a
//! client can share with a host that does not exist yet is what it wrote
//! into the instance's configuration, so the surface carries a **one-time
//! token** there — and the token is used as a MAC key and never sent: the
//! client chooses a nonce, and the answer carries the key with
//! `HMAC-SHA256(token, info || nonce || key)` beside it.
//!
//! **The token is not the transport key and must not be mistaken for one.**
//! Its whole power is to answer a fetch; the transport private key never
//! leaves the instance, which is what design §23.3 is for and what keeps
//! the credential §8.2 warns "can destroy the instance and bill its owner"
//! clear of the instance's identity.
//!
//! **What ordering is not this module's.** Whether an arriving record is
//! newer than the one held is the node's question and it already answers
//! it: `AnchorTable::offer` refuses "a seqno no newer than the one held",
//! and an originated endpoint record meets the store's supersession
//! discipline. So a record is written to disk **only where the node took
//! it**, and a replayed one changes nothing — neither the node's state nor
//! the file a restart would read.
//!
//! **The cryptography is here rather than in `rhtn-crypto`** on purpose:
//! that crate carries what the wire fixes, and this is administration which
//! no document gives an encoding. A second implementation of the node owes
//! nothing to the shape below.

use rhtn_crypto::Identity;
use rhtn_node::grant::{Clause, Grant};
use rhtn_node::http::{self, Reject};
use rhtn_node::resources::Manifest;
use rhtn_node::runtime::LiveNode;
use rhtn_node::store::{Decision, KIND_ENDPOINT_RECORD};
use rhtn_transport::tls::Credential;
use std::collections::BTreeSet;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{UnixListener, UnixStream};

/// The domain separation over the fetch's proof, and the nonce's width:
/// the instance's end of a MAC whose other end is the operator's client,
/// so both read one definition (`rhtn_crypto::enrolment`).
pub use rhtn_crypto::enrolment::{NONCE_BYTES, PROOF_INFO, proof};

/// The most one request may carry. A run's delegations are a few
/// hundred bytes each; this is room for a generous batch and no more, so a
/// caller cannot spend the instance's memory before it serves anything.
pub const MAX_REQUEST: usize = 64 * 1024;

/// How long one caller may hold the listener. Enrolment is a fetch and a
/// push; a connection that takes longer than this is not enrolling.
pub const CALLER_TIMEOUT: Duration = Duration::from_secs(10);

/// **How long an act that reaches this instance's host may take**
/// [author, 2026-11-02]: an install asks the host to pull an image over
/// the machine's own network, which is minutes where it is anything, and
/// is not a stalled caller.
///
/// It bounds the whole exchange, so it is the outer budget; the read is
/// still held to [`CALLER_TIMEOUT`] inside it, because a caller that
/// sends nothing is a stalled caller whatever it was going to ask for.
pub const PACKAGE_TIMEOUT: Duration = Duration::from_secs(300);

/// **How many callers are read at once**: enough that a stalled one or a
/// few leave the operator a way in, and a bound all the same.
pub const READERS: usize = 8;

/// The surface an operator reaches their instance over: what it needs to
/// answer a fetch, to take a run, and to hand the node a record.
pub struct Surface {
    /// The socket it listens on, from the configuration's
    /// `[administration]`.
    pub listen: PathBuf,
    /// **The UDP port this node itself serves its sessions on**, which no
    /// package's media port may be (`infra-client-requirements.md` §9.3)
    /// [author, 2026-11-24].
    pub transport: u16,
    /// **The token, used as a MAC key and never sent**: the instance
    /// proves it holds it when a client fetches, which is what tells a
    /// client at first contact that the machine its ssh session reached is
    /// the one it launched. Nothing else is proved under it: an act is
    /// authorised by arriving on the socket.
    pub token: [u8; 32],
    /// The transport credential, for its public half and to verify a run
    /// into.
    pub credential: Arc<Credential>,
    /// The operator whose signature a run must carry.
    pub operator: Identity,
    /// Where a taken run is written, so it survives a restart: the same
    /// directory `Service::start`'s loop reads.
    pub delegations: PathBuf,
    /// Where this instance's operator-signed endpoint record goes, when the
    /// configuration names a path for one (`infra-client-requirements.md`
    /// §4.4).
    pub endpoint_record: Option<PathBuf>,
    /// Where its operator-signed anchor entry goes, likewise.
    pub anchor_entry: Option<PathBuf>,
    /// **The running node, once there is one.** `None` while enrolling,
    /// which is how the two phases tell themselves apart: with a node, a
    /// record taken is published at once; without one, it is kept for
    /// [`crate::service::Service::start`] to read, which it does after the
    /// loop that waits for the run.
    pub node: Arc<Mutex<Option<Running>>>,
    /// The hosting file and its limits, for a reload.
    pub hosting: Option<(PathBuf, rhtn_resources::Limits)>,
    /// **The surface its hosted instances reach their storage over**
    /// ([`crate::host`]): a package bound here is told where to reach its
    /// block and its log, and the secret that says which instance it is,
    /// exactly as one bound at start is.
    pub packages: std::sync::Arc<crate::host::HostSurface>,
    /// **Where this node keeps who may reach each resource**
    /// ([`crate::grants`]), which is what a grant act rewrites. Absent,
    /// an act has nowhere to persist and refuses rather than changing a
    /// table that would not survive a restart.
    pub grants: Option<PathBuf>,
    /// **Where this node keeps the rows its operator asserts about its
    /// horizon** ([`crate::horizon`]). Absent, an assertion has nowhere to
    /// persist and refuses rather than binding a member who would be gone
    /// at the next restart.
    pub horizon: Option<PathBuf>,
    /// Where this node keeps its packages' blocks and logs
    /// (`infra-client-requirements.md` §9.3), for a reload to provision
    /// against.
    pub state: Option<PathBuf>,
    /// Where the node keeps federation custody, so an open sealed
    /// resource's plane is linked into its sealed directory (§9.4).
    pub federation: Option<PathBuf>,
    /// **Where this instance's own host answers a shell**, where its
    /// operator gave it one: what an install asks to pull and start a
    /// package ([`crate::runner`]).  Absent, this node installs nothing
    /// and says so.
    pub host_shell: Option<SocketAddr>,
    /// Told when an act asks this node to stop; the service's own loop is
    /// waiting on it, so the act triggers the shutdown that exists rather
    /// than inventing one.
    pub stopping: Arc<tokio::sync::Notify>,
    /// **Told when a sealed package was reopened on its operator's
    /// session** (`infra-client-requirements.md` §9.4), so the hosting
    /// file is re-read and the package served as before the machine
    /// restarted.
    pub reopened: Arc<tokio::sync::Notify>,
}

/// **The node once it is up, and the one fact about it the node itself
/// cannot be asked for**: whether this configuration bound a package, which
/// is one of the four things §8's exposure disclosure states.
///
/// The two travel together because they become true together, and a page
/// that had one without the other would be describing a node that is
/// serving with an exposure it cannot state.
pub struct Running {
    /// The node.
    pub node: Arc<LiveNode>,
    /// Whether the hosting file bound at least one package.
    pub hosts_resources: bool,
}

/// One of the two records an instance cannot sign for itself
/// (`infra-client-requirements.md` §4.4): the signature on each is its
/// operator's, so a change of either is something their client signs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Signed {
    /// The endpoint record: where this node answers.
    Endpoint,
    /// The anchor entry: how large the subtree beneath it is.
    Anchor,
}

impl Signed {
    /// The configuration key naming where it is kept, so a refusal tells an
    /// operator which line is missing.
    fn key(self) -> &'static str {
        match self {
            Signed::Endpoint => "endpoint-record",
            Signed::Anchor => "anchor-entry",
        }
    }
}

impl Surface {
    /// The running node, where [`crate::service::Service::start`] has put
    /// one there.
    fn running(&self) -> Option<(Arc<LiveNode>, bool)> {
        self.node
            .lock()
            .unwrap()
            .as_ref()
            .map(|r| (r.node.clone(), r.hosts_resources))
    }

    /// Serve until the caller drops this future.
    ///
    /// **Read side by side, answered one at a time.** A caller that is
    /// slow to ask holds only its own reader, so one stalled connection
    /// does not keep the operator out for the read's whole budget; a
    /// bounded number are read at once ([`READERS`]), and one more is
    /// closed unread rather than queued.  What they ask is still answered
    /// one after another, since an operator is one person and two acts on
    /// one host need no interleaving.
    pub async fn serve(self) {
        // **a socket left by a start that did not end cleanly is in the
        // way of this one**, and nothing else is ever at this path
        let _ = std::fs::remove_file(&self.listen);
        let listener = match UnixListener::bind(&self.listen) {
            Ok(l) => l,
            Err(e) => {
                crate::say!(
                    "rhtnd: the operator's surface: {}: {e}",
                    self.listen.display()
                );
                return;
            }
        };
        // **the owner's alone**: the directory already is, and the socket
        // says so itself rather than leaning on where it was put
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&self.listen, std::fs::Permissions::from_mode(0o600));
        }
        tracing::info!(
            target: "daemon",
            step = "surface_open",
            listen = %self.listen.display(),
            "daemon.lifecycle"
        );
        crate::say!(
            "rhtnd: the operator's surface on {}: fetch /node?nonce=<32 hex> for the \
             transport key, PUT the signed run to /node/run, and the operator-signed records \
             to /node/endpoint-record and /node/anchor-entry",
            self.listen.display()
        );
        let me = Arc::new(self);
        let readers = Arc::new(tokio::sync::Semaphore::new(READERS));
        let turn = Arc::new(tokio::sync::Mutex::new(()));
        loop {
            let accepted = tokio::select! {
                a = listener.accept() => a,
                () = me.reopened.notified() => {
                    let _guard = turn.lock().await;
                    let surface = me.clone();
                    let (code, said) = tokio::task::spawn_blocking(move || surface.reload())
                        .await
                        .unwrap_or_else(|e| (500, format!("reload failed: {e}\n")));
                    if code != 200 {
                        crate::say!("rhtnd: a sealed package reopened and the node did not take it: {said}");
                    }
                    continue;
                }
            };
            let Ok((stream, _)) = accepted else {
                continue;
            };
            let Ok(reading) = readers.clone().try_acquire_owned() else {
                // every reader is taken: this one is closed unread
                continue;
            };
            let (me, turn) = (me.clone(), turn.clone());
            // a caller that stalls holds its own reader and nothing else.
            // **The outer bound is the longer one** ([`PACKAGE_TIMEOUT`]),
            // because an install waits on the host's engine; the read
            // inside it keeps the short one, which is what a stalled
            // caller meets.
            tokio::spawn(async move {
                let _held = reading;
                let _ = tokio::time::timeout(PACKAGE_TIMEOUT, me.exchange(stream, &turn)).await;
            });
        }
        // the listener runs until it is dropped, which the service's own end
        // does to it
    }

    /// One connection: read a request, answer it in its turn, close.
    async fn exchange(self: Arc<Self>, mut stream: UnixStream, turn: &tokio::sync::Mutex<()>) {
        let mut buf = Vec::new();
        let began = std::time::Instant::now();
        let req = loop {
            let mut chunk = [0u8; 4096];
            // **the message itself is held to the short budget**: the
            // long one above is for what answering costs, not for how
            // long a caller may take to ask
            let left = match CALLER_TIMEOUT.checked_sub(began.elapsed()) {
                Some(d) => d,
                None => {
                    let _ = answer(&mut stream, 408, "the request did not all arrive\n").await;
                    return;
                }
            };
            match tokio::time::timeout(left, stream.read(&mut chunk)).await {
                Err(_) => {
                    let _ = answer(&mut stream, 408, "the request did not all arrive\n").await;
                    return;
                }
                Ok(Ok(0)) => return,
                Ok(Ok(n)) => buf.extend_from_slice(&chunk[..n]),
                Ok(Err(_)) => return,
            }
            if buf.len() > MAX_REQUEST {
                let _ = answer(
                    &mut stream,
                    413,
                    "the request is larger than this surface takes\n",
                )
                .await;
                return;
            }
            match http::parse(&buf) {
                Ok(r) => break r,
                // the message has not all arrived: these two are the
                // parser saying so, and everything else is a refusal
                Err(Reject::Malformed("no end of headers"))
                | Err(Reject::Malformed("body short")) => {
                    continue;
                }
                Err(e) => {
                    tracing::warn!(
                        target: "daemon",
                        step = "surface_refused",
                        why = ?e,
                        "daemon.lifecycle"
                    );
                    let _ = answer(&mut stream, 400, "the request does not read\n").await;
                    return;
                }
            }
        };
        let (code, body) = {
            let _turn = turn.lock().await;
            let surface = self.clone();
            let req_for_task = req.clone();
            tokio::task::spawn_blocking(move || surface.answer_to(&req_for_task))
                .await
                .unwrap_or_else(|e| (500, format!("surface task failed: {e}\n")))
        };
        tracing::info!(
            target: "daemon",
            step = "surface_request",
            method = %req.method,
            target = %req.target,
            code,
            "daemon.lifecycle"
        );
        let _ = answer(&mut stream, code, &body).await;
    }

    /// What a request comes to: the status and the body, both decided
    /// without touching the socket so a test can hold this alone.
    ///
    /// **What authorises an act is having arrived** [author, 2026-10-08;
    /// the socket, 2026-11-27]. §8.2 puts administration "out of band,
    /// with everything else about the host", and where the surface binds
    /// is the whole access decision: a socket in a directory that is this
    /// node's alone, which its operator reaches as the machine's own root
    /// over ssh and a hosted package cannot reach at all. So no act
    /// carries a proof, and no secret stands on the machine to prove one
    /// under.
    pub fn answer_to(&self, req: &http::Request) -> (u16, String) {
        let (path, query) = match req.target.split_once('?') {
            Some((p, q)) => (p, Some(q)),
            None => (req.target.as_str(), None),
        };
        match (req.method.as_str(), path) {
            ("GET", "/") | ("GET", "/index.html") => self.page(query),
            ("GET", "/node") => self.fetch(query),
            ("POST", "/node/acknowledge") => self.acknowledge(&req.body),
            // **two routes, kept apart from any peer's** [author,
            // 2026-11-04: "separate routes"]: what arrives here is the
            // operator's own, authorised by arriving on this socket,
            // and needs no downline test. A row asserted by
            // another node is a different authority and will have its own
            // route, gated by `Table::may_assert`.
            ("POST", "/node/horizon") => self.horizon_assert(&req.body),
            ("POST", "/node/horizon/drop") => self.horizon_retract(&req.body),
            ("POST", "/node/grant") => self.grant_add(&req.body),
            ("POST", "/node/grant/narrow") => self.grant_narrow(&req.body),
            ("POST", "/node/grant/drop") => self.grant_drop(&req.body),
            ("POST", "/node/grant/template") => self.grant_template(&req.body),
            ("GET", "/node/acts") => self.declared(),
            ("POST", p) if p.starts_with("/node/act/") => {
                self.invoke(p.trim_start_matches("/node/act/"), &req.body)
            }
            ("GET", "/node/packages") => self.package_list(),
            ("POST", "/node/package/install") => self.package_install(&req.body),
            ("POST", "/node/package/remove") => self.package_remove(&req.body),
            ("POST", "/node/package/relate") => self.relationship(&req.body, true),
            ("POST", "/node/package/unrelate") => self.relationship(&req.body, false),
            ("POST", "/node/package/running") => self.package_said(&req.body, false),
            ("POST", "/node/package/logs") => self.package_said(&req.body, true),
            ("POST", "/node/reload") => self.reload(),
            ("POST", "/node/stop") => self.stop(),
            ("PUT", "/node/run") | ("POST", "/node/run") => self.take_run(&req.body),
            ("PUT", "/node/endpoint-record") | ("POST", "/node/endpoint-record") => {
                self.take_signed(Signed::Endpoint, &req.body)
            }
            (m, p) if p.starts_with("/node/resource/") => self.resource_act(m, p, &req.body),
            ("PUT", "/node/anchor-entry") | ("POST", "/node/anchor-entry") => {
                self.take_signed(Signed::Anchor, &req.body)
            }
            ("GET", _) | ("PUT", _) | ("POST", _) => (
                404,
                "this surface answers GET /, GET /node, GET /node/acts, \
                 POST /node/act/<declared act>, GET /node/packages, \
                 PUT /node/{run,endpoint-record,anchor-entry}, \
                 POST /node/{acknowledge,reload,stop}, \
                 POST /node/grant[/narrow|/drop|/template], \
                 POST /node/package/{install,remove,running,logs}, and for a hosted instance \
                 GET /node/resource/<hex>/federation, GET /node/resource/<hex>/log, \
                 PUT /node/resource/<hex>/envelope and POST /node/resource/<hex>/federate\n"
                    .into(),
            ),
            _ => (405, "this surface answers GET and PUT\n".into()),
        }
    }

    /// **The administration page this node serves its own operator**
    /// (`infra-client-requirements.md` §8.3), rendered by
    /// [`crate::operator::page`].
    ///
    /// **Before the node is up there is no state to show**, so what the
    /// page says then is what the surface is waiting for. An operator who
    /// opens this on a fresh instance should read why it is not serving
    /// rather than an empty table.
    fn page(&self, query: Option<&str>) -> (u16, String) {
        let Some((node, hosts_resources)) = self.running() else {
            let held = |p: &Option<PathBuf>| match p {
                None => "not configured",
                Some(p) if p.exists() => "held",
                Some(_) => "WANTED",
            };
            return (
                200,
                crate::operator::waiting_page(
                    &hex(&self.credential.public()),
                    self.credential.issued().len(),
                    held(&self.endpoint_record),
                    held(&self.anchor_entry),
                ),
            );
        };
        let status = crate::operator::StatusView::of(
            &node,
            Some(&self.credential),
            self.endpoint_record.as_deref(),
            self.anchor_entry.as_deref(),
        );
        let exposure = crate::operator::ExposureView::new(
            status.subordinates,
            true,
            hosts_resources,
            status.patron.is_some(),
        );
        let packages = self.hosting.as_ref().map(|(p, _)| p.as_path());
        let resources = resource_views(&node, self.state.as_deref(), packages);
        let showing = query
            .and_then(|q| q.split('&').find_map(|kv| kv.strip_prefix("resource=")))
            .and_then(unhex)
            .and_then(|b| <[u8; 32]>::try_from(b.as_slice()).ok());
        (
            200,
            crate::operator::page(&status, &exposure, &resources, showing.as_ref()),
        )
    }

    /// **A management act carries no key**, which is what lets an operator
    /// administer from a desktop holding no seed (design §23.3).
    ///
    /// **None of these is what §8.1 and OPS-011 forbid**: no frame is
    /// composed, nothing is replayed, no signature is made and no packet
    /// is approved by hand. They are OPS-012's "explicit management acts".
    fn acting(&self) -> Result<Arc<LiveNode>, (u16, String)> {
        self.running()
            .map(|(n, _)| n)
            .ok_or((409, "this node is not serving yet\n".into()))
    }

    /// **What this instance declares it can be asked for**
    /// ([`crate::acts`]), which is what a client draws its own screens
    /// from.
    ///
    /// **It describes this instant.** The acknowledgement policy decides
    /// a label, the grants that stand decide which grant may be named,
    /// and a package's declared operations travel beside the node's own —
    /// so a client that asks again after an act draws the page as it is
    /// rather than as it was built.
    fn declared(&self) -> (u16, String) {
        let Some((node, _)) = self.running() else {
            return (
                409,
                "this node is not serving yet, so it declares nothing it could be asked for\n"
                    .into(),
            );
        };
        let installed: Vec<[u8; 32]> = self
            .hosting
            .as_ref()
            .and_then(|(p, _)| crate::packages::read(p).ok())
            .map(|ps| ps.iter().map(|p| p.resource).collect())
            .unwrap_or_default();
        let acknowledging = node.view.lock().unwrap().ack_policy.is_some();
        let packages = self.hosting.as_ref().map(|(p, _)| p.as_path());
        let views: Vec<(crate::operator::ResourceView, bool)> =
            resource_views(&node, self.state.as_deref(), packages)
                .into_iter()
                .map(|v| {
                    let mine = installed.contains(&v.resource);
                    (v, mine)
                })
                .collect();
        (
            200,
            format!("{}\n", crate::acts::declaration(acknowledging, &views)),
        )
    }

    /// **Invoke one declared act by name**, which is the one route a
    /// client needs beyond the declaration itself.
    ///
    /// **The declared parameter names are the field names the act
    /// reads**, so an invocation body is the body the implementing route
    /// already takes and nothing is translated here. What this adds is
    /// the name: a client that knows `/node/act/<name>` and the
    /// declaration knows the whole surface, and the routes beneath are
    /// the node's own business — which is what §8.3 means by a surface
    /// that *"matches its software"*.
    ///
    /// **An unknown name is a 404 that names the declaration**, because a
    /// client meeting one is a client built against another version and
    /// the thing it needs is to go and read.
    fn invoke(&self, name: &str, body: &[u8]) -> (u16, String) {
        match name {
            "acknowledge" => self.acknowledge(body),
            "reload" => self.reload(),
            "stop" => self.stop(),
            "grant" => self.grant_add(body),
            "grant-narrow" => self.grant_narrow(body),
            "grant-drop" => self.grant_drop(body),
            "grant-template" => self.grant_template(body),
            "install" => self.package_install(body),
            "remove" => self.package_remove(body),
            "relate" => self.relationship(body, true),
            "unrelate" => self.relationship(body, false),
            "running" => self.package_said(body, false),
            "logs" => self.package_said(body, true),
            "upgrade" => self.node_upgrade(body),
            "runner-refresh" => self.runner_refresh(body),
            "move" => self.node_move(body),
            "emoji-add" => self.emoji_add(body),
            "emoji-remove" => self.emoji_remove(body),
            other => (
                404,
                format!(
                    "`{other}` is not an act this node declares. GET /node/acts is the \
                     list, and `{SURFACE}` is the vocabulary it is written in\n",
                    SURFACE = crate::acts::SURFACE
                ),
            ),
        }
    }

    /// **The host's shell, where this instance's operator gave it one.**
    fn shell(&self) -> Result<crate::runner::Shell, (u16, String)> {
        let Some(at) = self.host_shell else {
            return Err((
                409,
                "this node names no `[administration] host-shell`, so it cannot ask its own \
                 host to start anything: it installs nothing, and reports this rather than failing \
                 an install for a reason it invented\n"
                    .into(),
            ));
        };
        crate::runner::Shell::of(at).map_err(|why| (409, format!("{why}\n")))
    }

    /// **Install a package on this instance's own host** [author,
    /// 2026-11-02], which is the act an operator with no shell makes
    /// instead of having one.
    ///
    /// ## What it is, and what each party contributes
    ///
    /// Installing a package is five things
    /// (`infra-client-requirements.md` §9, §9.4): the image on the
    /// machine, the package's manifest where the node reads it, an entry
    /// in the hosting file, the package running on a port of its own, and
    /// the node having re-read both. **Nothing of it is a protocol act
    /// and nothing of it touches the operator's seed.**
    ///
    /// - **The client brings the key**, the restricted one derived from
    ///   its operator's signing seed (`rhtn_crypto::ssh::host_runner_key`),
    ///   for this act and no other: the node is handed it, uses it, and
    ///   keeps nothing ([`crate::runner`]).
    /// - **The client brings the package's manifest**, which is the
    ///   package's own declaration relayed rather than the operator's
    ///   statement about it — an operator writing role names into their
    ///   node's configuration would be declaring them on the package's
    ///   behalf (§9.1, [`crate::hosting`]).
    /// - **The node brings the record**, so the entry it generates
    ///   survives a restart and a removal names what an install made
    ///   ([`crate::packages`]).
    /// - **The host brings the engine**, and decides what it will be
    ///   asked for: the runner's vocabulary and nothing else.
    ///
    /// ## Both or neither
    ///
    /// The image is pulled before anything is written, so a reference the
    /// machine cannot fetch changes nothing. The node re-reads its
    /// configuration before the package is started, so a manifest it
    /// refuses leaves nothing running. **And either failing puts the
    /// record and the hosting file back as they were and re-reads them**,
    /// which is the discipline a grant act already follows: what is in
    /// force is what is on disk.
    ///
    /// ## Who may reach it afterwards: nobody, yet
    ///
    /// No grant is written. §7 has a package's roles start bound to
    /// nobody, and that is the state a package just installed should be
    /// in — the operator decides who may reach it as a second, explicit
    /// act. The answer says so rather than leaving them to discover it.
    fn package_install(&self, body: &[u8]) -> (u16, String) {
        if self.acting().is_err() {
            return (409, "this node is not serving yet\n".into());
        }
        let Some((hosting, _)) = self.hosting.clone() else {
            return (
                409,
                "the configuration names no `resources` file, so there is nowhere to write down \
                 what this node hosts\n"
                    .into(),
            );
        };
        let shell = match self.shell() {
            Ok(s) => s,
            Err(e) => return e,
        };
        let f = form(body);
        let key = match runner_key(&f) {
            Ok(k) => k,
            Err(e) => return e,
        };
        let used_ports: Vec<u16> = crate::packages::read(&hosting)
            .map(|list| list.into_iter().map(|pkg| pkg.port).collect())
            .unwrap_or_default();
        let mut want = match asked(&f, &used_ports) {
            Ok(w) => w,
            Err(why) => return (400, format!("{why}\n")),
        };
        // **sealed where the person ticked it** (`infra-client-requirements.md`
        // §9.4) [author, 2026-11-22], and kept by an install of a resource
        // sealed before. **Its key never comes this way**: this surface's
        // requests cross the network in the clear, so the storage is sealed
        // under the key the operator's client brings on its own session
        // when it next attaches, and until then the package is closed
        let was_sealed = self
            .state
            .as_deref()
            .is_some_and(|root| crate::sealing::is_sealed(root, &want.resource));
        want.sealed = field(&f, "sealed") == "on" || was_sealed;
        if want.sealed && self.state.is_none() {
            return (
                400,
                "this node keeps no state directory (`state` in the configuration), so it can \
                 seal nothing\n"
                    .into(),
            );
        }
        if want.sealed
            && let Some(root) = self.state.as_deref()
            && !was_sealed
            && let Err(why) = crate::sealing::probe(root)
        {
            return (400, format!("{why}\n"));
        }
        let manifest = field(&f, "manifest");
        if manifest.trim().is_empty() {
            return (
                400,
                "an install carries the package's own manifest as `manifest`: what a package \
                 declares is the package's, and this node writes it where it reads it rather \
                 than composing one on the package's behalf\n"
                    .into(),
            );
        }
        // Validate the manifest locally BEFORE spending time pulling the image
        // over SSH (`infra-client-requirements.md` §9.3, §9.4).
        let probe_manifest = std::env::temp_dir().join(format!(
            "rhtn-manifest-check-{}-{}.toml",
            std::process::id(),
            hex(&want.resource)
        ));
        if std::fs::write(&probe_manifest, manifest).is_ok() {
            let checked = crate::hosting::read_manifest(&probe_manifest);
            let _ = std::fs::remove_file(&probe_manifest);
            if let Err(why) = checked {
                return (
                    400,
                    format!("this node did not take the package: {why}\nnothing changed\n"),
                );
            }
        }
        // **what this node already installed**, which is what the entry
        // is generated from and what a failure is put back to
        let was = match crate::packages::read(&hosting) {
            Ok(w) => w,
            Err(why) => return (500, format!("{why}\n")),
        };
        if let Some(other) = was
            .iter()
            .find(|p| p.port == want.port && p.resource != want.resource)
        {
            return (
                400,
                format!(
                    "`{}` already listens on 127.0.0.1:{}: two resources at one address is one \
                     resource answering for both\n",
                    hex(&other.resource),
                    want.port
                ),
            );
        }
        // **the image first**: a reference the machine cannot fetch
        // changes nothing on it
        let pulled = match shell.ask(&key, &["pull", &want.image]) {
            Ok(said) => said,
            Err(why) => return (502, format!("the image was not pulled: {why}\n")),
        };

        if was.iter().any(|p| p.resource == want.resource && p.sealed) {
            want.sealed = true;
        }
        // **and its icon, read out of the image by the host** (§9.4)
        // [author, 2026-11-25]: a file of the package's that becomes this
        // node's to show, with nothing of the package run to give it. A
        // host whose runner predates the verb refuses it, and the package
        // is installed with no icon
        let icon = shell
            .ask(&key, &["icon", &want.image])
            .ok()
            .and_then(|said| crate::packages::icon_said(&said));
        let manifest_at = crate::packages::manifest_at(&hosting, &want.resource);
        let held_manifest = std::fs::read(&manifest_at).ok();
        let held_icon = crate::packages::read_icon(&manifest_at).ok().flatten();
        let mut now: Vec<crate::packages::Package> = was
            .iter()
            .filter(|p| p.resource != want.resource)
            .cloned()
            .collect();
        now.push(want.clone());
        let name = crate::packages::Package::name(&want.resource);

        // what putting it back means, wherever this goes wrong after here
        let undo = || {
            match &held_manifest {
                Some(bytes) => {
                    let _ = std::fs::write(&manifest_at, bytes);
                }
                None => {
                    let _ = std::fs::remove_file(&manifest_at);
                }
            }
            let _ = crate::packages::write_icon(&manifest_at, held_icon.as_ref());
            let _ = crate::packages::write(&hosting, &was);
            let _ = self.reload();
        };

        if let Some(dir) = manifest_at.parent()
            && let Err(e) = std::fs::create_dir_all(dir)
        {
            return (500, format!("{}: {e}\n", dir.display()));
        }
        if let Err(e) = std::fs::write(&manifest_at, manifest) {
            return (500, format!("{}: {e}\n", manifest_at.display()));
        }
        if let Err(why) = crate::packages::write_icon(&manifest_at, icon.as_ref()) {
            undo();
            return (500, format!("{why}; nothing changed\n"));
        }
        if let Err(why) = crate::packages::write(&hosting, &now) {
            undo();
            return (500, format!("{why}; nothing changed\n"));
        }
        // **the node re-reads before the package is started**: a manifest
        // this host will not admit leaves nothing running
        let (code, said) = self.reload();
        if code != 200 {
            undo();
            return (
                400,
                format!("this node did not take the package: {said}\nnothing changed\n"),
            );
        }
        // **a sealed package whose storage is closed must not start**
        // (`infra-client-requirements.md` §9.4: "While it is closed, it is
        // unavailable and nothing of it runs... start nothing of it").
        let sealed_closed = want.sealed
            && !self
                .state
                .as_deref()
                .is_some_and(|root| crate::sealing::is_open(root, &want.resource));
        let (block_said, started) = if sealed_closed {
            (
                "sealed storage: installed closed; waiting for your device to attach and open it"
                    .to_string(),
                "not started (sealed storage is closed)".to_string(),
            )
        } else {
            let mut request: Vec<String> = vec!["start".into(), name.clone(), want.image.clone()];
            let block_bytes: Option<u64> = crate::hosting::read_manifest(&manifest_at)
                .ok()
                .and_then(|m| {
                    (m.budget.block_bytes.is_some()
                        || m.imports.iter().any(|i| i == "rhtn/1:block"))
                    .then(|| {
                        m.budget
                            .block_bytes
                            .unwrap_or(crate::hosting::DEFAULT_BLOCK_BYTES)
                    })
                });
            // **a sealed package's block is on the surface and never mounted** (§9.4)
            let block_bytes =
                block_bytes.filter(|_| !want.sealed && block_bytes.unwrap_or(0) >= 4096);
            if let Some(b) = block_bytes {
                request.push(format!("block={b}"));
            }
            request.extend(want.arguments());
            request.push("--secret".into());
            request.push(crate::host::hex_secret(&crate::hosting::instance_secret(
                self.state.as_deref(),
                &want.resource,
            )));
            let words: Vec<&str> = request.iter().map(String::as_str).collect();
            let started = match shell.ask(&key, &words) {
                Ok(s) => s,
                Err(why) => {
                    undo();
                    return (
                        502,
                        format!("the host did not start it: {why}\nnothing changed\n"),
                    );
                }
            };
            let (block, block_said) = crate::packages::block_said(&started, block_bytes.is_some());
            if block.is_some() {
                if let Some(p) = now.iter_mut().find(|p| p.resource == want.resource) {
                    p.block = block.clone();
                }
                if let Err(why) = crate::packages::write(&hosting, &now) {
                    let _ = shell.ask(&key, &["stop", &name]);
                    undo();
                    return (
                        500,
                        format!(
                            "the package started and its block could not be recorded: {why}; rolled back\n"
                        ),
                    );
                }
                let (code, said) = self.reload();
                if code != 200 {
                    let _ = shell.ask(&key, &["stop", &name]);
                    undo();
                    return (
                        500,
                        format!(
                            "the package started and the node did not take its block path: {said}; rolled back\n"
                        ),
                    );
                }
                if let Some(root) = self.state.as_deref() {
                    let _ = std::fs::remove_dir(root.join("blocks").join(hex(&want.resource)));
                }
            }
            (block_said, started)
        };
        tracing::info!(
            target: "daemon",
            step = "surface_act",
            act = "install",
            resource = %hex(&want.resource),
            image = %want.image,
            port = want.port,
            "daemon.lifecycle"
        );
        // **the installing operator always holds all declared roles**
        // (`infra-client-requirements.md` §9.4, `light-client-requirements.md` §10):
        // ensure a permanent named grant for `want.owner` covering every
        // declared role is persisted and materialised immediately, so hitting
        // Back on the post-install screen never locks the operator out. On an
        // upgrade the existing owner grant is updated in place to match any
        // newly declared roles, while all other grants are kept untouched.
        let total_grants = if let Ok(node) = self.acting() {
            let mut view = node.view.lock().unwrap();
            let declared = view
                .resources
                .binding(&want.resource)
                .map(|b| b.declared.roles.clone())
                .unwrap_or_default();
            let was = view.resources.grants_for(&want.resource).to_vec();
            let mut grants = was.clone();
            let is_owner_grant = |g: &Grant| {
                g.until.is_none() && g.clauses.as_slice() == [Clause::Named { who: want.owner }]
            };
            if let Some(existing) = grants.iter_mut().find(|g| is_owner_grant(g)) {
                existing.roles = declared;
            } else {
                grants.insert(
                    0,
                    Grant {
                        roles: declared,
                        clauses: vec![Clause::Named { who: want.owner }],
                        until: None,
                    },
                );
            }
            if grants != was
                && view
                    .resources
                    .set_grants(want.resource, grants.clone())
                    .is_ok()
            {
                if let Some(dir) = self.grants.as_deref()
                    && let Err(e) = crate::grants::write_for(dir, &want.resource, &grants)
                {
                    tracing::warn!(
                        target: "daemon",
                        resource = %hex(&want.resource),
                        error = %e,
                        "daemon.install.owner_grant_persist_failed"
                    );
                }
                view.expand_grants();
            }
            view.resources.grants_for(&want.resource).len()
        } else {
            0
        };
        let reach = match total_grants {
            0 => "grants none\nnext nobody may reach it until a role is granted on it".to_string(),
            1 => "grants owner\nnext you hold all declared roles; nobody else may reach it until a role is granted on it".to_string(),
            n => format!("grants {n}, kept from before"),
        };
        (
            200,
            format!(
                "installed {}\nname rhtn-pkg-{name}\nimage {}\naddress 127.0.0.1:{}\nblock {}\nicon {}\nauthority \
                 {}\nowner {}\n{reach}\npulled {}\nstarted {}\n",
                hex(&want.resource),
                want.image,
                want.port,
                block_said,
                match &icon {
                    Some(i) => format!("{}, {} bytes, from its image", i.media, i.bytes.len()),
                    None => "none: its image carries none this host could read".into(),
                },
                want.authority,
                hex(&want.owner),
                pulled.trim(),
                started.trim(),
            ),
        )
    }

    /// **Remove a package this node installed**: the container stopped,
    /// the entry dropped, the configuration re-read.
    ///
    /// **A container already gone is not a failure.** An operator
    /// removing a package whose process died, or whose machine was
    /// rebuilt, is removing it from the node's configuration, which is
    /// the part this act is about; what the host said is reported rather
    /// than refused.
    ///
    /// **What is kept**: the grants, the relationships, the storage
    /// block, the log and the jobs. A removal is how an operator upgrades — it is a removal and
    /// an install of the same resource — and an upgrade that silently
    /// dropped who may reach the package, or its data, would be the worse
    /// surprise. The answer names what was left behind.
    fn package_remove(&self, body: &[u8]) -> (u16, String) {
        if self.acting().is_err() {
            return (409, "this node is not serving yet\n".into());
        }
        let Some((hosting, _)) = self.hosting.clone() else {
            return (409, "the configuration names no `resources` file\n".into());
        };
        let shell = match self.shell() {
            Ok(s) => s,
            Err(e) => return e,
        };
        let f = form(body);
        let key = match runner_key(&f) {
            Ok(k) => k,
            Err(e) => return e,
        };
        let Some(resource) = unhex(field(&f, "resource"))
            .and_then(|b| <[u8; 32]>::try_from(b.as_slice()).ok())
            .map(|k: [u8; 32]| k)
        else {
            return (400, "a resource is 64 lower-case hex digits\n".into());
        };
        let was = match crate::packages::read(&hosting) {
            Ok(w) => w,
            Err(why) => return (500, format!("{why}\n")),
        };
        if !was.iter().any(|p| p.resource == resource) {
            return (
                404,
                "this node installed no such package through its surface. A resource its \
                 operator wrote into the hosting file by hand is theirs to remove there\n"
                    .into(),
            );
        }
        let name = crate::packages::Package::name(&resource);
        let stopped = match shell.ask(&key, &["stop", &name]) {
            Ok(said) => format!("stopped {}", said.trim()),
            Err(why) => format!("the host said: {why}"),
        };
        let now: Vec<crate::packages::Package> = was
            .iter()
            .filter(|p| p.resource != resource)
            .cloned()
            .collect();
        if let Err(why) = crate::packages::write(&hosting, &now) {
            return (500, format!("{why}; nothing changed\n"));
        }
        let (code, said) = self.reload();
        if code != 200 {
            let _ = crate::packages::write(&hosting, &was);
            let _ = self.reload();
            return (
                400,
                format!("this node did not re-read its configuration: {said}\nnothing changed\n"),
            );
        }
        let manifest_at = crate::packages::manifest_at(&hosting, &resource);
        let _ = std::fs::remove_file(&manifest_at);
        let _ = crate::packages::write_icon(&manifest_at, None);
        tracing::info!(
            target: "daemon",
            step = "surface_act",
            act = "remove",
            resource = %hex(&resource),
            "daemon.lifecycle"
        );
        (
            200,
            format!(
                "removed {}\n{stopped}\nkept the grants, the relationships, the storage block \
                 and the log: a removal is also how a package is upgraded\n",
                hex(&resource)
            ),
        )
    }

    /// **Set or withdraw one federation relationship of a package this
    /// node installed** (`infra-client-requirements.md` §9.2: "written in
    /// your hosting configuration beside the resource"), which an operator
    /// with no shell could not otherwise reach.
    ///
    /// Written into the node's own record and generated into the
    /// package's entry, then re-read, so the instance is told at once and a
    /// relationship withdrawn revokes the work it authorised, both by the
    /// reload a hand edit gets. **A resource its operator wrote into the
    /// hosting file by hand keeps its relationships there**, where the
    /// node does not write.
    fn relationship(&self, body: &[u8], adding: bool) -> (u16, String) {
        if self.acting().is_err() {
            return (409, "this node is not serving yet\n".into());
        }
        let Some((hosting, _)) = self.hosting.clone() else {
            return (409, "the configuration names no `resources` file\n".into());
        };
        let f = form(body);
        let keyhash = |name: &str| {
            unhex(field(&f, name)).and_then(|b| <[u8; 32]>::try_from(b.as_slice()).ok())
        };
        let Some(resource) = keyhash("resource") else {
            return (400, "a resource is 64 lower-case hex digits\n".into());
        };
        let Some(instance) = keyhash("instance") else {
            return (
                400,
                "the related instance is its resource keyhash, 64 lower-case hex digits\n".into(),
            );
        };
        let related =
            match crate::packages::Related::named(field(&f, "relation"), field(&f, "group")) {
                Ok(r) => r,
                Err(why) => return (400, format!("{why}\n")),
            };
        let packages = match crate::packages::read(&hosting) {
            Ok(p) => p,
            Err(why) => return (500, format!("{why}\n")),
        };
        if !packages.iter().any(|p| p.resource == resource) {
            return (
                404,
                "this node installed no such package through its surface. A resource its \
                 operator wrote into the hosting file by hand is related there\n"
                    .into(),
            );
        }
        let was = match crate::packages::read_relations(&hosting) {
            Ok(w) => w,
            Err(why) => return (500, format!("{why}\n")),
        };
        let same = |r: &crate::packages::Relation| {
            r.resource == resource && r.related == related && r.instance == instance
        };
        let mut now = was.clone();
        let said = if adding {
            let at = match (field(&f, "address"), field(&f, "presents")) {
                ("", "") => None,
                (a, k) if !a.is_empty() && !k.is_empty() => {
                    let Ok(address) = a.parse::<std::net::SocketAddr>() else {
                        return (400, format!("`{a}` is not an address and port\n"));
                    };
                    let Some(key) = unhex(k).and_then(|b| <[u8; 32]>::try_from(b.as_slice()).ok())
                    else {
                        return (
                            400,
                            "the key a listener presents is 64 lower-case hex digits\n".into(),
                        );
                    };
                    Some((address, key))
                }
                _ => {
                    return (
                        400,
                        "where another node hosts it is its listener and the key it presents, \
                         both or neither\n"
                            .into(),
                    );
                }
            };
            if instance == resource {
                return (400, "an instance is not its own relationship\n".into());
            }
            if was.iter().any(same) {
                return (409, format!("it is {related} of this one already\n"));
            }
            if related == crate::packages::Related::Patron
                && let Some(p) = was
                    .iter()
                    .find(|r| r.resource == resource && r.related == related)
            {
                return (
                    409,
                    format!(
                        "it has a patron's instance already, {}: withdraw that one first\n",
                        hex(&p.instance)
                    ),
                );
            }
            if let Some(loc) = at
                && let Some((there, _)) = was
                    .iter()
                    .filter(|r| r.resource == resource && r.instance == instance)
                    .find_map(|r| r.at)
                    .filter(|l| *l != loc)
            {
                return (
                    409,
                    format!(
                        "that instance is reached at {there} already: one instance is at one \
                         node, so withdraw the relationship that says so first\n"
                    ),
                );
            }
            now.push(crate::packages::Relation {
                resource,
                related: related.clone(),
                instance,
                at,
            });
            let located = at
                .or_else(|| {
                    was.iter()
                        .filter(|r| r.resource == resource && r.instance == instance)
                        .find_map(|r| r.at)
                })
                .map_or(
                    "where no node is named for it, this node carries to it only if it hosts \
                     it, and what is emitted for it otherwise waits on this page as pending"
                        .to_string(),
                    |(a, _)| format!("reached at {a}"),
                );
            format!(
                "related {} as {related} of {}\n{located}\n",
                hex(&instance),
                hex(&resource)
            )
        } else {
            now.retain(|r| !same(r));
            if now.len() == was.len() {
                return (404, format!("it is not {related} of this one\n"));
            }
            format!(
                "withdrew {} as {related} of {}\nthe work it authorized stops with it, both \
                 ways, as shown on this page\n",
                hex(&instance),
                hex(&resource)
            )
        };
        if let Err(why) = crate::packages::write_relations(&hosting, &now, &packages) {
            let _ = crate::packages::write_relations(&hosting, &was, &packages);
            return (500, format!("{why}; nothing changed\n"));
        }
        let (code, reread) = self.reload();
        if code != 200 {
            let _ = crate::packages::write_relations(&hosting, &was, &packages);
            let _ = self.reload();
            return (
                400,
                format!("this node did not re-read its configuration: {reread}\nnothing changed\n"),
            );
        }
        tracing::info!(
            target: "daemon",
            step = "surface_act",
            act = if adding { "relate" } else { "unrelate" },
            resource = %hex(&resource),
            "daemon.lifecycle"
        );
        (200, said)
    }

    /// **What this node installed through its own surface**, as its record
    /// holds it: what the operator's client reads to draw them.
    ///
    /// It reads the record and does not ask the host, so it needs no key.
    /// What is *running* is the host's answer to a `list`, which the act
    /// below carries a key for.
    fn package_list(&self) -> (u16, String) {
        let Some((hosting, _)) = self.hosting.clone() else {
            return (409, "the configuration names no `resources` file\n".into());
        };
        match crate::packages::read(&hosting) {
            Err(why) => (500, format!("{why}\n")),
            Ok(ps) => {
                let mut out = format!("packages {}\n", ps.len());
                for p in &ps {
                    out.push_str(&format!(
                        "package {} rhtn-pkg-{} {} 127.0.0.1:{} {}\n",
                        hex(&p.resource),
                        crate::packages::Package::name(&p.resource),
                        p.image,
                        p.port,
                        p.authority
                    ));
                }
                (200, out)
            }
        }
    }

    /// **What the host says about the packages it is running**, and what
    /// one of them wrote: the runner's `list` and `logs`, carried through
    /// so an operator with no shell can read them.
    ///
    /// This is the package's *process* output, as the engine kept it. The
    /// instance's own log — what it wrote through the host binding §9.3
    /// gives it — is `GET /node/resource/<hex>/log`, which is a different
    /// thing and needs no key.
    fn package_said(&self, body: &[u8], logs: bool) -> (u16, String) {
        let shell = match self.shell() {
            Ok(s) => s,
            Err(e) => return e,
        };
        let f = form(body);
        let key = match runner_key(&f) {
            Ok(k) => k,
            Err(e) => return e,
        };
        let request: Vec<String> = if logs {
            let Some(resource) = unhex(field(&f, "resource"))
                .and_then(|b| <[u8; 32]>::try_from(b.as_slice()).ok())
                .map(|k: [u8; 32]| k)
            else {
                return (400, "a resource is 64 lower-case hex digits\n".into());
            };
            let lines = match field(&f, "lines") {
                "" => "40".to_string(),
                n => match n.parse::<usize>() {
                    Ok(n) if n <= 500 => n.to_string(),
                    _ => return (400, "a line count is a number, at most 500\n".into()),
                },
            };
            vec![
                "logs".into(),
                crate::packages::Package::name(&resource),
                lines,
            ]
        } else {
            vec!["list".into()]
        };
        let words: Vec<&str> = request.iter().map(String::as_str).collect();
        match shell.ask(&key, &words) {
            Ok(said) => (200, said),
            Err(why) => (502, format!("{why}\n")),
        }
    }

    /// **Upgrade this node in place** (`infra-client-requirements.md`
    /// §9.4) [author, 2026-11-04]: the host's runner pulls the image first,
    /// so a pull that fails changes nothing, then replaces this node on it
    /// with the same address and state. **This process may be gone before
    /// it answers**, since the replacement removes it; what it can say, it
    /// says.
    fn node_upgrade(&self, body: &[u8]) -> (u16, String) {
        let shell = match self.shell() {
            Ok(s) => s,
            Err(e) => return e,
        };
        let f = form(body);
        let key = match runner_key(&f) {
            Ok(k) => k,
            Err(e) => return e,
        };
        let image = field(&f, "image").trim();
        if image.is_empty()
            || image.len() > 512
            || image.starts_with('-')
            || !image
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"./:@_-".contains(&b))
        {
            return (
                400,
                "an image is a registry reference — letters, digits and ./:@_- — and nothing a \
                 shell or the engine would read as a flag\n"
                    .into(),
            );
        }
        tracing::info!(
            target: "daemon",
            step = "surface_act",
            act = "upgrade",
            image = %image,
            "daemon.lifecycle"
        );
        match shell.ask(&key, &["node-upgrade", image]) {
            Ok(said) => (
                202,
                format!(
                    "upgrading to {image}\n{}\nthis node is being replaced; its page answers \
                     again when the new one is up\n",
                    said.trim()
                ),
            ),
            Err(why) => (502, format!("the host did not take the upgrade: {why}\n")),
        }
    }

    /// **Move this node to another of the operator's machines**
    /// (`infra-client-requirements.md` §9.4) [author, 2026-11-16]: the
    /// host sends the state and the blocks, machine to machine, to the one
    /// whose host key the operator's client minted at its launch. The key
    /// goes on standard input with that host key, so the host can open
    /// the receiver with it and pin what answers; this node keeps neither.
    fn node_move(&self, body: &[u8]) -> (u16, String) {
        let shell = match self.shell() {
            Ok(s) => s,
            Err(e) => return e,
        };
        let f = form(body);
        let key = match runner_key(&f) {
            Ok(k) => k,
            Err(e) => return e,
        };
        let to = field(&f, "to").trim();
        if to.parse::<std::net::Ipv4Addr>().is_err() {
            return (
                400,
                "`to` is the IPv4 address of the machine to move to\n".into(),
            );
        }
        let host = field(&f, "host").trim();
        let well_formed = host.strip_prefix("ssh-ed25519 ").is_some_and(|b| {
            !b.is_empty()
                && b.bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"+/=".contains(&c))
        });
        if !well_formed {
            return (
                400,
                "`host` is the receiving machine's host key, `ssh-ed25519 <base64>`: the node \
                 goes to a machine pinned or to none\n"
                    .into(),
            );
        }
        tracing::info!(
            target: "daemon",
            step = "surface_act",
            act = "move",
            to = %to,
            "daemon.lifecycle"
        );
        let input = zeroize::Zeroizing::new(format!("{}\n{host}\n", key.trim_end()));
        match shell.ask_with(&key, &["node-send", to], Some(input.as_bytes())) {
            Ok(said) => (
                202,
                format!(
                    "{}\nthis node is leaving for {to}; its page answers there when it is up\n",
                    said.trim()
                ),
            ),
            Err(why) => (502, format!("the host did not take the move: {why}\n")),
        }
    }

    /// **Hand the host a newer runner, signed by the operator**
    /// (`infra-client-requirements.md` §9.4) [author, 2026-11-16]. This
    /// node carries the bytes and cannot forge them: the signature is the
    /// operator's own host key's, which no instance holds, and the runner
    /// checks it before it writes anything.
    fn runner_refresh(&self, body: &[u8]) -> (u16, String) {
        let shell = match self.shell() {
            Ok(s) => s,
            Err(e) => return e,
        };
        let f = form(body);
        let key = match runner_key(&f) {
            Ok(k) => k,
            Err(e) => return e,
        };
        let signature = field(&f, "signature");
        let runner = field(&f, "runner");
        if !signature.starts_with("-----BEGIN SSH SIGNATURE-----\n")
            || !signature
                .trim_end()
                .ends_with("-----END SSH SIGNATURE-----")
        {
            return (
                400,
                "a runner comes with its signature, armored as ssh-keygen writes one\n".into(),
            );
        }
        if runner.is_empty() || !runner.starts_with("#!") {
            return (400, "the runner is the script itself\n".into());
        }
        let mut input = signature.trim_end().to_string();
        input.push('\n');
        input.push_str(runner);
        tracing::info!(
            target: "daemon",
            step = "surface_act",
            act = "runner-refresh",
            bytes = runner.len(),
            "daemon.lifecycle"
        );
        match shell.ask_with(&key, &["runner-refresh"], Some(input.as_bytes())) {
            Ok(said) => (200, said),
            Err(why) => (502, format!("the host did not take the runner: {why}\n")),
        }
    }

    /// The standing acknowledgement policy (design §11.2.1): whether every
    /// adoption beneath this node is countersigned as it is stored.
    fn acknowledge(&self, body: &[u8]) -> (u16, String) {
        let Ok(node) = self.acting() else {
            return (409, "this node is not serving yet\n".into());
        };
        let want = String::from_utf8_lossy(body);
        let on = match want.split('=').nth(1).unwrap_or("").trim() {
            "on" | "true" | "yes" => true,
            "off" | "false" | "no" => false,
            _ => return (400, "acknowledge is on or off\n".into()),
        };
        // the same policy `Service::start` installs from the
        // configuration's `acknowledge`: every adoption beneath this node
        node.view.lock().unwrap().ack_policy =
            on.then(|| -> rhtn_archive::topology::AckPolicy { Arc::new(|_, _| true) });
        tracing::info!(
            target: "daemon",
            step = "surface_act",
            act = "acknowledge",
            on,
            "daemon.lifecycle"
        );
        // **the act is not written back to the configuration**, which is a
        // file its operator owns: a daemon that rewrote it would be
        // deciding what their next start says. The page states what is in
        // force; the configuration states what a restart will choose.
        seen(format!(
            "acknowledgment is now {}; the configuration on disk is unchanged, so a restart \
             takes what it says\n",
            if on { "on" } else { "off" }
        ))
    }

    /// Add or replace a node-hosted custom WebP emoji/sticker (`emoji-add`).
    fn emoji_add(&self, body: &[u8]) -> (u16, String) {
        let Ok(node) = self.acting() else {
            return (409, "this node is not serving yet\n".into());
        };
        let fields = form(body);
        let name = fields
            .iter()
            .find(|(k, _)| k == "name")
            .map(|(_, v)| v.trim())
            .unwrap_or("");
        let b64 = fields
            .iter()
            .find(|(k, _)| k == "webp_base64")
            .map(|(_, v)| v.trim())
            .unwrap_or("");
        let Some(webp) = decode_base64_flex(b64) else {
            return (400, "webp_base64 is not valid base64\n".into());
        };
        match node.view.lock().unwrap().emoji.put(name, webp) {
            Ok(meta) => seen(format!(
                "stored custom emoji :{}: ({} bytes)\n",
                meta.name, meta.size
            )),
            Err(why) => (400, format!("{why}\n")),
        }
    }

    /// Remove a node-hosted custom WebP emoji/sticker (`emoji-remove`).
    fn emoji_remove(&self, body: &[u8]) -> (u16, String) {
        let Ok(node) = self.acting() else {
            return (409, "this node is not serving yet\n".into());
        };
        let fields = form(body);
        let name = fields
            .iter()
            .find(|(k, _)| k == "name")
            .map(|(_, v)| v.trim())
            .unwrap_or("");
        match node.view.lock().unwrap().emoji.remove(name) {
            Ok(true) => seen(format!("removed custom emoji :{name}:\n")),
            Ok(false) => (404, format!("no custom emoji :{name}: on this node\n")),
            Err(why) => (400, format!("{why}\n")),
        }
    }

    /// **Change one resource's grants**, persist them, and expand.
    ///
    /// OPS-012 has an operator's predicates and standing policies kept as
    /// **explicit management acts**, and this is one. Unlike the
    /// acknowledgement policy above it is written back: a grant is a table
    /// update [ruled, author, 2026-10-09], and an act that did not survive
    /// a restart would not be an act — a revocation that came back on the
    /// next start is worse than one that never happened, because the
    /// operator watched it work.
    ///
    /// **Both or neither.** The table is changed first, because it is the
    /// authority on what a grant may say; if the file cannot be written
    /// the table is put back and the act fails, so the two never disagree
    /// about who may reach this resource.
    /// Whether `resource` was installed by this node's operator through the
    /// administration surface (as opposed to hand-written in the hosting file).
    fn is_installed_package(&self, resource: &[u8; 32]) -> bool {
        self.hosting
            .as_ref()
            .and_then(|(p, _)| crate::packages::read(p).ok())
            .is_some_and(|ps| ps.iter().any(|p| p.resource == *resource))
    }

    fn amend(
        &self,
        resource: &str,
        change: impl FnOnce(&mut Vec<Grant>, &Manifest, [u8; 32], bool, u64) -> Result<String, String>,
    ) -> (u16, String) {
        let Ok(node) = self.acting() else {
            return (409, "this node is not serving yet\n".into());
        };
        let Some(dir) = self.grants.clone() else {
            return (
                409,
                "the configuration names no `grants` directory, so a grant could not survive a \
                 restart and is refused rather than held until one\n"
                    .into(),
            );
        };
        let Some(res) = unhex(resource)
            .and_then(|v| <[u8; 32]>::try_from(v).ok())
            .map(|k: [u8; 32]| k)
        else {
            return (400, "a resource is 64 lower-case hex digits\n".into());
        };
        let installed = self.is_installed_package(&res);
        let mut view = node.view.lock().unwrap();
        let Some((declared, owner)) = view
            .resources
            .binding(&res)
            .map(|b| (b.declared.clone(), b.owner))
        else {
            return (
                404,
                "no resource is bound here under that identity\n".into(),
            );
        };
        let was: Vec<Grant> = view.resources.grants_for(&res).to_vec();
        let mut now = was.clone();
        let said = match change(&mut now, &declared, owner, installed, view.now()) {
            Ok(s) => s,
            Err(e) => return (400, format!("{e}\n")),
        };
        if let Err(e) = view.resources.set_grants(res, now.clone()) {
            return (400, format!("{e}\n"));
        }
        if let Err(e) = crate::grants::write_for(&dir, &res, &now) {
            // put the table back, so what is in force is what is on disk
            let _ = view.resources.set_grants(res, was);
            view.expand_grants();
            return (500, format!("{e}; nothing changed\n"));
        }
        // §10.2's first moment: the operator has just configured roles
        let (granted, dropped) = view.expand_grants();
        drop(view);
        tracing::info!(
            target: "daemon",
            step = "surface_act",
            act = "grant",
            granted,
            dropped,
            "daemon.lifecycle"
        );
        seen(format!(
            "{said}. {granted} row(s) written and {dropped} dropped, and the node's own grants \
             table is written, so a restart takes it."
        ))
    }

    /// **Assert one row of this node's horizon** — the insert and the
    /// update of the operator's own CRUD interface onto the table
    /// (`Robot/deferred-decisions.md`, the horizon as a table its operator
    /// maintains).
    ///
    /// **It carries no reason and none is asked for** [author,
    /// 2026-11-04]: this node runs under its operator's authority and is
    /// not being persuaded of anything. What authorises the act is the
    /// channel, arrival on this surface's socket, and nothing in the body.
    ///
    /// **The material is not optional.** A keyhash is taken over the
    /// classical and post-quantum keys together and the transport presents
    /// only the classical one, so `Pins::keyhash_for_key` resolves a
    /// connection by comparing against material. A row without it names a
    /// member this node could never recognise, which is the
    /// `Refusal::Unbound` the bench met on 2026-11-03.
    fn horizon_assert(&self, body: &[u8]) -> (u16, String) {
        let f = form(body);
        let Ok(node) = self.acting() else {
            return (409, "this node is not serving yet\n".into());
        };
        let Some(dir) = self.horizon.clone() else {
            return (
                409,
                "the configuration names no `horizon` directory, so a row could not survive a \
                 restart and is refused rather than binding a member who would be gone at the \
                 next start\n"
                    .into(),
            );
        };
        let (Some(subject), Some(patron)) = (key32(field(&f, "node")), key32(field(&f, "patron")))
        else {
            return (
                400,
                "`node` and `patron` are 64 lower-case hex digits\n".into(),
            );
        };
        let Ok(series) = field(&f, "series").parse::<u32>() else {
            return (400, "`series` is a number\n".into());
        };
        let Ok(revision) = field(&f, "revision").parse::<u64>() else {
            return (
                400,
                "`revision` is a number, and is this client's own counter for the row: a second \
                 device posting an older one changes nothing\n"
                    .into(),
            );
        };
        let Some(material) = unhex(field(&f, "material")) else {
            return (
                400,
                "`material` is the member's key material, in hex\n".into(),
            );
        };
        if rhtn_crypto::Identity::from_key_material(&material)
            .is_none_or(|id| id.keyhash != subject)
        {
            return (
                400,
                "that material is not a KeyMaterial array whose keyhash is `node`\n".into(),
            );
        }
        let row = rhtn_archive::topology::Asserted {
            node: subject,
            patron,
            series,
            adoption: key32(field(&f, "adoption")).unwrap_or([0; 32]),
            from: field(&f, "from").parse::<u64>().unwrap_or(0),
            anchor: key32(field(&f, "anchor")),
            slot: field(&f, "slot").parse::<u8>().ok(),
            revision,
        };
        // **the disk first, then the table.** A row bound in memory and not
        // written is a member who attaches until the next restart, which is
        // the failure `grants` refuses for the same reason.
        if let Err(e) = rhtn_node::horizon::write(
            &dir,
            &rhtn_node::horizon::Row {
                row: row.clone(),
                material: Some(material.clone()),
                retracted: false,
            },
        ) {
            return (500, format!("{e}; nothing changed\n"));
        }
        let outcome = {
            let mut view = node.view.lock().unwrap();
            let out = view.table.assert(&row);
            view.expand_grants();
            out
        };
        // **pinned, and known.** The pin is what lets the transport resolve
        // the key this member presents; `ids` is what lets the node verify
        // what that member signs. A row that gave only one of the two binds
        // a member whose records this node could not check.
        let pinned = node.node.cfg.pins.pin(subject, &material).is_ok();
        if let Some(id) = rhtn_crypto::Identity::from_key_material(&material) {
            let mut ids = node.ids.lock().unwrap();
            if !ids.iter().any(|k| k.keyhash == subject) {
                ids.push(id);
            }
        }
        tracing::info!(
            target: "daemon",
            step = "surface_act",
            act = "horizon-assert",
            node8 = %rhtn_node::diag::id8(&subject),
            outcome = ?outcome,
            pinned,
            "daemon.lifecycle"
        );
        seen(format!(
            "{outcome:?}: {} under {} at series {series}, revision {revision}. The row is written, \
             so a restart takes it{}.",
            rhtn_node::diag::id8(&subject),
            rhtn_node::diag::id8(&patron),
            if pinned {
                ""
            } else {
                ", but its material could not be pinned, so it cannot attach until that is fixed"
            }
        ))
    }

    /// **Retract one row** — the delete of the same interface.
    ///
    /// **Any row, not only one this node was told.** A binding a
    /// transaction made is ordinarily ended by one, but [author,
    /// 2026-11-04] *"there is no guarantee that the inverse transaction
    /// will reach the node, since transactions change topology and
    /// networks have outages"* — so an operator whose node never received
    /// a departure can still say the member has gone.
    ///
    /// **It takes the row's identity and its revision, and nothing else**,
    /// so it is the one act here that a node of any version can honour:
    /// a retraction that depended on the row's own format would stop
    /// working the moment the two ends ran different builds.
    fn horizon_retract(&self, body: &[u8]) -> (u16, String) {
        let f = form(body);
        let Ok(node) = self.acting() else {
            return (409, "this node is not serving yet\n".into());
        };
        let Some(dir) = self.horizon.clone() else {
            return (
                409,
                "the configuration names no `horizon` directory, so a retraction could not \
                 survive a restart and is refused rather than letting the row come back\n"
                    .into(),
            );
        };
        let (Some(subject), Some(patron)) = (key32(field(&f, "node")), key32(field(&f, "patron")))
        else {
            return (
                400,
                "`node` and `patron` are 64 lower-case hex digits\n".into(),
            );
        };
        let Ok(series) = field(&f, "series").parse::<u32>() else {
            return (400, "`series` is a number\n".into());
        };
        let Ok(revision) = field(&f, "revision").parse::<u64>() else {
            return (400, "`revision` is a number\n".into());
        };
        // **the tombstone first.** If the row left the table and the
        // tombstone were not written, the next start would read the row
        // back and bind the member again.
        if let Err(e) = rhtn_node::horizon::write(
            &dir,
            &rhtn_node::horizon::Row {
                row: rhtn_archive::topology::Asserted {
                    node: subject,
                    patron,
                    series,
                    adoption: [0; 32],
                    from: 0,
                    anchor: None,
                    slot: None,
                    revision,
                },
                material: None,
                retracted: true,
            },
        ) {
            return (500, format!("{e}; nothing changed\n"));
        }
        let outcome = {
            let mut view = node.view.lock().unwrap();
            let out = view.table.retract(&subject, &patron, series, revision);
            view.expand_grants();
            out
        };
        tracing::info!(
            target: "daemon",
            step = "surface_act",
            act = "horizon-retract",
            node8 = %rhtn_node::diag::id8(&subject),
            outcome = ?outcome,
            "daemon.lifecycle"
        );
        seen(format!(
            "{outcome:?}: {} under {} at series {series}. The tombstone is written at revision \
             {revision}, so neither a restart nor another device's older insert brings it back.",
            rhtn_node::diag::id8(&subject),
            rhtn_node::diag::id8(&patron),
        ))
    }

    /// Add a grant: roles, one clause of §10.3's vocabulary or none at all,
    /// which grants over every member of the owner's horizon, and an
    /// expiry or none (`resource-requirements.md` §7.1.2). An expiry
    /// already past is refused here, at configuration time (§10.2).
    fn grant_add(&self, body: &[u8]) -> (u16, String) {
        let f = form(body);
        self.amend(field(&f, "resource"), |grants, _, _, _, now| {
            // a checkbox per declared role, so several arrive under one
            // name; a comma-separated value is read the same way, since
            // an operator reaching this route by hand will write one
            let roles: BTreeSet<String> = fields(&f, "roles")
                .iter()
                .flat_map(|v| v.split(','))
                .map(str::trim)
                .filter(|r| !r.is_empty())
                .map(str::to_string)
                .collect();
            let of = field(&f, "of");
            let clauses = if of.is_empty() || of == "everyone" {
                Vec::new()
            } else {
                vec![Clause::read(of, Some(clause_value(&f)))?]
            };
            let until = match field(&f, "until").trim() {
                "" => None,
                w => {
                    let t: u64 = w
                        .parse()
                        .map_err(|_| "`until` is seconds since the epoch".to_string())?;
                    if t <= now {
                        return Err(format!(
                            "`until` {t} is already past: this node's clock reads {now}"
                        ));
                    }
                    Some(t)
                }
            };
            let g = Grant {
                roles,
                clauses,
                until,
            };
            let said = format!("granted {g}");
            grants.push(g);
            Ok(said)
        })
    }

    /// Narrow a grant by one clause, which is the conjunction
    /// `resource-requirements.md` §7.1 asks for: "every node at [relative
    /// tier] with [trust above threshold]".
    fn grant_narrow(&self, body: &[u8]) -> (u16, String) {
        let f = form(body);
        self.amend(
            field(&f, "resource"),
            |grants, declared, owner, installed, _| {
                let at = grant_named(grants, field(&f, "grant"))?;
                if installed && is_sole_owner_superadmin(grants, at, owner, &declared.roles) {
                    return Err(
                        "the installing operator always holds all declared roles on an installed \
                         package; narrow grants for other members instead"
                            .into(),
                    );
                }
                let g = grants.get_mut(at).ok_or("no such grant")?;
                g.clauses
                    .push(Clause::read(field(&f, "of"), Some(clause_value(&f)))?);
                Ok(format!("narrowed to {g}"))
            },
        )
    }

    /// Withdraw a grant. §10.5 ends the sessions the rows it wrote were
    /// carrying, which happens because the rows go rather than in spite of
    /// it.
    fn grant_drop(&self, body: &[u8]) -> (u16, String) {
        let f = form(body);
        self.amend(
            field(&f, "resource"),
            |grants, declared, owner, installed, _| {
                let at = grant_named(grants, field(&f, "grant"))?;
                if installed && is_sole_owner_superadmin(grants, at, owner, &declared.roles) {
                    return Err(
                        "the installing operator always holds all declared roles on an installed \
                         package; remove the package to revoke access"
                            .into(),
                    );
                }
                Ok(format!("withdrew {}", grants.remove(at)))
            },
        )
    }

    /// Take a grant the package shipped (§10.4), which is the one-click
    /// choice — and it is the operator's click, not the author's.
    fn grant_template(&self, body: &[u8]) -> (u16, String) {
        let f = form(body);
        self.amend(field(&f, "resource"), |grants, declared, _, _, _| {
            let name = field(&f, "name");
            let t = declared
                .templates
                .iter()
                .find(|t| t.name == name)
                .ok_or_else(|| format!("`{name}` is not a grant this package offers"))?;
            grants.push(t.grant.clone());
            Ok(format!("took `{name}`, which grants {}", t.grant))
        })
    }

    /// Re-read the hosting file, so what this node hosts and who may reach
    /// it can change without a restart (OPS-012).
    fn reload(&self) -> (u16, String) {
        let Ok(node) = self.acting() else {
            return (409, "this node is not serving yet\n".into());
        };
        let Some((path, limits)) = self.hosting.clone() else {
            return (409, "the configuration names no `resources` file\n".into());
        };
        // Parse and pre-validate relationships and locations BEFORE mutating
        // live gateway/federation state so a malformed file leaves nothing half-applied.
        let parsed_rels = match crate::hosting::relationships(&path) {
            Ok(rs) => rs,
            Err(e) => return (400, format!("{}: {e}\n", path.display())),
        };
        let parsed_locs = match crate::hosting::locations(&path) {
            Ok(ls) => ls,
            Err(e) => return (400, format!("{}: {e}\n", path.display())),
        };
        let mut view = node.view.lock().unwrap();
        match crate::hosting::apply_in(
            &mut view.resources,
            &path,
            limits,
            self.grants.as_deref(),
            self.state.as_deref(),
            self.federation.as_deref(),
            &[self.transport],
        ) {
            Ok(mut applied) => {
                let n = applied.bound;
                // the same facts a start would have told it (§9.3)
                applied.over(&self.packages);
                applied.reached(&crate::hosting::reached_at(self.endpoint_record.as_deref()));
                // Configure federation planes BEFORE `set_host`, so fresh planes
                // attach custody storage and restore persisted watermarks/outboxes (§9.2, §9.4).
                for (res, r) in parsed_rels
                    .into_iter()
                    .filter(|(r, _)| !applied.closed.contains(r))
                {
                    if let Err(e) = view.federation.configure(res, r) {
                        return (400, format!("{}: {e}\n", path.display()));
                    }
                }
                for (res, facts) in applied.facts {
                    view.federation.set_host(res, facts);
                }
                // §10.2: the operator has just configured roles
                view.expand_grants();
                view.federation.unlocate_all();
                for (instance, at) in parsed_locs {
                    if let Err(e) = view.federation.locate(instance, at) {
                        return (400, format!("{}: {e}\n", path.display()));
                    }
                }
                // a resource that is no longer hosted has no plane, and a
                // backend that has just been bound has been told nothing
                let bound = view.resources.bound();
                view.federation.hosted_now(&bound);
                tracing::info!(
                    target: "daemon",
                    step = "surface_act",
                    act = "reload",
                    bound = n,
                    "daemon.lifecycle"
                );
                seen(format!(
                    "re-read {}: {n} package(s) bound\n",
                    path.display()
                ))
            }
            Err(e) => (400, format!("{}: {e}\n", path.display())),
        }
    }

    /// **The directive plane, from the operator's surface**
    /// (`rhtn_node::federation`): `PUT …/envelope` offers an envelope to
    /// a hosted instance as if from the related instance that signed it,
    /// standing in for the transport between nodes that does not exist
    /// yet; `GET …/federation` reads the plane — relationships, what is
    /// held, what waits, what is pending for an instance elsewhere, and
    /// any conflict — which is also how an operator carries a pending
    /// envelope to the other node by hand; `POST …/federate` runs one
    /// pass now rather than at the next tick.
    fn resource_act(&self, method: &str, path: &str, body: &[u8]) -> (u16, String) {
        use rhtn_node::federation::{Envelope, Outcome};
        let rest = path.trim_start_matches("/node/resource/");
        let Some((res_hex, act)) = rest.split_once('/') else {
            return (
                404,
                "GET /node/resource/<hex>/federation, GET …/grants, GET …/log, PUT …/envelope, POST …/federate\n"
                    .into(),
            );
        };
        let Some(resource) = unhex(res_hex).and_then(|b| <[u8; 32]>::try_from(b.as_slice()).ok())
        else {
            return (400, format!("`{res_hex}` is not 64 hex digits\n"));
        };
        let Ok(node) = self.acting() else {
            return (409, "this node is not serving yet\n".into());
        };
        match (method, act) {
            ("GET", "federation") => {
                let view = node.view.lock().unwrap();
                let Some(plane) = view.federation.plane(&resource) else {
                    return (404, "this node hosts no such instance\n".into());
                };
                let hex32 = |k: &[u8]| hex(k);
                let held: Vec<serde_json::Value> = plane
                    .held()
                    .iter()
                    .map(|(o, r, h)| {
                        serde_json::json!({
                            "origin": hex32(o), "record": r, "revision": h.revision,
                            "digest": hex32(&h.digest),
                            "state": if h.state == rhtn_node::federation::State::Live { "live" } else { "withdrawn" },
                            "stage": match h.stage {
                                rhtn_node::federation::Stage::Waiting => "waiting",
                                rhtn_node::federation::Stage::Applied => "applied",
                                rhtn_node::federation::Stage::Stopped => "stopped",
                            },
                        })
                    })
                    .collect();
                let body = serde_json::json!({
                    "resource": hex32(&resource),
                    "relationships": plane.relationships.to_json(),
                    "relationships_told": plane.relationships_told,
                    "held": held,
                    "waiting": plane.waiting(),
                    "pending": plane.pending.iter().map(|p| serde_json::json!({
                        "to": hex32(&p.to), "envelope": p.envelope.to_json()
                    })).collect::<Vec<_>>(),
                    "conflicts": plane.conflicts.iter().map(|(e, h)| serde_json::json!({
                        "offered": e.to_json(), "held_revision": h.revision, "held_digest": hex32(&h.digest)
                    })).collect::<Vec<_>>(),
                    "stopped": plane.stopped.iter().map(|(e, why)| serde_json::json!({
                        "envelope": e.to_json(), "why": why
                    })).collect::<Vec<_>>(),
                    "epoch": plane.epoch,
                    "custody": if view.federation.keeping() { "kept" } else { "in memory" },
                });
                (200, format!("{body}\n"))
            }
            ("PUT", "envelope") | ("POST", "envelope") => {
                let v: serde_json::Value = match serde_json::from_slice(body) {
                    Ok(v) => v,
                    Err(e) => return (400, format!("the body is not JSON: {e}\n")),
                };
                let e = match Envelope::from_json(&v) {
                    Ok(e) => e,
                    Err(why) => return (400, format!("not an envelope: {why}\n")),
                };
                let outcome = {
                    let mut view = node.view.lock().unwrap();
                    match view.federation.deliver(&resource, e) {
                        Ok(o) => o,
                        Err(why) => return (409, format!("{why}\n")),
                    }
                };
                tracing::info!(
                    target: "daemon",
                    step = "surface_act",
                    act = "envelope",
                    outcome = ?outcome,
                    "daemon.lifecycle"
                );
                // **taken: handed on now rather than at the next tick**,
                // and by the service's own rounds, which call no backend
                // under the node's lock ([`crate::service::Service::federate`])
                if matches!(
                    outcome,
                    Outcome::New | Outcome::Superseded | Outcome::Requeued
                ) {
                    crate::federation::rounds(&node);
                }
                let status = match &outcome {
                    Outcome::New
                    | Outcome::Superseded
                    | Outcome::Requeued
                    | Outcome::Duplicate
                    | Outcome::Older
                    | Outcome::Tombstoned => 200,
                    Outcome::Conflict => 409,
                    Outcome::Refused(_) => 400,
                };
                (status, format!("{outcome:?}\n"))
            }
            // **the grants in force, numbered as narrow and drop take
            // them**: the page's own list as text, so an operator with no
            // page names the one they mean by the number it is read under
            ("GET", "grants") => {
                let view = node.view.lock().unwrap();
                if view.resources.binding(&resource).is_none() {
                    return (404, "no resource is bound here under that identity\n".into());
                }
                let grants = view.resources.grants_for(&resource);
                let mut out = format!("grants {}\n", grants.len());
                for (n, g) in grants.iter().enumerate() {
                    out.push_str(&format!("grant {n} {g}\n"));
                }
                (200, out)
            }
            // the local rounds; what is pending for another node goes on
            // the tick, which is where the transport lives
            ("POST", "federate") => (200, format!("{:?}\n", crate::federation::rounds(&node))),
            // **the instance's own log, for its operator**
            // (`infra-client-requirements.md` §9.3): what the package
            // wrote and what the host refused it, the newest at the end,
            // the last 64 KiB where it is longer
            ("GET", "log") => {
                let Some(root) = &self.state else {
                    return (
                        404,
                        "this node keeps no state directory for its packages\n".into(),
                    );
                };
                let file = root.join("logs").join(format!("{res_hex}.log"));
                match std::fs::read(&file) {
                    Ok(bytes) => {
                        let cut = bytes.len().saturating_sub(64 << 10);
                        let from = if cut == 0 {
                            0
                        } else {
                            bytes[cut..]
                                .iter()
                                .position(|b| *b == b'\n')
                                .map_or(cut, |i| cut + i + 1)
                        };
                        (200, String::from_utf8_lossy(&bytes[from..]).into_owned())
                    }
                    Err(_) => (404, "this instance has no log\n".into()),
                }
            }
            _ => (
                404,
                "GET /node/resource/<hex>/federation, GET …/grants, GET …/log, PUT …/envelope, POST …/federate\n"
                    .into(),
            ),
        }
    }

    /// Stop, down the path a SIGTERM takes, so what is held is written
    /// back and nothing in flight is lost.
    fn stop(&self) -> (u16, String) {
        if self.acting().is_err() {
            return (409, "this node is not serving yet\n".into());
        }
        tracing::info!(target: "daemon", step = "surface_act", act = "stop", "daemon.lifecycle");
        // **notify_one and not notify_waiters**: the service's loop builds
        // its `notified()` future afresh on each pass of the select, so a
        // wake that only reaches waiters registered at that instant is lost
        // in the gap between passes. `notify_one` leaves a permit, which
        // the next pass takes [2026-10-08].
        self.stopping.notify_one();
        seen("stopping: what is held is written back on the way out\n".into())
    }

    /// The public half, with the proof that this instance holds the token.
    fn fetch(&self, query: Option<&str>) -> (u16, String) {
        let nonce = query
            .and_then(|q| {
                q.split('&')
                    .find_map(|kv| kv.strip_prefix("nonce="))
                    .map(str::to_string)
            })
            .and_then(|h| unhex(&h));
        let Some(nonce) = nonce.filter(|n| n.len() == NONCE_BYTES) else {
            return (
                400,
                format!("a fetch carries `nonce=` of {NONCE_BYTES} bytes in hex\n"),
            );
        };
        let key = self.credential.public();
        // **what it still wants, so one fetch drives the exchange** rather
        // than a list of steps written down somewhere else: each of the
        // three is named with whether this instance is holding it
        let held = |p: &Option<PathBuf>| match p {
            None => "unconfigured",
            Some(p) if p.exists() => "held",
            Some(_) => "wanted",
        };
        // **when the run ends, so the operator can renew before it
        // lapses** (`infra-client-requirements.md` §7: "telling your
        // operator before the last one is the obligation"). A renewal
        // starts where the run ends, and the fetch is where this instance
        // says where that is.
        let issued = self.credential.issued();
        let ends = issued.iter().map(|i| i.not_after).max().unwrap_or(0);
        // **the subtree this instance counts, and what its entry claims**
        // (`infra-client-requirements.md` §4.4): the size is a fact about
        // the node, so the node states it and the client re-signs where
        // the two differ. The points come back too, so a re-signing names
        // the same addresses without the client having to remember them.
        let running = self.running();
        let subtree = running
            .as_ref()
            .map(|(node, _)| node.view.lock().unwrap().subtree_seen())
            .unwrap_or(0);
        let entry = self
            .anchor_entry
            .as_deref()
            .and_then(|p| std::fs::read(p).ok())
            .and_then(|b| rhtn_node::resolution::AnchorEntry::parse(&b).ok());
        let mut said = format!(
            "transport {}\nproof {}\nphase {}\ncredentials {}\nrun-ends {}\nendpoint-record {}\nanchor-entry {}\nsubtree {subtree}\n",
            hex(&key),
            hex(&proof(&self.token, &nonce, &key)),
            if running.is_some() {
                "serving"
            } else {
                "enrolling"
            },
            issued.len(),
            ends,
            held(&self.endpoint_record),
            held(&self.anchor_entry),
        );
        // **the last credential of the run it holds, as its operator signed
        // it** [author, 2026-11-28]: a client renewing signs only over a
        // transport key its identity has already signed for, which it
        // checks on this, and opens the next run where this one ends. So
        // a renewal needs nothing kept from the enrolment, and a device
        // restored from its phrase renews as the one that launched this
        // machine did. A credential is what this instance presents to
        // every client in any case (§7), so showing it discloses nothing.
        if let Some(last) = issued.iter().max_by_key(|i| i.not_after) {
            said.push_str(&format!("credential {}\n", hex(&last.raw)));
        }
        if let Some(e) = &entry {
            said.push_str(&format!(
                "anchor-claims {}\nanchor-seqno {}\nanchor-series {}\nanchor-points {}\n",
                e.subtree_size,
                e.seqno.counter,
                e.seqno.series,
                e.endpoints
                    .iter()
                    .map(|p| hex(&p.encode_bytes()))
                    .collect::<Vec<_>>()
                    .join(",")
            ));
        }
        (200, said)
    }

    /// One of the two records only this instance's operator can sign:
    /// checked as [`crate::service::Service::start`] will check it, then
    /// kept where the configuration says that check will read it.
    ///
    /// **The order is what makes this work without a restart.** `start`
    /// reads both of these *after* the loop that waits for the run, so a
    /// record delivered during enrolment is on disk before anything looks
    /// for it.
    ///
    /// **And it is checked here as well as there.** `start` refuses a
    /// record that is not this node's under its operator's signature; so
    /// does this, because the operator is standing in front of this
    /// refusal, where there they would meet it as a node that would not
    /// come up.
    fn take_signed(&self, which: Signed, body: &[u8]) -> (u16, String) {
        let path = match which {
            Signed::Endpoint => &self.endpoint_record,
            Signed::Anchor => &self.anchor_entry,
        };
        let Some(path) = path else {
            return (
                409,
                format!(
                    "the configuration names no `{}`, so there is nowhere one would be read from\n",
                    which.key()
                ),
            );
        };
        if body.is_empty() {
            return (400, format!("a `{}` was empty\n", which.key()));
        }
        let ids = std::slice::from_ref(&self.operator);
        let me = self.operator.keyhash;
        let what = match which {
            Signed::Endpoint => match rhtn_node::store::EndpointRecord::parse(body) {
                Err(e) => return (400, format!("not an endpoint record: {e}\n")),
                Ok(r) if r.node != me => {
                    return (400, "an endpoint record for another node\n".into());
                }
                Ok(r) if r.signature_checks(ids) != Some(true) => {
                    return (
                        400,
                        "an endpoint record this node's operator did not sign\n".into(),
                    );
                }
                Ok(r) => format!("endpoints {} seqno {}", r.endpoints.len(), r.seqno.counter),
            },
            Signed::Anchor => match rhtn_node::resolution::AnchorEntry::parse(body) {
                Err(e) => return (400, format!("not an anchor entry: {e}\n")),
                Ok(e) if e.anchor != me => {
                    return (400, "an anchor entry for another subnet\n".into());
                }
                Ok(e) if e.signature_checks(ids) != Some(true) => {
                    return (
                        400,
                        "an anchor entry this node's operator did not sign\n".into(),
                    );
                }
                Ok(e) => format!("subtree {} seqno {}", e.subtree_size, e.seqno.counter),
            },
        };
        // **an identical re-send is a no-op and says so.** §2.3 has an
        // unchanged list republished by replaying the record already held,
        // so a client retrying a push it is unsure landed must not meet a
        // refusal for having succeeded.
        if std::fs::read(path).is_ok_and(|held| held == body) {
            return (200, format!("already held {} {what}\n", which.key()));
        }
        // **a serving node decides, and the file follows its decision.**
        // Ordering is the node's question and it already answers it: an
        // originated endpoint record meets the store's supersession
        // discipline, and `AnchorTable::offer` refuses a seqno no newer
        // than the one held. So a replay changes neither the node's state
        // nor the bytes a restart would read.
        if let Some((node, _)) = self.running() {
            let (took, said) = match which {
                Signed::Endpoint => match node.originate(KIND_ENDPOINT_RECORD, body) {
                    Decision::Stored => (true, "published".to_string()),
                    other => (false, format!("{other:?}")),
                },
                // parsed again rather than threaded out of the check above:
                // `offer` consumes an entry, and a parse that has already
                // succeeded cannot fail here
                Signed::Anchor => {
                    let ids = node.ids.lock().unwrap().clone();
                    match rhtn_node::resolution::AnchorEntry::parse(body) {
                        Ok(entry) => {
                            let took = node.anchors.lock().unwrap().offer(entry, ids.as_slice());
                            if took {
                                (true, "offered".to_string())
                            } else {
                                (false, "no newer than the entry held".to_string())
                            }
                        }
                        Err(e) => (false, e),
                    }
                }
            };
            if !took {
                tracing::info!(
                    target: "daemon",
                    step = "surface_record",
                    which = which.key(),
                    took = false,
                    said = %said,
                    "daemon.lifecycle"
                );
                return (409, format!("the node did not take it: {said}\n"));
            }
        }
        if let Some(parent) = path.parent()
            && let Err(e) = std::fs::create_dir_all(parent)
        {
            return (500, format!("{}: {e}\n", parent.display()));
        }
        if let Err(e) = std::fs::write(path, body) {
            return (500, format!("{}: {e}\n", path.display()));
        }
        tracing::info!(
            target: "daemon",
            step = "surface_record",
            which = which.key(),
            took = true,
            what = %what,
            "daemon.lifecycle"
        );
        // **where this machine is reached has moved, and a package that
        // holds a media port on it is told** (§9.3): the hosting file is
        // re-read, which tells every instance its host's facts again
        if which == Signed::Endpoint && self.hosting.is_some() && self.running().is_some() {
            let _ = self.reload();
        }
        (200, format!("taken {} {what}\n", which.key()))
    }

    /// A run, verified and kept.
    ///
    /// **Verified at the door rather than on the next read.** `read_run`
    /// already reports and skips what it cannot take, so writing first
    /// would work — but then a caller could fill the instance's disk with
    /// bytes nobody signed, and the operator would learn of it from a log
    /// rather than from the refusal they are standing in front of.
    fn take_run(&self, body: &[u8]) -> (u16, String) {
        if body.is_empty() {
            return (
                400,
                "a run is the delegation's bytes, and this was empty\n".into(),
            );
        }
        let d = match self
            .credential
            .add(std::slice::from_ref(&self.operator), body)
        {
            Ok(d) => d,
            Err(e) => return (400, format!("not taken into the run: {e}\n")),
        };
        if let Err(e) = std::fs::create_dir_all(&self.delegations) {
            return (500, format!("{}: {e}\n", self.delegations.display()));
        }
        // named by the window it opens, so a run arriving in pieces lands
        // as its own files and a credential re-sent overwrites itself
        let at = self.delegations.join(format!("run-{}", d.not_before));
        if let Err(e) = std::fs::write(&at, body) {
            return (500, format!("{}: {e}\n", at.display()));
        }
        let held = self.credential.issued().len();
        tracing::info!(
            target: "daemon",
            step = "surface_run",
            not_before = d.not_before,
            not_after = d.not_after,
            held,
            "daemon.lifecycle"
        );
        (
            200,
            format!(
                "taken {}..{}\ncredentials {held}\n",
                d.not_before, d.not_after
            ),
        )
    }
}

/// One response and no keep-alive: one exchange a connection, which is
/// also what the parser admits (`Reject::MoreThanOne`).
async fn answer(stream: &mut UnixStream, code: u16, body: &str) -> std::io::Result<()> {
    let reason = match code {
        200 => "OK",
        400 => "Bad Request",
        401 => "Unauthorized",
        404 => "Not Found",
        405 => "Method Not Allowed",
        408 => "Request Timeout",
        409 => "Conflict",
        413 => "Content Too Large",
        _ => "Internal Server Error",
    };
    // a page is html and everything else is a line of text: the one bit of
    // content negotiation this surface does
    let kind = if body.starts_with("<!DOCTYPE html>") {
        "text/html"
    } else {
        "text/plain"
    };
    let head = format!(
        "HTTP/1.1 {code} {reason}\r\n\
         content-type: {kind}; charset=utf-8\r\n\
         content-length: {}\r\n\
         connection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(head.as_bytes()).await?;
    stream.write_all(body.as_bytes()).await?;
    stream.flush().await
}

/// **What an operator sees after an act.** A line, and a way back to the
/// page: a form that posted and got a paragraph has left them nowhere.
fn seen(said: String) -> (u16, String) {
    (
        200,
        format!(
            "<!DOCTYPE html>\n<html lang=\"en\"><head><meta charset=\"utf-8\">\n\
             <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n\
             <title>done · rhtnd</title></head><body>\n\
             <p>{said}</p>\n<p><a href=\"/\">Back</a></p>\n</body></html>\n"
        ),
    )
}

/// **Every resource bound here, as its tab shows it**
/// (`infra-client-requirements.md` §10.6, §10.7): the binding, who holds a
/// row, and how many sessions are open. One lock, so the counts describe
/// one instant.
fn resource_views(
    node: &LiveNode,
    state: Option<&std::path::Path>,
    packages: Option<&std::path::Path>,
) -> Vec<crate::operator::ResourceView> {
    let view = node.view.lock().unwrap();
    let g = &view.resources;
    // **a template's population, as of this instant** (§10.4): the
    // ranking behind a rank clause is computed here only if some template
    // or grant reads one, and is kept nowhere (design §16.2)
    let table = view.table.clone_for(view.me());
    let standing = if g.wants_standing() {
        rhtn_node::grant::Standing::of(&view.evaluate(&g.candidates(&table)).individual)
    } else {
        rhtn_node::grant::Standing::unknown()
    };
    let roles = |r: &rhtn_node::resources::Row| {
        let mut out: Vec<String> = r.roles.iter().cloned().collect();
        if r.connect {
            out.insert(0, "connect".into());
        }
        out
    };
    let installed_pkgs = packages
        .and_then(|p| crate::packages::read(p).ok())
        .unwrap_or_default();
    g.bound()
        .into_iter()
        .filter_map(|resource| {
            let b = g.binding(&resource)?;
            let installed_pkg = installed_pkgs.iter().find(|pkg| pkg.resource == resource);
            let rows = g
                .rows()
                .into_iter()
                .filter(|((res, _), _)| *res == resource)
                .map(|((_, member), row)| (member, roles(&row), g.is_derived(&resource, &member)))
                .collect();
            Some(crate::operator::ResourceView {
                resource,
                owner: b.owner,
                authority: b.authority.clone(),
                name: b.name.clone(),
                hosted: b.backend.is_some(),
                roles: g.role_bindings(&resource),
                grants: g
                    .grants_for(&resource)
                    .iter()
                    .map(|gr| gr.to_string())
                    .collect(),
                templates: b
                    .declared
                    .templates
                    .iter()
                    .map(|t| {
                        (
                            t.name.clone(),
                            t.label.clone(),
                            t.grant.to_string(),
                            g.population(&resource, &t.grant, &table, &standing, view.now()),
                        )
                    })
                    .collect(),
                rows,
                sessions: g.hosted_sessions_for(&resource),
                throttled: g.throttled(&resource),
                admin: b.declared.admin.clone(),
                sealed: state.and_then(|root| {
                    let configured_sealed = installed_pkg.is_some_and(|pkg| pkg.sealed);
                    (configured_sealed || crate::sealing::is_sealed(root, &resource))
                        .then(|| crate::sealing::is_open(root, &resource))
                }),
                installed_package: installed_pkg.map(|pkg| (pkg.image.clone(), pkg.port)),
                federation: view.federation.plane(&resource).map(|p| {
                    crate::operator::FederationView {
                        patron: p.relationships.patron,
                        subordinates: p.relationships.subordinates.iter().copied().collect(),
                        kin: p
                            .relationships
                            .kin
                            .iter()
                            .map(|(n, m)| (n.clone(), m.iter().copied().collect()))
                            .collect(),
                        held: p
                            .held()
                            .into_iter()
                            .map(|(o, r, h)| {
                                (
                                    o,
                                    r,
                                    h.revision,
                                    h.state == rhtn_node::federation::State::Live,
                                )
                            })
                            .collect(),
                        waiting: p.waiting(),
                        pending: p.pending.len(),
                        conflicts: p.conflicts.len(),
                        stopped: p.stopped.len(),
                        custody: view.federation.keeping(),
                    }
                }),
            })
        })
        .collect()
}

/// Whether removing or narrowing `grants[index]` would remove the sole
/// permanent grant giving `owner` all `declared` roles on a package they
/// installed.
fn is_sole_owner_superadmin(
    grants: &[Grant],
    index: usize,
    owner: [u8; 32],
    declared: &BTreeSet<String>,
) -> bool {
    let covers_owner = |g: &Grant| {
        g.until.is_none()
            && declared.is_subset(&g.roles)
            && (g.clauses.is_empty() || g.clauses.as_slice() == [Clause::Named { who: owner }])
    };
    let Some(target) = grants.get(index) else {
        return false;
    };
    if !covers_owner(target) {
        return false;
    }
    !grants
        .iter()
        .enumerate()
        .any(|(i, g)| i != index && covers_owner(g))
}

/// **The restricted key an install carries**, as the operator's client
/// sent it: the private half of the key the host's `authorized_keys`
/// binds to the runner (`rhtn_crypto::ssh::host_runner_key`).
///
/// **Held no longer than the act.** It is zeroized when this value is
/// dropped, and the file [`crate::runner`] writes it to is overwritten
/// and removed when the call returns. The node keeps no copy, which is
/// what makes an instance seized between two acts hold nothing that would
/// let it ask its host for anything.
fn runner_key(f: &[(String, String)]) -> Result<zeroize::Zeroizing<String>, (u16, String)> {
    let key = field(f, "key");
    if key.trim().is_empty() {
        return Err((
            400,
            "this act carries the restricted ssh key as `key`: a node has no key of its \
             own for its host, and is handed one for the act it is making. Take it from your \
             client — Operator, the node's runner key — or from `rhtn keys ssh <identity> \
             --runner --private <file>`\n"
                .into(),
        ));
    }
    if !key.contains("OPENSSH PRIVATE KEY") {
        return Err((
            400,
            "`key` is not an OpenSSH private key: the private half is wanted here, which is \
             what opens the session, and the public half is what the host already holds\n"
                .into(),
        ));
    }
    Ok(zeroize::Zeroizing::new(key.to_string()))
}

/// Pick a free loopback port starting at 7460, skipping ports already assigned
/// to installed packages or currently bound on `127.0.0.1`.
fn allocate_port(used: &[u16]) -> Result<u16, String> {
    for candidate in 7460u16..=65535 {
        if used.contains(&candidate) {
            continue;
        }
        if std::net::TcpListener::bind(("127.0.0.1", candidate)).is_ok() {
            return Ok(candidate);
        }
    }
    Err("no free loopback port is available for this package".into())
}

/// What an install asked for, checked. When `port` is omitted, empty, or
/// `"auto"`, a free loopback port is allocated automatically.
fn asked(f: &[(String, String)], used_ports: &[u16]) -> Result<crate::packages::Package, String> {
    let keyhash = |name: &str| -> Result<[u8; 32], String> {
        let given = field(f, name);
        if given.len() != 64 || given.bytes().any(|b| b.is_ascii_uppercase()) {
            return Err(format!("`{name}` is 64 lower-case hex digits"));
        }
        unhex(given)
            .and_then(|b| <[u8; 32]>::try_from(b.as_slice()).ok())
            .ok_or_else(|| format!("`{name}` is 64 lower-case hex digits"))
    };
    let port_raw = field(f, "port").trim();
    let port: u16 = if port_raw.is_empty() || port_raw.eq_ignore_ascii_case("auto") {
        allocate_port(used_ports)?
    } else {
        let parsed: u16 = port_raw
            .parse()
            .map_err(|_| "`port` is a number between 1 and 65535".to_string())?;
        if parsed == 0 {
            return Err("`port` is a number between 1 and 65535".into());
        }
        parsed
    };
    Ok(crate::packages::Package {
        resource: keyhash("resource")?,
        owner: keyhash("owner")?,
        authority: crate::packages::authority(field(f, "authority"))?,
        name: crate::packages::name(field(f, "name"))?,
        image: crate::packages::image(field(f, "image"))?,
        port,
        block: None,
        sealed: false,
    })
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// A keyhash from a form field: 64 hex digits, or nothing.
fn key32(s: &str) -> Option<[u8; 32]> {
    unhex(s).and_then(|v| <[u8; 32]>::try_from(v).ok())
}

fn unhex(s: &str) -> Option<Vec<u8>> {
    if !s.len().is_multiple_of(2) || s.is_empty() {
        return None;
    }
    (0..s.len() / 2)
        .map(|i| u8::from_str_radix(&s[i * 2..i * 2 + 2], 16).ok())
        .collect()
}

/// **What a control on the page posted**: the pairs of an
/// `application/x-www-form-urlencoded` body.
///
/// A form is what a page without script has, and the page has no script
/// (`infra-client-requirements.md` §8.3 has the client provide the frame;
/// nothing the node serves may need more of it than a browser).
fn form(body: &[u8]) -> Vec<(String, String)> {
    String::from_utf8_lossy(body)
        .split('&')
        .filter(|p| !p.is_empty())
        .map(|p| match p.split_once('=') {
            Some((k, v)) => (unescape(k), unescape(v)),
            None => (unescape(p), String::new()),
        })
        .collect()
}

/// Decode standard or URL-safe base64 (ignoring ASCII whitespace, optional `=` padding).
fn decode_base64_flex(input: &str) -> Option<Vec<u8>> {
    let mut vals = Vec::with_capacity(input.len());
    for b in input.bytes() {
        match b {
            b'A'..=b'Z' => vals.push(b - b'A'),
            b'a'..=b'z' => vals.push(b - b'a' + 26),
            b'0'..=b'9' => vals.push(b - b'0' + 52),
            b'+' | b'-' => vals.push(62),
            b'/' | b'_' => vals.push(63),
            b'=' | b' ' | b'\n' | b'\r' | b'\t' => {}
            _ => return None,
        }
    }
    let mut out = Vec::with_capacity(vals.len() * 3 / 4);
    let mut i = 0;
    while i + 4 <= vals.len() {
        let (a, b, c, d) = (vals[i], vals[i + 1], vals[i + 2], vals[i + 3]);
        out.push((a << 2) | (b >> 4));
        out.push((b << 4) | (c >> 2));
        out.push((c << 6) | d);
        i += 4;
    }
    match vals.len() - i {
        0 => {}
        2 => out.push((vals[i] << 2) | (vals[i + 1] >> 4)),
        3 => {
            out.push((vals[i] << 2) | (vals[i + 1] >> 4));
            out.push((vals[i + 1] << 4) | (vals[i + 2] >> 2));
        }
        _ => return None,
    }
    Some(out)
}

/// **Which grant an act names** [author, 2026-11-28]: the one that reads
/// as `words` do, which is how the declaration lists them
/// (`crate::acts::resource_acts`) and the page shows them. Never a place
/// in the list: a place names another grant once one before it is
/// withdrawn, and words that no longer match name none. Of two grants
/// that read alike, which are the same grant twice, the first.
fn grant_named(grants: &[Grant], words: &str) -> Result<usize, String> {
    if words.is_empty() {
        return Err("which grant is named by what it says".into());
    }
    grants
        .iter()
        .position(|g| g.to_string() == words)
        .ok_or_else(|| "no grant reads that way now".to_string())
}

/// **A clause's parameter**: `with`, or the member chosen where the
/// clause names one and `with` was left empty (`crate::acts`,
/// `Kind::Member`).
fn clause_value(f: &[(String, String)]) -> &str {
    match field(f, "with") {
        "" => field(f, "member"),
        w => w,
    }
}

/// One field, or the empty string: a control the page did not draw is one
/// the act will refuse for what it says rather than for being absent.
fn field<'a>(f: &'a [(String, String)], name: &str) -> &'a str {
    f.iter()
        .find(|(k, _)| k == name)
        .map_or("", |(_, v)| v.as_str())
}

/// Every value under one name: a checkbox group posts one field per box
/// ticked.
fn fields<'a>(f: &'a [(String, String)], name: &str) -> Vec<&'a str> {
    f.iter()
        .filter(|(k, _)| k == name)
        .map(|(_, v)| v.as_str())
        .collect()
}

/// Percent-decoding, and `+` for a space.
fn unescape(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b'%' if i + 2 < b.len() => match (hex_nibble(b[i + 1]), hex_nibble(b[i + 2])) {
                (Some(hi), Some(lo)) => {
                    out.push((hi << 4) | lo);
                    i += 3;
                }
                _ => {
                    out.push(b'%');
                    i += 1;
                }
            },
            c => {
                out.push(c);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).to_string()
}

fn hex_nibble(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

#[cfg(test)]
mod unescape_tests {
    use super::{asked, unescape};

    #[test]
    fn unescape_handles_multibyte_utf8_after_percent_without_panicking() {
        assert_eq!(unescape("%aé"), "%aé");
        assert_eq!(unescape("%é"), "%é");
        assert_eq!(unescape("a+b%21%aé"), "a b!%aé");
    }

    #[test]
    fn asked_auto_allocates_free_port_when_omitted_or_auto_and_still_refuses_zero() {
        let base = || {
            vec![
                ("resource".to_string(), "11".repeat(32)),
                ("owner".to_string(), "22".repeat(32)),
                (
                    "image".to_string(),
                    format!("example.invalid/app@sha256:{}", "ab".repeat(32)),
                ),
                ("authority".to_string(), "app.example".into()),
            ]
        };
        let p_omitted = asked(&base(), &[7460, 7461]).expect("omitted port allocates");
        assert!(p_omitted.port >= 7462);
        let mut with_auto = base();
        with_auto.push(("port".to_string(), "auto".to_string()));
        let p_auto = asked(&with_auto, &[7460]).expect("auto port allocates");
        assert!(p_auto.port >= 7461);
        let mut with_zero = base();
        with_zero.push(("port".to_string(), "0".to_string()));
        assert!(
            asked(&with_zero, &[]).is_err(),
            "port=0 must remain refused"
        );
    }
}
