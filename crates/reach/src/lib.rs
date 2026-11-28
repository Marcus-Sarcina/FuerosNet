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
//! **The key is used here and kept nowhere**: it is derived by the caller
//! for the call, parsed for the session's one authentication, and dropped.

use russh::client;
use russh::keys::PrivateKeyWithHashAlg;
use std::sync::{Arc, Mutex};
use std::time::Duration;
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
            }),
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
            let channel = self
                .handle
                .channel_open_direct_streamlocal(socket)
                .await
                .map_err(|e| Failure::NoSurface(e.to_string()))?;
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
        };
        tokio::time::timeout(budget, exchanged)
            .await
            .unwrap_or(Err(Failure::TimedOut))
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
            let mut channel = self
                .handle
                .channel_open_session()
                .await
                .map_err(|e| Failure::Protocol(e.to_string()))?;
            channel
                .exec(true, command)
                .await
                .map_err(|e| Failure::Protocol(e.to_string()))?;
            let mut out = Vec::new();
            let mut status = None;
            while let Some(msg) = channel.wait().await {
                match msg {
                    russh::ChannelMsg::Data { data } => out.extend_from_slice(&data),
                    russh::ChannelMsg::ExtendedData { data, .. } => out.extend_from_slice(&data),
                    russh::ChannelMsg::ExitStatus { exit_status } => status = Some(exit_status),
                    _ => {}
                }
                out.truncate(MAX_ANSWER);
            }
            Ok((status, out))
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

#[cfg(test)]
mod tests {
    use super::*;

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
