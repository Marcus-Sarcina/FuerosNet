//! **An operator's way to the machine their instance runs on** [author,
//! 2026-11-27] (`infra-client-requirements.md` §8.2;
//! `light-client-requirements.md` §10).
//!
//! An instance's administration surface is a socket in the node's own
//! state, and no port: a hosted package shares the machine's network, so a
//! port there would be one any package could reach. What reaches the
//! socket is the machine's own ssh, opened with the key an operator's
//! client derives from its signing seed (`rhtn_crypto::ssh`), which the
//! machine took as its one `authorized_keys` line when it was launched. So
//! every client that holds the seed administers, a phone as a desktop
//! does, and one restored from the phrase holds the same key again.
//!
//! **Three things and no more**: open a session, pinning the machine's
//! host key where one is held; carry one HTTP exchange to the surface's
//! socket through it; and run one command for what it prints, which is how
//! a client reads why a machine it launched is not serving yet.
//!
//! **A session carries as many exchanges as it is asked for**, each on a
//! channel of its own, and [`Sessions`] keeps the one a client just used
//! for the exchange that follows it: a renewal is some forty exchanges,
//! and a session opened for each spent most of its half second on the
//! handshake [bench, 2026-11-28].
//!
//! **The key is used here and kept nowhere**: it is derived by the caller
//! for the call, parsed for the session's one authentication, and dropped.
//! A kept session holds no key.

use russh::client;
use russh::keys::PrivateKeyWithHashAlg;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

/// Where a launched instance's surface listens: the path the launch
/// writes into its configuration.
pub use rhtn_launch::SURFACE_SOCKET;

/// The port a machine's ssh answers on.
pub const SSH_PORT: u16 = 22;

/// The user a launched machine's one key opens (`rhtn_launch::user_data`).
pub const USER: &str = "root";

/// How long reaching the machine and proving this key to it may take.
pub const OPENING: Duration = Duration::from_secs(20);

/// The most one answer may carry: the surface's own pages and
/// declarations are a few tens of kilobytes, and a log a bounded tail.
pub const MAX_ANSWER: usize = 4 << 20;

/// How long a session is kept after its last exchange, for the next one
/// ([`Sessions`]).
pub const KEEPING: Duration = Duration::from_secs(30);

/// How long a kept session may take to open a channel before it is taken
/// for gone: one round trip on a session that lives, and a wait that never
/// ends on one whose network went away under it.
pub const REOPENING: Duration = Duration::from_secs(5);

/// Why a machine was not reached, in the terms a person can act on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failure {
    /// Nothing answered at the address, or the session did not open.
    Unreachable(String),
    /// The machine showed a host key other than the one pinned for it.
    HostChanged {
        /// The key held for this machine.
        pinned: String,
        /// The key it showed.
        shown: String,
    },
    /// The machine answered and refused this identity's key.
    KeyRefused,
    /// The machine is up and the node's surface is not: nothing listens
    /// at the socket.
    NoSurface(String),
    /// It took longer than its budget.
    TimedOut,
    /// What came back does not read.
    Protocol(String),
}

impl std::fmt::Display for Failure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Failure::Unreachable(why) => write!(f, "the machine was not reached: {why}"),
            Failure::HostChanged { .. } => f.write_str(
                "the machine at that address is not the one this client launched: it shows a different host key",
            ),
            Failure::KeyRefused => {
                f.write_str("the machine refused this identity's key, so it is not one it launched")
            }
            Failure::NoSurface(why) => {
                write!(f, "the machine is up and its node is not answering: {why}")
            }
            Failure::TimedOut => f.write_str("the machine did not answer in time"),
            Failure::Protocol(why) => write!(f, "the machine's answer does not read: {why}"),
        }
    }
}

/// A machine, as a client names it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Machine {
    /// Its address.
    pub host: String,
    /// Where its ssh answers ([`SSH_PORT`] on a launched machine).
    pub port: u16,
    /// **Its host key, where this client holds one**: `ssh-ed25519
    /// <base64>`, the line a launch mints and hands the machine
    /// (`rhtn_launch::host_key_section`) or the one it showed at first
    /// contact. Held, a machine showing any other is refused; absent, the
    /// one it shows is reported for the caller to keep.
    pub pinned: Option<String>,
}

impl Machine {
    /// The machine at `host`, on the port a launch leaves ssh on.
    #[must_use]
    pub fn at(host: &str, pinned: Option<String>) -> Machine {
        Machine {
            host: host.to_string(),
            port: SSH_PORT,
            pinned,
        }
    }
}

/// The algorithm and key of an `authorized_keys`-style line, without its
/// comment: what two lines naming one key have in common.
fn bare(line: &str) -> String {
    line.split_whitespace()
        .take(2)
        .collect::<Vec<_>>()
        .join(" ")
}

/// What the session's one decision reads: the pin, and what was shown.
struct Pin {
    pinned: Option<String>,
    shown: Arc<Mutex<Option<String>>>,
}

impl client::Handler for Pin {
    type Error = russh::Error;

    async fn check_server_key(
        &mut self,
        key: &russh::keys::PublicKeyOrCertificate,
    ) -> Result<bool, Self::Error> {
        // a certificate is not what a launched machine shows, and is not
        // a key this client could have pinned
        let russh::keys::PublicKeyOrCertificate::PublicKey { key, .. } = key else {
            return Ok(false);
        };
        let Ok(line) = key.to_openssh() else {
            return Ok(false);
        };
        let shown = bare(&line);
        let accepted = self.pinned.as_deref().is_none_or(|p| bare(p) == shown);
        *self.shown.lock().unwrap() = Some(shown);
        Ok(accepted)
    }
}

/// An open session to one machine.
pub struct Session {
    handle: client::Handle<Pin>,
    /// The host key the machine showed, as [`Machine::pinned`] holds one.
    pub host_key: String,
    /// Whether this session has ever successfully opened a streamlocal
    /// forward.
    ///
    /// **Boot-sequencing invariant [bench, 2026-11-30]:** On a newly booted
    /// cloud-init host (Debian / DigitalOcean), `sshd` accepts public-key
    /// auth *before* cloud-init finishes configuring PAM/root (`pam_unix:
    /// expired password for user root (root enforced)`) and restarting
    /// `sshd`. That early forked `sshd-session` permanently refuses every
    /// `direct-streamlocal` channel (`refused streamlocal port forward`) for
    /// its entire lifetime — and OpenSSH replies with `SSH_OPEN_CONNECT_FAILED`
    /// (`ConnectFailed`), **not** `AdministrativelyProhibited`. If
    /// [`Sessions`] keeps an unverified session after a `ConnectFailed` poll,
    /// each 10 s poll resets `KEEPING` and reuses the same dead `sshd-session`
    /// until the 4-minute boot wait times out, even though `rhtnd` opened
    /// `/var/lib/rhtn/admin.sock` minutes earlier.
    ///
    /// Therefore a session is retained after a streamlocal open failure **only**
    /// once `forward_ok` is `true` (it has proved forwarding works) and the
    /// failure is not `AdministrativelyProhibited`.
    forward_ok: std::sync::atomic::AtomicBool,
}

impl Session {
    /// **Open a session to `machine` as the identity `key` is derived
    /// from**, refusing a machine that shows a host key other than the one
    /// pinned.
    pub async fn open(
        machine: &Machine,
        key: &rhtn_crypto::ssh::HostControlKey,
    ) -> Result<Session, Failure> {
        let shown = Arc::new(Mutex::new(None));
        let pin = Pin {
            pinned: machine.pinned.clone(),
            shown: shown.clone(),
        };
        let config = Arc::new(client::Config {
            inactivity_timeout: Some(Duration::from_secs(300)),
            ..Default::default()
        });
        let opening = async {
            let mut handle =
                client::connect(config, (machine.host.as_str(), machine.port), pin).await?;
            let private = russh::keys::decode_secret_key(&key.private_key, None)
                .map_err(russh::Error::from)?;
            let auth = handle
                .authenticate_publickey(USER, PrivateKeyWithHashAlg::new(Arc::new(private), None))
                .await?;
            Ok::<_, russh::Error>((handle, auth.success()))
        };
        let opened = tokio::time::timeout(OPENING, opening).await;
        let seen = shown.lock().unwrap().clone();
        match opened {
            Err(_) => Err(Failure::TimedOut),
            Ok(Err(e)) => match (&machine.pinned, seen) {
                // the session ended at the key check, and a key was shown
                // that is not the one held
                (Some(p), Some(s)) if bare(p) != s => Err(Failure::HostChanged {
                    pinned: bare(p),
                    shown: s,
                }),
                _ => Err(Failure::Unreachable(e.to_string())),
            },
            Ok(Ok((_, false))) => Err(Failure::KeyRefused),
            Ok(Ok((handle, true))) => Ok(Session {
                handle,
                host_key: seen.unwrap_or_default(),
                forward_ok: std::sync::atomic::AtomicBool::new(false),
            }),
        }
    }

    /// Whether the session has ended: the machine closed it, or the
    /// connection under it went.
    #[must_use]
    pub fn ended(&self) -> bool {
        self.handle.is_closed()
    }

    /// A channel to the socket at `socket`, or why none opened. **Nothing
    /// of a request has crossed yet**, which is what lets [`Sessions`] ask
    /// again on a fresh session.
    ///
    /// Returns `(Failure, keep)`: `keep` is `true` only when this session has
    /// already proved streamlocal forwarding works (`forward_ok == true`) AND
    /// the error is not `AdministrativelyProhibited`. An unverified session
    /// failing on its first forward (such as an early cloud-init `sshd-session`
    /// refusing forwards with `ConnectFailed`) returns `keep = false` so
    /// [`Sessions`] drops it and opens a fresh session on the next poll.
    async fn channel_to(
        &self,
        socket: &str,
    ) -> Result<russh::Channel<client::Msg>, (Failure, bool)> {
        match self.handle.channel_open_direct_streamlocal(socket).await {
            Ok(ch) => {
                self.forward_ok
                    .store(true, std::sync::atomic::Ordering::Relaxed);
                Ok(ch)
            }
            Err(e) => {
                let verified = self.forward_ok.load(std::sync::atomic::Ordering::Relaxed);
                let keep = verified && keep_after_channel_error(&e);
                Err((Failure::NoSurface(e.to_string()), keep))
            }
        }
    }

    /// **One HTTP/1.1 exchange with the surface at `socket`**, through
    /// this session: the status and the body.
    pub async fn exchange(
        &self,
        socket: &str,
        method: &str,
        path: &str,
        media: Option<&str>,
        body: &[u8],
        budget: Duration,
    ) -> Result<(u16, Vec<u8>), Failure> {
        let exchanged = async {
            let channel = self.channel_to(socket).await.map_err(|(e, _)| e)?;
            converse(channel, method, path, media, body).await
        };
        tokio::time::timeout(budget, exchanged)
            .await
            .unwrap_or(Err(Failure::TimedOut))
    }

    /// A channel a command runs on, or why none opened; nothing has been
    /// asked of the machine yet.
    async fn channel_for_a_command(&self) -> Result<russh::Channel<client::Msg>, (Failure, bool)> {
        self.handle
            .channel_open_session()
            .await
            .map_err(|e| (Failure::Protocol(e.to_string()), true))
    }

    /// **Run `command` on the machine for what it prints**: its exit
    /// status, where it gave one, and its standard output and error
    /// together, cut at [`MAX_ANSWER`].
    pub async fn run(
        &self,
        command: &str,
        budget: Duration,
    ) -> Result<(Option<u32>, Vec<u8>), Failure> {
        let ran = async {
            let channel = self.channel_for_a_command().await.map_err(|(e, _)| e)?;
            said_by(channel, command).await
        };
        tokio::time::timeout(budget, ran)
            .await
            .unwrap_or(Err(Failure::TimedOut))
    }

    /// End the session.
    pub async fn close(self) {
        let _ = self
            .handle
            .disconnect(russh::Disconnect::ByApplication, "", "en")
            .await;
    }
}

/// One HTTP/1.1 request written to `channel` and its answer read whole.
async fn converse(
    channel: russh::Channel<client::Msg>,
    method: &str,
    path: &str,
    media: Option<&str>,
    body: &[u8],
) -> Result<(u16, Vec<u8>), Failure> {
    let mut stream = channel.into_stream();
    let mut head = format!(
        "{method} {path} HTTP/1.1\r\nhost: surface\r\ncontent-length: {}\r\nconnection: close\r\n",
        body.len()
    );
    if let Some(m) = media {
        head.push_str(&format!("content-type: {m}\r\n"));
    }
    head.push_str("\r\n");
    let wrote = async {
        stream.write_all(head.as_bytes()).await?;
        stream.write_all(body).await?;
        stream.flush().await
    };
    wrote.await.map_err(|e| Failure::Protocol(e.to_string()))?;
    let mut out = Vec::new();
    let mut chunk = [0u8; 8192];
    loop {
        let n = stream
            .read(&mut chunk)
            .await
            .map_err(|e| Failure::Protocol(e.to_string()))?;
        if n == 0 {
            break;
        }
        out.extend_from_slice(&chunk[..n]);
        if out.len() > MAX_ANSWER {
            return Err(Failure::Protocol(
                "the answer is larger than this client takes".into(),
            ));
        }
    }
    answer_of(&out)
}

/// `command` run on `channel`: its exit status and what it printed.
async fn said_by(
    mut channel: russh::Channel<client::Msg>,
    command: &str,
) -> Result<(Option<u32>, Vec<u8>), Failure> {
    channel
        .exec(true, command)
        .await
        .map_err(|e| Failure::Protocol(e.to_string()))?;
    let mut out = Vec::new();
    let mut status = None;
    while let Some(msg) = channel.wait().await {
        match msg {
            russh::ChannelMsg::Data { data } | russh::ChannelMsg::ExtendedData { data, .. } => {
                let room = MAX_ANSWER.saturating_sub(out.len());
                if room > 0 {
                    out.extend_from_slice(&data[..data.len().min(room)]);
                }
                if out.len() >= MAX_ANSWER {
                    let _ = channel.close().await;
                    break;
                }
            }
            russh::ChannelMsg::ExitStatus { exit_status } => status = Some(exit_status),
            _ => {}
        }
    }
    Ok((status, out))
}

/// What a channel is opened for.
enum Want<'a> {
    /// The socket at this path.
    Socket(&'a str),
    /// A command.
    Command,
}

impl Want<'_> {
    /// The channel, on `session`: nothing has crossed it yet.
    async fn on(&self, session: &Session) -> Result<russh::Channel<client::Msg>, (Failure, bool)> {
        match self {
            Want::Socket(socket) => session.channel_to(socket).await,
            Want::Command => session.channel_for_a_command().await,
        }
    }
}

/// One kept session and when it was last used.
type Kept = HashMap<(String, u16), (Session, Instant)>;

/// **The sessions a client keeps between exchanges**, one to a machine.
///
/// An exchange takes the session kept for its machine, where one was used
/// within [`KEEPING`], has not ended, and showed the host key the caller
/// pins; it opens one otherwise. A session that carried an exchange to its
/// end is kept for the next, and one that failed is closed.
///
/// **A kept session that will not open a channel is replaced, and the
/// request asked once more**: nothing of the request had crossed, so the
/// machine sees it once. A request that failed after its channel opened is
/// not asked again, since the machine may have acted on it.
///
/// **A session is closed [`KEEPING`] after its last exchange**, where a
/// runtime is there to do it; [`Sessions::forget`] closes them all at
/// once, which is what a change of network asks for.
#[derive(Default, Clone)]
pub struct Sessions {
    kept: Arc<Mutex<Kept>>,
}

impl Sessions {
    /// None kept.
    #[must_use]
    pub fn new() -> Sessions {
        Sessions::default()
    }

    /// How many sessions are kept now.
    #[must_use]
    pub fn kept(&self) -> usize {
        self.kept.lock().unwrap().len()
    }

    /// The session kept for `machine`, taken out of the keeping: none
    /// where it is too old, has ended, or showed another key than the one
    /// now pinned, and then it is closed.
    async fn take(&self, machine: &Machine) -> Option<Session> {
        let held = self
            .kept
            .lock()
            .unwrap()
            .remove(&(machine.host.clone(), machine.port));
        let (session, used) = held?;
        let pinned = machine
            .pinned
            .as_deref()
            .is_none_or(|p| bare(p) == session.host_key);
        if used.elapsed() <= KEEPING && !session.ended() && pinned {
            Some(session)
        } else {
            session.close().await;
            None
        }
    }

    /// Keep `session` for the next exchange with `machine`, closing any
    /// kept there meanwhile, and close it in its turn once it has gone
    /// unused for [`KEEPING`].
    async fn keep(&self, machine: &Machine, session: Session) {
        let at = (machine.host.clone(), machine.port);
        let displaced = self
            .kept
            .lock()
            .unwrap()
            .insert(at.clone(), (session, Instant::now()));
        if let Some((old, _)) = displaced {
            old.close().await;
        }
        if let Ok(runtime) = tokio::runtime::Handle::try_current() {
            let kept = self.kept.clone();
            runtime.spawn(async move {
                tokio::time::sleep(KEEPING + Duration::from_millis(100)).await;
                let stale = {
                    let mut kept = kept.lock().unwrap();
                    match kept.get(&at) {
                        Some((_, used)) if used.elapsed() >= KEEPING => kept.remove(&at),
                        _ => None,
                    }
                };
                if let Some((session, _)) = stale {
                    session.close().await;
                }
            });
        }
    }

    /// A session to `machine` and the channel `want` names on it: the kept
    /// session where it opens one within [`REOPENING`], a fresh session
    /// otherwise.
    async fn channel(
        &self,
        machine: &Machine,
        key: &rhtn_crypto::ssh::HostControlKey,
        want: &Want<'_>,
    ) -> Result<(Session, russh::Channel<client::Msg>), Failure> {
        if let Some(session) = self.take(machine).await {
            match tokio::time::timeout(REOPENING, want.on(&session)).await {
                Ok(Ok(channel)) => return Ok((session, channel)),
                // the machine answered, on a session that lives, and the
                // refusal is not session-policy-bound: what was asked for
                // is not there yet, and a fresh session would hear the same
                Ok(Err((e, true))) if !session.ended() => {
                    self.keep(machine, session).await;
                    return Err(e);
                }
                // the kept session is gone or bound to stale sshd policy
                // (e.g. opened before cloud-init reloaded AllowStreamLocalForwarding)
                _ => session.close().await,
            }
        }
        let session = Session::open(machine, key).await?;
        match tokio::time::timeout(OPENING, want.on(&session)).await {
            Ok(Ok(channel)) => Ok((session, channel)),
            Ok(Err((e, true))) => {
                // the session is already proved healthy (e.g. a non-streamlocal
                // exec channel, or a verified forwarder whose socket is absent)
                self.keep(machine, session).await;
                Err(e)
            }
            Ok(Err((e, false))) => {
                // do not keep an unverified streamlocal session or one whose
                // sshd policy forbids the channel
                session.close().await;
                Err(e)
            }
            Err(_) => {
                session.close().await;
                Err(Failure::TimedOut)
            }
        }
    }

    /// **One exchange with the surface at `socket` on `machine`**, over
    /// the session kept for it or one opened now: the answer, and the host
    /// key the machine showed.
    #[allow(clippy::too_many_arguments)]
    pub async fn exchange(
        &self,
        machine: &Machine,
        key: &rhtn_crypto::ssh::HostControlKey,
        socket: &str,
        method: &str,
        path: &str,
        media: Option<&str>,
        body: &[u8],
        budget: Duration,
    ) -> Result<((u16, Vec<u8>), String), Failure> {
        let (session, channel) = self.channel(machine, key, &Want::Socket(socket)).await?;
        let answered = tokio::time::timeout(budget, converse(channel, method, path, media, body))
            .await
            .unwrap_or(Err(Failure::TimedOut));
        self.settle(machine, session, answered).await
    }

    /// **Run `command` on `machine` for what it prints**, over the session
    /// kept for it or one opened now: what it said, and the host key the
    /// machine showed.
    pub async fn run(
        &self,
        machine: &Machine,
        key: &rhtn_crypto::ssh::HostControlKey,
        command: &str,
        budget: Duration,
    ) -> Result<((Option<u32>, Vec<u8>), String), Failure> {
        let (session, channel) = self.channel(machine, key, &Want::Command).await?;
        let ran = tokio::time::timeout(budget, said_by(channel, command))
            .await
            .unwrap_or(Err(Failure::TimedOut));
        self.settle(machine, session, ran).await
    }

    /// Keep the session where its exchange ended in an answer, and close
    /// it where the exchange broke.
    async fn settle<T>(
        &self,
        machine: &Machine,
        session: Session,
        answered: Result<T, Failure>,
    ) -> Result<(T, String), Failure> {
        let host_key = session.host_key.clone();
        match answered {
            Ok(a) => {
                self.keep(machine, session).await;
                Ok((a, host_key))
            }
            Err(e) => {
                session.close().await;
                Err(e)
            }
        }
    }

    /// **Close every kept session**: the network changed under them, or
    /// the client is done.
    pub async fn forget(&self) {
        let all: Vec<Session> = self
            .kept
            .lock()
            .unwrap()
            .drain()
            .map(|(_, (session, _))| session)
            .collect();
        for session in all {
            session.close().await;
        }
    }

    /// **Close every kept session to `host`** (any port): called when an
    /// operator destroys or forgets a droplet so no stale SSH session outlives
    /// the deleted instance record [bench, 2026-11-30].
    pub async fn forget_host(&self, host: &str) {
        let doomed: Vec<Session> = {
            let mut kept = self.kept.lock().unwrap();
            let keys: Vec<(String, u16)> =
                kept.keys().filter(|(h, _)| h == host).cloned().collect();
            keys.into_iter()
                .filter_map(|k| kept.remove(&k).map(|(s, _)| s))
                .collect()
        };
        for session in doomed {
            session.close().await;
        }
    }
}

/// The status and the body of an HTTP/1.1 answer read whole.
fn answer_of(out: &[u8]) -> Result<(u16, Vec<u8>), Failure> {
    if out.is_empty() {
        return Err(Failure::NoSurface("nothing answered at its socket".into()));
    }
    let split = out
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .ok_or_else(|| Failure::Protocol("the surface's answer has no head".into()))?;
    let status = std::str::from_utf8(&out[..split])
        .ok()
        .and_then(|h| h.split_whitespace().nth(1))
        .and_then(|c| c.parse().ok())
        .ok_or_else(|| Failure::Protocol("the surface's answer has no status".into()))?;
    Ok((status, out[split + 4..].to_vec()))
}

/// **One exchange with the surface of the instance on `machine`**, a
/// session opened for it and closed after: the answer, and the host key
/// the machine showed.
pub async fn exchange(
    machine: &Machine,
    key: &rhtn_crypto::ssh::HostControlKey,
    method: &str,
    path: &str,
    media: Option<&str>,
    body: &[u8],
    budget: Duration,
) -> Result<((u16, Vec<u8>), String), Failure> {
    let session = Session::open(machine, key).await?;
    let answered = session
        .exchange(SURFACE_SOCKET, method, path, media, body, budget)
        .await;
    let host_key = session.host_key.clone();
    session.close().await;
    answered.map(|a| (a, host_key))
}

/// Whether a kept SSH session should be retained after a channel-open refusal.
/// `AdministrativelyProhibited` is bound to the forked `sshd-session`'s loaded
/// config (e.g. a session opened before cloud-init enabled
/// `AllowStreamLocalForwarding` and reloaded `sshd`), so the session must be
/// closed and replaced rather than reused.
fn keep_after_channel_error(e: &russh::Error) -> bool {
    !matches!(
        e,
        russh::Error::ChannelOpenFailure(russh::ChannelOpenFailure::AdministrativelyProhibited)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn administratively_prohibited_drops_kept_session_while_connect_failed_keeps_it() {
        assert!(!keep_after_channel_error(
            &russh::Error::ChannelOpenFailure(
                russh::ChannelOpenFailure::AdministrativelyProhibited
            )
        ));
        assert!(keep_after_channel_error(&russh::Error::ChannelOpenFailure(
            russh::ChannelOpenFailure::ConnectFailed
        )));
    }

    #[test]
    fn an_answer_reads_as_its_status_and_body_and_silence_is_no_surface() {
        assert_eq!(
            answer_of(b"HTTP/1.1 409 Conflict\r\ncontent-length: 3\r\n\r\nno\n"),
            Ok((409, b"no\n".to_vec()))
        );
        assert!(matches!(answer_of(b""), Err(Failure::NoSurface(_))));
        assert!(matches!(answer_of(b"junk"), Err(Failure::Protocol(_))));
    }

    #[test]
    fn two_lines_naming_one_key_are_one_pin_whatever_their_comment() {
        assert_eq!(bare("ssh-ed25519 AAAA rhtn-host"), bare("ssh-ed25519 AAAA"));
        assert_ne!(bare("ssh-ed25519 AAAA"), bare("ssh-ed25519 BBBB"));
    }
}
