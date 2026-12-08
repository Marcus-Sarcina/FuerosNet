//! **The host surface a socket-backed instance calls**
//! (`infra-client-requirements.md` §9.3, `resource-requirements.md` §3.3):
//! its storage block, a write to its log, and what it counts as waiting
//! for a member, which reaches the member's page.
//!
//! The host is the write path, which is the whole reason this module
//! exists [author, 2026-11-05]. §9.3 makes the byte ceiling the
//! host's to enforce **on every write**, with the refusal naming it; a
//! package writing the host's filesystem directly is one the host does not
//! interpose on, so the rule would bind nobody and what named the ceiling
//! would be the operating system's `ENOSPC` rather than the node's answer.
//! Asked for over a surface, one implementation — `rhtn_resources::Block` —
//! enforces it for both kinds of package, and nothing is reserved in
//! advance on a machine whose storage is finite.
//!
//! **What says which instance is calling is a secret, not the path.** Every
//! instance is told one on the relationships exchange, beside where to
//! reach this surface, and the instance is resolved *from* the secret. So
//! there is no instance to name in a request and none that could be named:
//! an instance that could address another's block would be something to
//! defend against, where one that cannot ask for it needs no defence.
//!
//! **Where it binds is the loopback, on whatever port is free.** Nothing
//! off this machine may reach it, the instances it serves are on the same
//! machine by `hosting.rs`'s own rule (plain HTTP may only cross a local
//! socket), and the port is told rather than agreed in advance — so there
//! is no number for a configuration, a firewall rule or a document to
//! carry, and no default to be wrong. Reaching the port is evidence of
//! nothing on its own, as §3.3 says of the leg running the other way: the
//! secret is the whole of the authorisation.

use rhtn_archive::Keyhash;
use rhtn_resources::{Block, LogFile};
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

/// The longest request this surface reads, body included.  A block write
/// is one HTTP message, so this bounds how much may be written at once —
/// not how large a block may be, which is the manifest's ceiling.
const MAX_REQUEST: usize = 1 << 20;

/// How long one caller may take to send its request.
const CALLER_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(10);

/// What one instance may reach here.
struct Held {
    /// The instance, which the secret resolves to.
    instance: Keyhash,
    /// Its secret, as it presents it.
    secret: [u8; 32],
    /// Its block, where it has one.
    block: Option<Arc<Block>>,
    /// Its log, where it has one.
    log: Option<Arc<LogFile>>,
    /// Whether this instance imported `rhtn/1:members` and may read its
    /// granted member list (`GET /members`).
    may_list_members: bool,
}

/// **What a presented secret resolved to**: the instance it belongs to and
/// what that instance may reach.  A named type because the request path
/// carries all three together and a tuple of them reads as nothing.
struct Reached {
    instance: Keyhash,
    block: Option<Arc<Block>>,
    log: Option<Arc<LogFile>>,
    may_list_members: bool,
}

/// **Where a notice goes once the surface has read it**: the instance, the
/// principal it named, the count and the line, and back why it was not
/// taken. The running node's ([`HostSurface::notices_to`]), since the
/// members and their sessions are its.
pub type Notices =
    Arc<dyn Fn(Keyhash, [u8; 32], u32, Option<String>) -> Result<(), String> + Send + Sync>;

/// **Where a granted-members lookup is answered**: given the calling
/// instance's keyhash, returns every in-horizon member currently granted
/// `connect` on it (identified solely by pairwise principal, roles, and
/// published alias). Wired once the node is up ([`HostSurface::members_to`]).
pub type Members =
    Arc<dyn Fn(Keyhash) -> Result<Vec<rhtn_node::resources::GrantedMember>, String> + Send + Sync>;

/// The surface, bound and holding what each instance may reach.
pub struct HostSurface {
    listener: TcpListener,
    bound: SocketAddr,
    held: Mutex<Vec<Held>>,
    notices: Mutex<Option<Notices>>,
    members: Mutex<Option<Members>>,
}

impl HostSurface {
    /// Bind on the loopback, on a free port.  **The listener is bound
    /// here rather than in [`HostSurface::serve`]** because the port is
    /// part of what the relationships exchange tells an instance, and
    /// hosting is applied before anything is served: a surface whose
    /// address was not yet known would be told to nobody.
    pub async fn bind() -> std::io::Result<Arc<HostSurface>> {
        let listener = TcpListener::bind(SocketAddr::from(([127, 0, 0, 1], 0))).await?;
        let bound = listener.local_addr()?;
        Ok(Arc::new(HostSurface {
            listener,
            bound,
            held: Mutex::new(Vec::new()),
            notices: Mutex::new(None),
            members: Mutex::new(None),
        }))
    }

    /// Where it bound.
    #[must_use]
    pub fn bound(&self) -> SocketAddr {
        self.bound
    }

    /// The URL an instance is told for its block.
    #[must_use]
    pub fn block_url(&self) -> String {
        format!("http://{}/block", self.bound)
    }

    /// The URL an instance is told for its log.
    #[must_use]
    pub fn log_url(&self) -> String {
        format!("http://{}/log", self.bound)
    }

    /// The URL an instance is told for its notices.
    #[must_use]
    pub fn notices_url(&self) -> String {
        format!("http://{}/notices", self.bound)
    }

    /// The URL an instance that imported `rhtn/1:members` is told to read its
    /// granted member list (`GET /members`).
    #[must_use]
    pub fn members_url(&self) -> String {
        format!("http://{}/members", self.bound)
    }

    /// **Where the notices this surface reads go** once the node is up: a
    /// notice arriving before then is refused as one with nowhere to go.
    pub fn notices_to(&self, sink: Notices) {
        *self.notices.lock().unwrap() = Some(sink);
    }

    /// **Where `GET /members` reads from** once the node is up.
    pub fn members_to(&self, sink: Members) {
        *self.members.lock().unwrap() = Some(sink);
    }

    /// Record whether `instance` imported `rhtn/1:members`.
    pub fn set_members_allowed(&self, instance: Keyhash, allowed: bool) {
        let mut held = self.held.lock().unwrap();
        if let Some(h) = held.iter_mut().find(|h| h.instance == instance) {
            h.may_list_members = allowed;
        }
    }

    /// **What this instance presents, minted once and kept while it is
    /// hosted.**  Re-applying the hosting file does not rotate a secret an
    /// instance still holds: the facts are re-pushed on every change
    /// (`resource-requirements.md` §3.3), and an instance that had not yet
    /// taken the new push would otherwise be refused at its own block for
    /// as long as that took.
    pub fn register(
        &self,
        instance: Keyhash,
        block: Option<Arc<Block>>,
        log: Option<Arc<LogFile>>,
    ) -> [u8; 32] {
        let mut secret = [0u8; 32];
        {
            use aws_lc_rs::rand::SecureRandom as _;
            // a surface that could not mint a secret must not fall back to
            // a guessable one: an all-zero secret matches nothing, since a
            // registration that failed here is one no instance was told
            if aws_lc_rs::rand::SystemRandom::new()
                .fill(&mut secret)
                .is_err()
            {
                crate::say!(
                    "rhtnd: no randomness for a hosted instance's secret; its block is unreachable"
                );
                return [0u8; 32];
            }
        }
        self.register_with(instance, block, log, secret)
    }

    /// Register under the secret the host established for the instance
    /// when it started it [author, 2026-11-15]: one secret both ways, so
    /// what the node presents on the hop to the instance is what the
    /// instance presents here.  An instance held already keeps its secret
    /// and takes the block and log given.
    pub fn register_with(
        &self,
        instance: Keyhash,
        block: Option<Arc<Block>>,
        log: Option<Arc<LogFile>>,
        secret: [u8; 32],
    ) -> [u8; 32] {
        let mut held = self.held.lock().unwrap();
        if let Some(h) = held.iter_mut().find(|h| h.instance == instance) {
            h.block = block;
            h.log = log;
            return h.secret;
        }
        held.push(Held {
            instance,
            secret,
            block,
            log,
            may_list_members: false,
        });
        secret
    }

    /// **Forget every instance not in `these`**: an instance the operator
    /// stopped hosting keeps nothing here, and its secret stops working
    /// with the binding rather than after it.
    pub fn retain(&self, these: &[Keyhash]) {
        self.held
            .lock()
            .unwrap()
            .retain(|h| these.contains(&h.instance));
    }

    /// Accept until dropped.
    pub async fn serve(self: Arc<Self>) {
        tracing::info!(
            target: "daemon",
            step = "host_surface_open",
            listen = %self.bound,
            "daemon.lifecycle"
        );
        // **and said where an operator will actually see it** [2026-11-05]:
        // a releasable build caps the static tracing level, so the line
        // above exists in no shipped image — verified on the bench, where
        // `podman logs` held every `say!` line and not one
        // `daemon.lifecycle`. An operator whose hosted package cannot
        // reach its block needs to know this is up and where, and the two
        // surfaces beside it announce themselves the same way.
        crate::say!(
            "rhtnd: the surface its hosted packages reach their block and log over, on {} \
             (loopback only; each instance is told the address and its own secret with its \
             relationships)",
            self.bound
        );
        loop {
            let Ok((stream, _)) = self.listener.accept().await else {
                continue;
            };
            let me = self.clone();
            // one instance's slow request is its own and not everyone's
            tokio::spawn(async move {
                let _ = tokio::time::timeout(CALLER_TIMEOUT * 3, me.exchange(stream)).await;
            });
        }
    }

    /// One connection: read a request, answer it, close.
    async fn exchange(&self, mut stream: TcpStream) {
        let began = std::time::Instant::now();
        let mut buf = Vec::new();
        let (head, body) = loop {
            let mut chunk = [0u8; 4096];
            let Some(left) = CALLER_TIMEOUT.checked_sub(began.elapsed()) else {
                let _ = answer(&mut stream, 408, "the request did not all arrive\n").await;
                return;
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
            match complete(&buf) {
                Ok(Some(whole)) => break whole,
                Ok(None) => {}
                Err((code, msg)) => {
                    let _ = answer(&mut stream, code, msg).await;
                    return;
                }
            }
        };
        let (code, media, body) = self.act(&head, &body);
        let _ = answer_bytes(&mut stream, code, media, &body).await;
    }

    /// The act itself, given the request's head and body: a code, optional
    /// media type, and what to answer with.  **Separated from the socket** so
    /// the tests drive what the surface decides rather than how it reads.
    fn act(&self, head: &str, body: &[u8]) -> (u16, Option<&'static str>, Vec<u8>) {
        let mut lines = head.lines();
        let Some(request) = lines.next() else {
            return (400, None, b"no request line\n".to_vec());
        };
        let mut parts = request.split(' ');
        let (Some(method), Some(target)) = (parts.next(), parts.next()) else {
            return (400, None, b"no method and target\n".to_vec());
        };
        // **a target with more than one reading is refused outright**, the
        // rule `resource-requirements.md` §3.3 already states for the leg
        // running the other way: an escape or a dot segment is a target
        // this surface and the caller could read differently
        if target.contains('%') || target.contains("/.") {
            return (
                400,
                None,
                b"that target has more than one reading\n".to_vec(),
            );
        }
        let Some(secret) = header(head, "rhtn-secret").and_then(unhex32) else {
            return (401, None, b"present rhtn-secret\n".to_vec());
        };
        let Some(Reached {
            instance,
            block,
            log,
            may_list_members,
        }) = self.resolve(&secret)
        else {
            // nothing of which instance, or whether one exists: an
            // unknown secret and a known one for a package with no block
            // are the same answer
            return (401, None, b"that secret reaches nothing here\n".to_vec());
        };
        let (path, query) = match target.split_once('?') {
            Some((p, q)) => (p, q),
            None => (target, ""),
        };
        let said = |code: u16, s: String| (code, None, s.into_bytes());
        match (method, path) {
            // the block's own operations (§9.3)
            ("GET", "/block") => {
                let Some(b) = block else {
                    return (404, None, b"this instance has no block\n".to_vec());
                };
                said(200, b.list().join("\n") + "\n")
            }
            ("POST", "/log") => {
                let Some(l) = log else {
                    return (404, None, b"this instance has no log\n".to_vec());
                };
                let Ok(line) = std::str::from_utf8(body) else {
                    return (400, None, b"a log line is text\n".to_vec());
                };
                // the host stamps it, which `LogFile::write` does
                l.write(line.trim_end_matches(['\n', '\r']));
                (204, None, Vec::new())
            }
            // **the log is outward only** (§9.3): the package writes and
            // the operator reads, so there is nothing here to read back
            ("GET", "/log") => (
                405,
                None,
                b"the log is written here and read by your operator\n".to_vec(),
            ),
            // **granted members of this resource** (`infra-client-requirements.md`
            // §9.3, `resource-requirements.md` §3.3): available only to packages
            // whose manifest imported `rhtn/1:members`. Each entry names a
            // granted in-horizon member solely by pairwise principal (never raw
            // network keyhash), along with its materialised roles and published
            // display alias if held.
            ("GET", "/members") => {
                if !may_list_members {
                    return (
                        403,
                        None,
                        b"this package did not import rhtn/1:members\n".to_vec(),
                    );
                }
                let sink = self.members.lock().unwrap().clone();
                let Some(sink) = sink else {
                    return (503, None, b"this node is not up yet\n".to_vec());
                };
                match sink(instance) {
                    Ok(list) => {
                        let items: Vec<serde_json::Value> = list
                            .into_iter()
                            .map(|m| {
                                serde_json::json!({
                                    "principal": rhtn_node::http::base64url(&m.principal),
                                    "roles": m.roles,
                                    "alias": m.alias,
                                })
                            })
                            .collect();
                        let json = serde_json::json!({ "members": items }).to_string();
                        (
                            200,
                            Some("application/json; charset=utf-8"),
                            format!("{json}\n").into_bytes(),
                        )
                    }
                    Err(why) => said(403, format!("{why}\n")),
                }
            }
            (_, "/members") => (405, None, b"members are read with GET\n".to_vec()),
            // **what the instance counts as waiting for one member**
            // (`resource-requirements.md` §3.3) [author, 2026-11-23]: the
            // count in the query, the line as the body, the latest
            // replacing what it said before
            ("PUT", p) if p.starts_with("/notices/") => {
                let Some(principal) = rhtn_node::federation::unbase64url(&p["/notices/".len()..])
                    .and_then(|b| <[u8; 32]>::try_from(b).ok())
                else {
                    return (
                        400,
                        None,
                        b"name the member by the principal you were given\n".to_vec(),
                    );
                };
                let Some(count) = number(query, "count").and_then(|n| u32::try_from(n).ok()) else {
                    return (
                        400,
                        None,
                        b"say the count as ?count=, 0 to withdraw\n".to_vec(),
                    );
                };
                let Ok(line) = std::str::from_utf8(body) else {
                    return (400, None, b"a line is text\n".to_vec());
                };
                let line = line.trim_end_matches(['\n', '\r']);
                let line = (!line.is_empty()).then(|| line.to_string());
                let sink = self.notices.lock().unwrap().clone();
                let Some(sink) = sink else {
                    return (503, None, b"this node is not up yet\n".to_vec());
                };
                match sink(instance, principal, count, line) {
                    Ok(()) => (204, None, Vec::new()),
                    Err(why) => said(404, format!("{why}\n")),
                }
            }
            _ => {
                let Some(name) = path.strip_prefix("/block/") else {
                    return (404, None, b"not a path this surface has\n".to_vec());
                };
                let Some(b) = block else {
                    return (404, None, b"this instance has no block\n".to_vec());
                };
                let (code, body) = self.on_block(method, name, query, body, &b, instance);
                (code, None, body)
            }
        }
    }

    /// One act against one instance's block.
    fn on_block(
        &self,
        method: &str,
        name: &str,
        query: &str,
        body: &[u8],
        block: &Block,
        instance: Keyhash,
    ) -> (u16, Vec<u8>) {
        let (name, tail) = match name.split_once('/') {
            Some((n, t)) => (n, t),
            None => (name, ""),
        };
        let said = |code: u16, s: String| (code, s.into_bytes());
        match (method, tail) {
            ("GET", "size") => match block.size(name) {
                Ok(n) => said(200, format!("{n}\n")),
                Err(e) => said(404, format!("{e}\n")),
            },
            ("POST", "sync") => match block.sync(name) {
                Ok(()) => (204, Vec::new()),
                Err(e) => said(404, format!("{e}\n")),
            },
            ("GET", "") => {
                let offset = number(query, "offset").unwrap_or(0);
                let len = number(query, "len").unwrap_or(MAX_REQUEST as u64);
                match block.read(name, offset, len.min(MAX_REQUEST as u64) as usize) {
                    Ok(bytes) => (200, bytes),
                    Err(e) => said(404, format!("{e}\n")),
                }
            }
            ("PUT", "") => {
                let offset = number(query, "offset").unwrap_or(0);
                match block.write(name, offset, body) {
                    Ok(after) => said(200, format!("{after}\n")),
                    Err(e) => {
                        // **the ceiling is not a fault of the host's**, and
                        // the refusal names it because `Block::write`
                        // already does (§9.3)
                        let over = block.would_exceed(name, offset, body.len()).is_some();
                        if over {
                            tracing::info!(
                                target: "daemon",
                                instance = %hex8(&instance),
                                "daemon.block_over_ceiling"
                            );
                        }
                        said(if over { 413 } else { 400 }, format!("{e}\n"))
                    }
                }
            }
            ("DELETE", "") => match block.remove(name) {
                Ok(()) => (204, Vec::new()),
                Err(e) => said(404, format!("{e}\n")),
            },
            _ => (405, b"not something this surface does\n".to_vec()),
        }
    }

    /// The instance a secret resolves to, compared without leaking where
    /// it stopped matching.
    fn resolve(&self, secret: &[u8; 32]) -> Option<Reached> {
        let held = self.held.lock().unwrap();
        let mut found = None;
        for h in held.iter() {
            if aws_lc_rs::constant_time::verify_slices_are_equal(&h.secret, secret).is_ok() {
                found = Some(Reached {
                    instance: h.instance,
                    block: h.block.clone(),
                    log: h.log.clone(),
                    may_list_members: h.may_list_members,
                });
            }
        }
        found
    }
}

type CompleteRequest = (String, Vec<u8>);

/// The head and body of a complete HTTP/1.1 message, where `buf` holds
/// one: headers to the blank line, then `content-length` bytes. Rejects
/// `transfer-encoding`, duplicate `content-length`, invalid lengths, and
/// overflowing sizes with an HTTP status rather than panicking or reading zero.
fn complete(buf: &[u8]) -> Result<Option<CompleteRequest>, (u16, &'static str)> {
    let Some(end) = buf.windows(4).position(|w| w == b"\r\n\r\n") else {
        return Ok(None);
    };
    let head = String::from_utf8_lossy(&buf[..end]).to_string();
    let mut cl_seen: Option<usize> = None;
    for l in head.lines().skip(1) {
        let Some((k, v)) = l.split_once(':') else {
            continue;
        };
        let k = k.trim();
        if k.eq_ignore_ascii_case("transfer-encoding") {
            return Err((
                400,
                "chunked transfer-encoding is not supported on the host surface\n",
            ));
        }
        if k.eq_ignore_ascii_case("content-length") {
            if cl_seen.is_some() {
                return Err((400, "duplicate content-length header\n"));
            }
            let parsed = v
                .trim()
                .parse::<usize>()
                .map_err(|_| (400, "invalid content-length header\n"))?;
            if parsed > MAX_REQUEST {
                return Err((413, "the request is larger than this surface takes\n"));
            }
            cl_seen = Some(parsed);
        }
    }
    let want = cl_seen.unwrap_or(0);
    let from = end + 4;
    let total = from
        .checked_add(want)
        .ok_or((413, "the request is larger than this surface takes\n"))?;
    if total > MAX_REQUEST {
        return Err((413, "the request is larger than this surface takes\n"));
    }
    if buf.len() < total {
        return Ok(None);
    }
    Ok(Some((head, buf[from..total].to_vec())))
}

/// One header's value, case-insensitively.
fn header(head: &str, name: &str) -> Option<String> {
    head.lines().skip(1).find_map(|l| {
        let (k, v) = l.split_once(':')?;
        k.trim()
            .eq_ignore_ascii_case(name)
            .then(|| v.trim().to_string())
    })
}

/// One `name=<digits>` from a query string.
fn number(query: &str, name: &str) -> Option<u64> {
    query.split('&').find_map(|p| {
        let (k, v) = p.split_once('=')?;
        (k == name).then(|| v.parse().ok())?
    })
}

fn unhex32(s: String) -> Option<[u8; 32]> {
    if s.len() != 64 {
        return None;
    }
    let mut out = [0u8; 32];
    for (i, b) in out.iter_mut().enumerate() {
        *b = u8::from_str_radix(s.get(i * 2..i * 2 + 2)?, 16).ok()?;
    }
    Some(out)
}

fn hex8(k: &Keyhash) -> String {
    k.iter().take(4).map(|b| format!("{b:02x}")).collect()
}

/// The secret as an instance is told it.
#[must_use]
pub fn hex_secret(s: &[u8; 32]) -> String {
    s.iter().map(|b| format!("{b:02x}")).collect()
}

async fn answer(stream: &mut TcpStream, code: u16, body: &str) -> std::io::Result<()> {
    answer_bytes(stream, code, None, body.as_bytes()).await
}

async fn answer_bytes(
    stream: &mut TcpStream,
    code: u16,
    media: Option<&'static str>,
    body: &[u8],
) -> std::io::Result<()> {
    let ct = match media {
        Some(m) => format!("content-type: {m}\r\n"),
        None => String::new(),
    };
    let head = format!(
        "HTTP/1.1 {code} \r\n{ct}content-length: {}\r\nconnection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(head.as_bytes()).await?;
    stream.write_all(body).await?;
    stream.flush().await
}
