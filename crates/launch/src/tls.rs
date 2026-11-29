//! **HTTPS to a hosting provider, over the operating system's own trust
//! roots** (`infra-client-requirements.md` §8.2): the [`Transport`] a
//! client on a desktop speaks to a provider with. A phone's is its
//! platform's own connection class, so this is compiled only where a
//! client asks for it (the `tls` feature), and the kernel a phone links
//! carries none of it.
//!
//! **One copy**: the command line and a desktop shell both take it from
//! here, so there is one place for it to be right.

use crate::Transport;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::sync::Arc;
use std::time::Duration;

/// How long one exchange with a provider may take.
const TIMEOUT: Duration = Duration::from_secs(30);

/// **HTTPS over the operating system's trust roots**, one request per
/// connection, HTTP/1.1 with `Connection: close` so the body ends with the
/// stream; a chunked body is reassembled.  No bundle ships with this
/// binary: a provider is reached the way any other server is, with what
/// the host trusts (`infra-client-requirements.md` §8.2).
pub struct TlsTransport {
    config: Arc<rustls::ClientConfig>,
}

impl TlsTransport {
    /// A transport over the roots this system trusts; refused where none
    /// can be read, since a provider cannot be authenticated without them.
    pub fn new() -> Result<TlsTransport, String> {
        let certs = rustls_native_certs::load_native_certs();
        if certs.certs.is_empty() {
            return Err(format!(
                "no trust roots could be read from this system ({} errors)",
                certs.errors.len()
            ));
        }
        let mut roots = rustls::RootCertStore::empty();
        roots.add_parsable_certificates(certs.certs);
        let config = rustls::ClientConfig::builder()
            .with_root_certificates(roots)
            .with_no_client_auth();
        Ok(TlsTransport {
            config: Arc::new(config),
        })
    }
}

impl Transport for TlsTransport {
    fn exchange(
        &self,
        method: &str,
        url: &str,
        headers: &[(&str, &str)],
        body: Option<&str>,
    ) -> Result<(u16, String), String> {
        let (host, port, path) = split_url(url)?;
        let server = rustls::pki_types::ServerName::try_from(host.clone())
            .map_err(|_| format!("{host} is not a host name"))?;
        let conn = rustls::ClientConnection::new(self.config.clone(), server)
            .map_err(|e| format!("tls: {e}"))?;
        let addr = format!("{host}:{port}");
        let tcp = TcpStream::connect(&addr).map_err(|e| format!("connect {addr}: {e}"))?;
        tcp.set_read_timeout(Some(TIMEOUT)).ok();
        tcp.set_write_timeout(Some(TIMEOUT)).ok();
        let mut stream = rustls::StreamOwned::new(conn, tcp);
        let body_bytes = body.unwrap_or("").as_bytes();
        let mut head = format!("{method} {path} HTTP/1.1\r\nhost: {host}\r\nconnection: close\r\n");
        for (k, v) in headers {
            head.push_str(&format!("{k}: {v}\r\n"));
        }
        head.push_str(&format!("content-length: {}\r\n\r\n", body_bytes.len()));
        stream
            .write_all(head.as_bytes())
            .and_then(|_| stream.write_all(body_bytes))
            .map_err(|e| format!("send to {host}: {e}"))?;
        let mut raw = Vec::new();
        if let Err(e) = stream.read_to_end(&mut raw) {
            // a close without close_notify is how most servers end a
            // connection: what was read stands
            if raw.is_empty() {
                return Err(format!("read from {host}: {e}"));
            }
        }
        parse_response(&raw)
    }
}

/// `https://host[:port]/path` into its three parts; `http://` is taken too,
/// for a test's server, and spoken plain.
fn split_url(url: &str) -> Result<(String, u16, String), String> {
    let (scheme, rest) = url
        .split_once("://")
        .ok_or_else(|| format!("{url} has no scheme"))?;
    let (authority, path) = match rest.find('/') {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, "/"),
    };
    let (host, port) = match authority.rsplit_once(':') {
        Some((h, p)) if p.chars().all(|c| c.is_ascii_digit()) => {
            (h.to_string(), p.parse::<u16>().map_err(|_| "a port")?)
        }
        _ => (
            authority.to_string(),
            if scheme == "http" { 80 } else { 443 },
        ),
    };
    if scheme != "https" {
        return Err(format!("{url}: a provider is spoken to over https"));
    }
    Ok((host, port, path.to_string()))
}

/// The status and the body of an HTTP/1.1 response, a chunked body
/// reassembled.
fn parse_response(raw: &[u8]) -> Result<(u16, String), String> {
    let text = String::from_utf8_lossy(raw);
    let (head, body) = text
        .split_once("\r\n\r\n")
        .ok_or("the answer had no header block")?;
    let mut lines = head.lines();
    let status_line = lines.next().unwrap_or("");
    let status: u16 = status_line
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .ok_or_else(|| format!("no status in {status_line:?}"))?;
    let chunked = lines.any(|l| {
        let l = l.to_ascii_lowercase();
        l.starts_with("transfer-encoding:") && l.contains("chunked")
    });
    let body = if chunked {
        dechunk(body)
    } else {
        body.to_string()
    };
    Ok((status, body))
}

fn dechunk(body: &str) -> String {
    let mut out = String::new();
    let mut rest = body;
    while let Some((size_line, after)) = rest.split_once("\r\n") {
        let size = usize::from_str_radix(size_line.trim().split(';').next().unwrap_or("0"), 16)
            .unwrap_or(0);
        if size == 0 {
            break;
        }
        let Some(chunk) = after.get(..size) else {
            break;
        };
        out.push_str(chunk);
        rest = after.get(size + 2..).unwrap_or("");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_chunked_answer_is_reassembled_and_a_plain_one_read_as_is() {
        let raw = b"HTTP/1.1 200 OK\r\ntransfer-encoding: chunked\r\n\r\n5\r\nhello\r\n6\r\n world\r\n0\r\n\r\n";
        assert_eq!(
            parse_response(raw).unwrap(),
            (200, "hello world".to_string())
        );
        let raw = b"HTTP/1.1 401 Unauthorized\r\ncontent-length: 2\r\n\r\n{}";
        assert_eq!(parse_response(raw).unwrap(), (401, "{}".to_string()));
    }

    #[test]
    fn a_url_splits_and_only_https_is_spoken() {
        assert_eq!(
            split_url("https://api.digitalocean.com/v2/droplets?x=1").unwrap(),
            (
                "api.digitalocean.com".to_string(),
                443,
                "/v2/droplets?x=1".to_string()
            )
        );
        assert_eq!(split_url("https://h:8443").unwrap().1, 8443);
        assert!(split_url("http://plain.example/").is_err());
    }
}
