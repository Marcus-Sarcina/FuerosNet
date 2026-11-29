//! **Packages on a socket of their own, standing in this process**: what a
//! node relays to, as small as each claim needs.
//!
//! A hosted package is software its operator chose to run [author,
//! 2026-11-29], in a container on a socket of its own
//! (`infra-client-requirements.md` §9.2), so a test's package is an HTTP
//! server on the loopback and nothing a node admits or compiles. They
//! live here because more than one harness wants them.

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener};

/// What a standing package answers a request with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answer {
    /// A response of its own whose body is the request it was handed, so
    /// a test reads what crossed to it.
    Request,
    /// The request handed straight back: bytes that are no response.
    NoResponse,
}

/// **Stand a package up on a loopback port of its own**, serving until
/// the process ends: where it listens.
#[must_use]
pub fn standing(answer: Answer) -> SocketAddr {
    let l = TcpListener::bind("127.0.0.1:0").expect("a port of its own");
    let addr = l.local_addr().expect("its address");
    std::thread::spawn(move || {
        for c in l.incoming() {
            let Ok(mut c) = c else { continue };
            let Some(request) = request_from(&mut c) else {
                continue;
            };
            let out = match answer {
                Answer::Request => {
                    let mut out = format!(
                        "HTTP/1.1 200 OK\r\ncontent-type: text/plain\r\ncontent-length: {}\r\n\
                         connection: close\r\n\r\n",
                        request.len()
                    )
                    .into_bytes();
                    out.extend_from_slice(&request);
                    out
                }
                Answer::NoResponse => request,
            };
            let _ = c.write_all(&out);
        }
    });
    addr
}

/// One HTTP/1.1 request read whole: its head, and the body its
/// `content-length` names.
fn request_from(c: &mut impl Read) -> Option<Vec<u8>> {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 4096];
    let head = loop {
        let n = c.read(&mut chunk).ok()?;
        if n == 0 {
            return None;
        }
        buf.extend_from_slice(&chunk[..n]);
        if let Some(i) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break i + 4;
        }
    };
    let length: usize = String::from_utf8_lossy(&buf[..head])
        .lines()
        .find_map(|l| {
            let (k, v) = l.split_once(':')?;
            k.eq_ignore_ascii_case("content-length")
                .then(|| v.trim().parse().ok())?
        })
        .unwrap_or(0);
    while buf.len() < head + length {
        let n = c.read(&mut chunk).ok()?;
        if n == 0 {
            break;
        }
        buf.extend_from_slice(&chunk[..n]);
    }
    Some(buf)
}
