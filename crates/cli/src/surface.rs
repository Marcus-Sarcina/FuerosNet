//! **Where a node's administration surface is, and one exchange with it**
//! [author, 2026-11-27] (`rhtn_daemon::administration`;
//! `infra-client-requirements.md` §8.2).
//!
//! The surface is a socket in the node's own state and no port. An
//! instrument run on the machine itself names the socket's path; one run
//! anywhere else names the machine, and reaches the socket through the
//! machine's ssh with the key the operator's identity derives
//! (`rhtn_reach`), as an operator's client does.

use rhtn_crypto::ssh::HostControlKey;
use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::time::Duration;

/// Where a surface is reached.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum At {
    /// A socket on this machine.
    Socket(PathBuf),
    /// A machine, whose ssh is the way to the socket on it.
    Machine(String),
}

impl std::fmt::Display for At {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            At::Socket(p) => write!(f, "{}", p.display()),
            At::Machine(m) => f.write_str(m),
        }
    }
}

/// **What `named` is**: a path, where it reads as one, and a machine
/// otherwise. A machine named with a port has it dropped, since the way
/// to it is its ssh.
pub fn at(named: &str) -> Result<At, String> {
    if named.is_empty() {
        return Err("this act names where the surface is: a socket's path, or a machine".into());
    }
    if named.starts_with('/') || named.starts_with("./") {
        return Ok(At::Socket(PathBuf::from(named)));
    }
    Ok(At::Machine(match named.parse::<std::net::SocketAddr>() {
        Ok(s) => s.ip().to_string(),
        Err(_) => named.to_string(),
    }))
}

/// **One exchange**: the status and the body. `key` is the operator's host
/// control key, which a machine is reached with and a socket on this one
/// does not need.
pub fn exchange(
    at: &At,
    key: Option<&HostControlKey>,
    method: &str,
    path: &str,
    body: &[u8],
    budget: Duration,
) -> Result<(u16, String), String> {
    match at {
        At::Socket(p) => {
            let mut s = UnixStream::connect(p).map_err(|e| format!("{}: {e}", p.display()))?;
            s.set_read_timeout(Some(budget)).ok();
            s.set_write_timeout(Some(Duration::from_secs(15))).ok();
            let head = format!(
                "{method} {path} HTTP/1.1\r\nhost: surface\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
                body.len()
            );
            s.write_all(head.as_bytes())
                .and_then(|()| s.write_all(body))
                .and_then(|()| s.flush())
                .map_err(|e| format!("write {}: {e}", p.display()))?;
            let mut out = String::new();
            s.read_to_string(&mut out)
                .map_err(|e| format!("read {}: {e}", p.display()))?;
            let status = out
                .split_whitespace()
                .nth(1)
                .and_then(|c| c.parse().ok())
                .ok_or_else(|| format!("{}: the answer has no status", p.display()))?;
            let text = match out.find("\r\n\r\n") {
                Some(i) => out[i + 4..].to_string(),
                None => String::new(),
            };
            Ok((status, text))
        }
        At::Machine(m) => {
            let key = key.ok_or(
                "a machine's surface is reached over its ssh with the operator's key: name the identity",
            )?;
            let pinned = pinned_host_key();
            let rt = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .map_err(|e| e.to_string())?;
            let ((status, out), _) = rt
                .block_on(rhtn_reach::exchange(
                    &rhtn_reach::Machine::at(m, pinned),
                    key,
                    method,
                    path,
                    None,
                    body,
                    budget,
                ))
                .map_err(|e| e.to_string())?;
            Ok((status, String::from_utf8_lossy(&out).into_owned()))
        }
    }
}

/// Optional pinned SSH host-key fingerprint (`SHA256:...`) supplied via
/// `RHTN_SSH_HOST_KEY` for operators pinning a known machine on the CLI.
fn pinned_host_key() -> Option<String> {
    std::env::var("RHTN_SSH_HOST_KEY")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

/// **What a command on `machine` printed**, over its ssh with the
/// operator's key: how an instrument reads a machine's own record of its
/// first boot (`rhtn_launch::silence::boot`).
pub fn run(
    machine: &str,
    key: &HostControlKey,
    command: &str,
    budget: Duration,
) -> Result<String, String> {
    let pinned = pinned_host_key();
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| e.to_string())?;
    rt.block_on(async {
        let session = rhtn_reach::Session::open(&rhtn_reach::Machine::at(machine, pinned), key)
            .await
            .map_err(|e| e.to_string())?;
        let ran = session.run(command, budget).await;
        session.close().await;
        ran.map(|(_, out)| String::from_utf8_lossy(&out).into_owned())
            .map_err(|e| e.to_string())
    })
}

/// **Whether a failure is a machine that is not ready yet** rather than
/// an answer: not reached, a key it has not been given yet, no node at
/// its socket, or silence. What a launch waits through.
#[must_use]
pub fn not_yet(failure: &str) -> bool {
    use rhtn_reach::Failure;
    [
        Failure::Unreachable(String::new()),
        Failure::KeyRefused,
        Failure::NoSurface(String::new()),
        Failure::TimedOut,
    ]
    .iter()
    .any(|f| {
        let said = f.to_string();
        failure.starts_with(said.trim_end_matches(": ").trim_end_matches(':'))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_is_a_socket_and_anything_else_a_machine_without_its_port() {
        assert_eq!(
            at("/var/lib/rhtn/admin.sock"),
            Ok(At::Socket("/var/lib/rhtn/admin.sock".into()))
        );
        assert_eq!(at("203.0.113.9"), Ok(At::Machine("203.0.113.9".into())));
        assert_eq!(
            at("203.0.113.9:7449"),
            Ok(At::Machine("203.0.113.9".into()))
        );
        assert!(at("").is_err());
    }

    #[test]
    fn a_machine_still_installing_is_waited_for_and_a_refusal_is_not() {
        use rhtn_reach::Failure;
        assert!(not_yet(
            &Failure::Unreachable("connection refused".into()).to_string()
        ));
        assert!(not_yet(&Failure::KeyRefused.to_string()));
        assert!(not_yet(&Failure::NoSurface("x".into()).to_string()));
        assert!(not_yet(&Failure::TimedOut.to_string()));
        assert!(!not_yet("**the proof did not check**: something answered"));
        assert!(!not_yet(
            &Failure::HostChanged {
                pinned: "a".into(),
                shown: "b".into()
            }
            .to_string()
        ));
    }
}
