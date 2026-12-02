//! **A session to a machine, end to end against an ssh server in this
//! process**: the surface's socket reached through it, the host key
//! pinned, a stranger's key refused, and a command's output read.
//!
//! The server is `russh`'s own, which is what makes this hermetic; that
//! the same client reaches OpenSSH's is shown on a launched machine and
//! not here.

use rhtn_crypto::SigningIdentity;
use rhtn_reach::{Failure, Machine, Session};
use russh::server::{self, Msg, Server as _};
use russh::{Channel, ChannelId};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

fn operator(n: u8) -> SigningIdentity {
    SigningIdentity::from_seeds(&[n; 32], &[n + 1; 32])
}

/// A directory of this test's own.
fn scratch(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("rhtn-reach-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// **A surface that answers what it was asked**, at `socket`: the request
/// line and the body, so a test reads back what crossed.
fn surface(socket: &Path) {
    let listener = tokio::net::UnixListener::bind(socket).unwrap();
    tokio::spawn(async move {
        loop {
            let Ok((mut s, _)) = listener.accept().await else {
                return;
            };
            tokio::spawn(async move {
                let mut buf = Vec::new();
                let mut chunk = [0u8; 1024];
                let (head_end, length) = loop {
                    let n = s.read(&mut chunk).await.unwrap_or(0);
                    if n == 0 {
                        return;
                    }
                    buf.extend_from_slice(&chunk[..n]);
                    if let Some(i) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                        let head = String::from_utf8_lossy(&buf[..i]).to_string();
                        let length: usize = head
                            .lines()
                            .find_map(|l| l.strip_prefix("content-length: "))
                            .and_then(|v| v.trim().parse().ok())
                            .unwrap_or(0);
                        break (i + 4, length);
                    }
                };
                while buf.len() < head_end + length {
                    let n = s.read(&mut chunk).await.unwrap_or(0);
                    if n == 0 {
                        return;
                    }
                    buf.extend_from_slice(&chunk[..n]);
                }
                let line = String::from_utf8_lossy(&buf[..head_end])
                    .lines()
                    .next()
                    .unwrap_or("")
                    .to_string();
                let body = format!(
                    "{line}|{}",
                    String::from_utf8_lossy(&buf[head_end..head_end + length])
                );
                let _ = s
                    .write_all(
                        format!(
                            "HTTP/1.1 200 OK\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                            body.len()
                        )
                        .as_bytes(),
                    )
                    .await;
            });
        }
    });
}

/// **A machine as a launch leaves one**: one key opens it, a streamlocal
/// channel reaches a socket on it, and a command prints.
#[derive(Clone)]
struct Host {
    authorized: String,
}

impl server::Server for Host {
    type Handler = Self;
    fn new_client(&mut self, _: Option<std::net::SocketAddr>) -> Self {
        self.clone()
    }
}

impl server::Handler for Host {
    type Error = russh::Error;

    async fn auth_publickey(
        &mut self,
        user: &str,
        key: server::VerifiedPublicKey<'_>,
    ) -> Result<server::Auth, Self::Error> {
        let shown = key.public_key.to_openssh().unwrap_or_default();
        let same = |a: &str, b: &str| {
            a.split_whitespace()
                .take(2)
                .eq(b.split_whitespace().take(2))
        };
        Ok(if user == "root" && same(&shown, &self.authorized) {
            server::Auth::Accept
        } else {
            server::Auth::reject()
        })
    }

    async fn channel_open_direct_streamlocal(
        &mut self,
        channel: Channel<Msg>,
        socket_path: &str,
        reply: server::ChannelOpenHandle,
        _session: &mut server::Session,
    ) -> Result<(), Self::Error> {
        match tokio::net::UnixStream::connect(socket_path).await {
            Ok(mut unix) => {
                reply.accept().await;
                tokio::spawn(async move {
                    let mut stream = channel.into_stream();
                    let _ = tokio::io::copy_bidirectional(&mut stream, &mut unix).await;
                    let _ = stream.shutdown().await;
                });
            }
            Err(_) => reply.reject(russh::ChannelOpenFailure::ConnectFailed).await,
        }
        Ok(())
    }

    async fn channel_open_session(
        &mut self,
        _channel: Channel<Msg>,
        reply: server::ChannelOpenHandle,
        _session: &mut server::Session,
    ) -> Result<(), Self::Error> {
        reply.accept().await;
        Ok(())
    }

    async fn exec_request(
        &mut self,
        channel: ChannelId,
        data: &[u8],
        session: &mut server::Session,
    ) -> Result<(), Self::Error> {
        // a machine that ends the session under its client, for the test
        // of a kept session that is gone
        if data == b"hangup" {
            session.disconnect(russh::Disconnect::ByApplication, "", "en")?;
            return Ok(());
        }
        session.channel_success(channel)?;
        session.data(
            channel,
            format!("ran: {}\n", String::from_utf8_lossy(data)).into_bytes(),
        )?;
        session.exit_status_request(channel, 3)?;
        session.eof(channel)?;
        session.close(channel)?;
        Ok(())
    }
}

/// The machine, listening: where, and the host key line it shows.
async fn machine(authorized: &str) -> (u16, String) {
    let host = russh::keys::decode_secret_key(
        &rhtn_crypto::ssh::HostControlKey::from_seed_named(&[9u8; 32], "rhtn-host").private_key,
        None,
    )
    .unwrap();
    let line = host.public_key().to_openssh().unwrap();
    let config = Arc::new(server::Config {
        auth_rejection_time: Duration::from_millis(10),
        auth_rejection_time_initial: Some(Duration::ZERO),
        keys: vec![host],
        ..Default::default()
    });
    let socket = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = socket.local_addr().unwrap().port();
    let mut h = Host {
        authorized: authorized.to_string(),
    };
    tokio::spawn(async move {
        let _ = h.run_on_socket(config, &socket).await;
    });
    (port, line)
}

fn at(port: u16, pinned: Option<String>) -> Machine {
    Machine {
        host: "127.0.0.1".into(),
        port,
        pinned,
    }
}

// functional: OPS-035
#[tokio::test(flavor = "multi_thread")]
async fn the_surface_is_reached_through_the_session_and_the_host_key_is_reported_and_pinned() {
    let dir = scratch("reached");
    let socket = dir.join("admin.sock");
    surface(&socket);
    let key = operator(1).host_control_key();
    let (port, line) = machine(&key.public_line).await;

    // first contact: nothing pinned, and the key shown is what comes back
    let session = Session::open(&at(port, None), &key).await.expect("opens");
    assert_eq!(
        session
            .host_key
            .split_whitespace()
            .take(2)
            .collect::<Vec<_>>(),
        line.split_whitespace().take(2).collect::<Vec<_>>()
    );
    let (status, body) = session
        .exchange(
            socket.to_str().unwrap(),
            "POST",
            "/node/act/install?x=1",
            Some("application/x-www-form-urlencoded"),
            b"a=b",
            Duration::from_secs(10),
        )
        .await
        .expect("answered");
    assert_eq!(status, 200);
    assert_eq!(
        String::from_utf8_lossy(&body),
        "POST /node/act/install?x=1 HTTP/1.1|a=b"
    );
    // and a second exchange on the same session
    let (status, body) = session
        .exchange(
            socket.to_str().unwrap(),
            "GET",
            "/node/acts",
            None,
            b"",
            Duration::from_secs(10),
        )
        .await
        .expect("answered again");
    assert_eq!((status, &body[..]), (200, &b"GET /node/acts HTTP/1.1|"[..]));
    let pinned = session.host_key.clone();
    session.close().await;

    // the pin held, the same machine opens; a machine showing another
    // key at that address does not
    Session::open(&at(port, Some(pinned.clone())), &key)
        .await
        .expect("the pinned machine")
        .close()
        .await;
    let other = rhtn_crypto::ssh::public_line_bare(
        &rhtn_crypto::ssh::HostControlKey::from_seed_named(&[8u8; 32], "x").public_bytes,
    );
    assert!(matches!(
        Session::open(&at(port, Some(other)), &key).await,
        Err(Failure::HostChanged { .. })
    ));
    let _ = std::fs::remove_dir_all(&dir);
}

// functional: OPS-035
#[tokio::test(flavor = "multi_thread")]
async fn a_key_the_machine_was_not_launched_with_is_refused_and_a_closed_port_is_unreachable() {
    let key = operator(1).host_control_key();
    let (port, _) = machine(&key.public_line).await;
    assert!(matches!(
        Session::open(&at(port, None), &operator(5).host_control_key()).await,
        Err(Failure::KeyRefused)
    ));
    // the runner's key is a different key of the same identity, and opens
    // nothing here either
    assert!(matches!(
        Session::open(&at(port, None), &operator(1).host_runner_key()).await,
        Err(Failure::KeyRefused)
    ));
    let closed = {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        l.local_addr().unwrap().port()
    };
    assert!(matches!(
        Session::open(&at(closed, None), &key).await,
        Err(Failure::Unreachable(_))
    ));
}

// functional: OPS-035
#[tokio::test(flavor = "multi_thread")]
async fn a_machine_whose_node_is_not_up_says_so_and_a_command_is_read() {
    let dir = scratch("down");
    let key = operator(1).host_control_key();
    let (port, _) = machine(&key.public_line).await;
    let session = Session::open(&at(port, None), &key).await.expect("opens");
    // nothing listens at the socket: the machine is up and its node is not
    let nowhere = dir.join("admin.sock");
    assert!(matches!(
        session
            .exchange(
                nowhere.to_str().unwrap(),
                "GET",
                "/node/acts",
                None,
                b"",
                Duration::from_secs(10)
            )
            .await,
        Err(Failure::NoSurface(_))
    ));
    // and the same session reads why, from a command
    let (status, out) = session
        .run("cloud-init status", Duration::from_secs(10))
        .await
        .expect("ran");
    assert_eq!(status, Some(3));
    assert_eq!(String::from_utf8_lossy(&out), "ran: cloud-init status\n");
    session.close().await;
    let _ = std::fs::remove_dir_all(&dir);
}

/// A machine that counts the sessions opened to it.
async fn counted(authorized: &str) -> (u16, Arc<std::sync::atomic::AtomicUsize>) {
    let host = russh::keys::decode_secret_key(
        &rhtn_crypto::ssh::HostControlKey::from_seed_named(&[9u8; 32], "rhtn-host").private_key,
        None,
    )
    .unwrap();
    let config = Arc::new(server::Config {
        auth_rejection_time: Duration::from_millis(10),
        auth_rejection_time_initial: Some(Duration::ZERO),
        keys: vec![host],
        ..Default::default()
    });
    let socket = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = socket.local_addr().unwrap().port();
    let opened = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let mut h = Counted {
        host: Host {
            authorized: authorized.to_string(),
        },
        opened: opened.clone(),
    };
    tokio::spawn(async move {
        let _ = h.run_on_socket(config, &socket).await;
    });
    (port, opened)
}

/// [`Host`], counting each client that connects.
struct Counted {
    host: Host,
    opened: Arc<std::sync::atomic::AtomicUsize>,
}

impl server::Server for Counted {
    type Handler = Host;
    fn new_client(&mut self, _: Option<std::net::SocketAddr>) -> Host {
        self.opened
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        self.host.clone()
    }
}

// functional: OPS-035
/// **A session is kept for the exchange that follows it** [bench,
/// 2026-11-28]: a run of exchanges and a command open one session between
/// them; a session the machine ended is replaced and the request still
/// answered; a surface that is not there is said on the session held; a
/// machine pinned by another key than the kept session showed is not
/// reached over it; and forgetting closes what is kept.
#[tokio::test(flavor = "multi_thread")]
async fn a_session_is_kept_for_the_next_exchange_and_replaced_where_it_ended() {
    use rhtn_reach::Sessions;
    use std::sync::atomic::Ordering::SeqCst;
    let dir = scratch("kept");
    let socket = dir.join("admin.sock");
    surface(&socket);
    let sock = socket.to_str().unwrap();
    let key = operator(1).host_control_key();
    let (port, opened) = counted(&key.public_line).await;
    let sessions = Sessions::new();
    let budget = Duration::from_secs(10);

    // twelve exchanges and a command, one session
    let mut shown = String::new();
    for n in 0..12 {
        let ((status, body), host_key) = sessions
            .exchange(
                &at(port, None),
                &key,
                sock,
                "PUT",
                &format!("/node/run?n={n}"),
                Some("application/octet-stream"),
                b"abc",
                budget,
            )
            .await
            .expect("answered");
        assert_eq!(status, 200);
        assert!(
            String::from_utf8_lossy(&body).contains(&format!("PUT /node/run?n={n}")),
            "each request crossed as itself"
        );
        shown = host_key;
    }
    let ((status, out), _) = sessions
        .run(
            &at(port, None),
            &key,
            "cat /var/lib/rhtn-boot/status",
            budget,
        )
        .await
        .expect("ran");
    assert_eq!(status, Some(3));
    assert_eq!(
        String::from_utf8_lossy(&out),
        "ran: cat /var/lib/rhtn-boot/status\n"
    );
    assert_eq!(opened.load(SeqCst), 1, "one session carried all of it");
    assert_eq!(sessions.kept(), 1);

    // a surface that is not there is said over the session held
    let nowhere = dir.join("none.sock");
    assert!(matches!(
        sessions
            .exchange(
                &at(port, None),
                &key,
                nowhere.to_str().unwrap(),
                "GET",
                "/node/acts",
                None,
                b"",
                budget
            )
            .await,
        Err(Failure::NoSurface(_))
    ));
    assert_eq!(
        opened.load(SeqCst),
        1,
        "and no session was opened to hear it"
    );
    assert_eq!(sessions.kept(), 1, "the session is good and is kept");

    // pinned by the key it showed, the kept session serves; pinned by
    // another, it does not, and the machine is refused
    sessions
        .exchange(
            &at(port, Some(shown.clone())),
            &key,
            sock,
            "GET",
            "/node/acts",
            None,
            b"",
            budget,
        )
        .await
        .expect("the pin is the key the session showed");
    assert_eq!(opened.load(SeqCst), 1);
    let other = "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIJmT3Cm0Yx0bP0kXv3tq0fXcS9rQ0iWm8f8l0qv1c2d3";
    assert!(matches!(
        sessions
            .exchange(
                &at(port, Some(other.to_string())),
                &key,
                sock,
                "GET",
                "/node/acts",
                None,
                b"",
                budget
            )
            .await,
        Err(Failure::HostChanged { .. })
    ));
    assert_eq!(
        sessions.kept(),
        0,
        "a session shown under another key is not kept"
    );

    // a session the machine ended is replaced, and the request answered
    sessions
        .exchange(&at(port, None), &key, sock, "GET", "/a", None, b"", budget)
        .await
        .expect("answered");
    let before = opened.load(SeqCst);
    let _ = sessions.run(&at(port, None), &key, "hangup", budget).await;
    tokio::time::sleep(Duration::from_millis(200)).await;
    let ((status, _), _) = sessions
        .exchange(&at(port, None), &key, sock, "GET", "/b", None, b"", budget)
        .await
        .expect("answered over a session opened for it");
    assert_eq!(status, 200);
    assert_eq!(
        opened.load(SeqCst),
        before + 1,
        "one session more, and no second asking"
    );

    // and forgetting one host closes only sessions for that host
    assert_eq!(sessions.kept(), 1);
    sessions.forget_host("192.0.2.1").await;
    assert_eq!(
        sessions.kept(),
        1,
        "forgetting another host leaves this session open"
    );
    sessions.forget_host("127.0.0.1").await;
    assert_eq!(
        sessions.kept(),
        0,
        "forgetting the machine's host closes its kept session"
    );

    // and forgetting all closes what is kept
    sessions
        .exchange(&at(port, None), &key, sock, "GET", "/c", None, b"", budget)
        .await
        .expect("reopens after forget_host");
    assert_eq!(sessions.kept(), 1);
    sessions.forget().await;
    assert_eq!(sessions.kept(), 0);

    // a fresh session that has never opened a streamlocal channel is NOT kept
    // when its first streamlocal open fails (so a pre-cloud-init sshd-session
    // refusing forwards with ConnectFailed is replaced on the next poll)
    let before_missing = opened.load(SeqCst);
    assert!(matches!(
        sessions
            .exchange(
                &at(port, None),
                &key,
                nowhere.to_str().unwrap(),
                "GET",
                "/node/acts",
                None,
                b"",
                budget
            )
            .await,
        Err(Failure::NoSurface(_))
    ));
    assert_eq!(opened.load(SeqCst), before_missing + 1);
    assert_eq!(
        sessions.kept(),
        0,
        "an unverified session failing streamlocal must not be kept"
    );

    // Conversely, once a session has proved streamlocal forwarding works
    // (`forward_ok == true`), a subsequent ConnectFailed (missing socket)
    // retains the verified session so the next call reuses it without a new dial.
    sessions
        .exchange(&at(port, None), &key, sock, "GET", "/ok", None, b"", budget)
        .await
        .expect("proves streamlocal forwarding works");
    assert_eq!(sessions.kept(), 1);
    let before_verified_miss = opened.load(SeqCst);
    assert!(matches!(
        sessions
            .exchange(
                &at(port, None),
                &key,
                nowhere.to_str().unwrap(),
                "GET",
                "/node/acts",
                None,
                b"",
                budget
            )
            .await,
        Err(Failure::NoSurface(_))
    ));
    assert_eq!(
        opened.load(SeqCst),
        before_verified_miss,
        "verified session handled the missing-socket check without reopening"
    );
    assert_eq!(
        sessions.kept(),
        1,
        "a verified session failing with ConnectFailed is kept for reuse"
    );

    let _ = std::fs::remove_dir_all(&dir);
}
