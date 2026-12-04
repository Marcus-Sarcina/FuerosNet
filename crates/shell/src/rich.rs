//! **Rich message & board content**: Fueros-internal resource links
//! (`fueros://resource?v=1&...`), sender-attached link previews, custom
//! emoji/sticker shortcodes, reactions, and direct P2P file-transfer cards.
//!
//! All structured payloads encode inside a backward-compatible UTF-8 envelope
//! (`\u{001E}fn1:<json>`) so plain UTF-8 messages stay byte-for-byte identical
//! and both 3B direct messages and 3C board posts carry rich metadata without
//! breaking legacy readers or node forwarding rules.

/// Prefix distinguishing a structured rich body from plain UTF-8 prose.
pub const ENVELOPE_PREFIX: &str = "\u{001E}fn1:";

/// Maximum UTF-8 bytes for a link or file label/title.
pub const MAX_LABEL_BYTES: usize = 128;

/// Maximum UTF-8 bytes for a sender-attached link preview description.
pub const MAX_DESCRIPTION_BYTES: usize = 256;

/// Maximum UTF-8 bytes for a MIME type string.
pub const MAX_MIME_BYTES: usize = 64;

/// Maximum base64 characters for an inline WebP preview thumbnail (~12 KiB raw).
pub const MAX_THUMB_B64_BYTES: usize = 16_384;

/// A validated `fueros://resource?v=1&...` internal link referencing an asset
/// hosted inside a FuerosNet resource application.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct ResourceLink {
    /// 64-hex keyhash of the hosting infrastructure node.
    pub node: String,
    /// 64-hex keyhash of the resource application.
    pub resource: String,
    /// Rooted HTTP path inside the resource (always begins with `/`, no `..`).
    pub path: String,
    /// Optional 64-hex subnet txid hint for multi-identity clients.
    pub subnet: Option<String>,
    /// Optional untrusted display label hint (at most 128 bytes).
    pub label: Option<String>,
    /// Optional untrusted media type hint (e.g. `image/webp`, `image/jpeg`).
    pub mime: Option<String>,
}

/// Sender-attached OpenGraph preview metadata embedded at compose time so
/// recipients never contact external URLs to render previews.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct LinkPreview {
    /// Target `https://` or `http://` URL.
    pub url: String,
    /// Page title (at most 128 bytes).
    pub title: String,
    /// Short description snippet (at most 256 bytes).
    pub description: String,
    /// Optional base64-encoded small WebP thumbnail (DMs only; omitted on boards).
    pub thumb_b64: Option<String>,
}

/// Metadata card for a direct peer-to-peer file transfer offered by the sender.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct FileOffer {
    /// Random 32-hex transfer identifier scoped to this sender/peer pair.
    pub id: String,
    /// Display filename / title (at most 128 bytes).
    pub name: String,
    /// Exact byte size of the offered file.
    pub size: u64,
    /// Format / MIME type (e.g. `image/jpeg`, `application/pdf`).
    pub mime: String,
    /// 64-hex SHA-256 digest of the offered file for receiver verification.
    pub sha256: String,
}

/// Reaction toggle referencing a target DM message or board post.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct Reaction {
    /// Target identifier (message content hash / id, or board post txid hex).
    pub target: String,
    /// Unicode emoji or custom shortcode (`:name:` or `:name@<64-hex-node>:`).
    pub emoji: String,
    /// `true` adds the reaction, `false` withdraws it.
    pub on: bool,
}

/// Standalone node-hosted custom sticker (small WebP).
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct Sticker {
    /// 64-hex keyhash of the node hosting this sticker (or empty for local serving node).
    pub node: String,
    /// Validated shortcode (`[a-z0-9_-]{2..32}`).
    pub name: String,
}

/// Decoded structured content of a chat message or board post.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct RichBody {
    /// Plain UTF-8 message or post prose (may include URLs, `fueros://resource`, `:shortcode:`).
    pub text: String,
    /// Optional sender-attached external link preview.
    pub preview: Option<LinkPreview>,
    /// Optional direct P2P file-transfer offer card.
    pub file_offer: Option<FileOffer>,
    /// Optional reaction toggle (aggregated onto target bubble rather than shown as prose).
    pub react: Option<Reaction>,
    /// Optional standalone node-hosted WebP sticker.
    pub sticker: Option<Sticker>,
}

fn is_hex(s: &str, len: usize) -> bool {
    s.len() == len && s.bytes().all(|b| b.is_ascii_hexdigit())
}

fn percent_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' | b'/' => {
                out.push(b as char);
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

fn percent_decode(s: &str) -> Option<String> {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            if i + 2 >= bytes.len() {
                return None;
            }
            let hi = (bytes[i + 1] as char).to_digit(16)? as u8;
            let lo = (bytes[i + 2] as char).to_digit(16)? as u8;
            out.push((hi << 4) | lo);
            i += 3;
        } else if bytes[i] == b'+' {
            out.push(b' ');
            i += 1;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

fn clean_rooted_path(p: &str) -> Option<String> {
    if !p.starts_with('/') || p.len() > 1024 {
        return None;
    }
    if p.bytes().any(|b| b < 0x20 || b == 0x7F) {
        return None;
    }
    if p.split('/').any(|seg| seg == "..") {
        return None;
    }
    Some(p.to_string())
}

fn clamp_utf8(s: &str, max_bytes: usize) -> String {
    if s.len() <= max_bytes {
        return s.to_string();
    }
    let mut end = max_bytes;
    while end > 0 && !s.is_char_boundary(end) {
        end -= 1;
    }
    s[..end].to_string()
}

/// Validate a custom emoji/sticker shortcode: 2 to 32 lowercase ASCII
/// letters, digits, underscores, or hyphens.
#[cfg_attr(feature = "ffi", uniffi::export(name = "rich_valid_shortcode"))]
pub fn is_valid_shortcode(name: String) -> bool {
    let b = name.as_bytes();
    (2..=32).contains(&b.len())
        && b.iter()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == b'_' || *c == b'-')
}

/// Whether `mime` is a safe static image format eligible for inline board/chat display.
#[cfg_attr(feature = "ffi", uniffi::export(name = "rich_is_inline_image"))]
pub fn is_inline_image_mime(mime: Option<String>) -> bool {
    matches!(
        mime.as_deref()
            .map(|m| m
                .split(';')
                .next()
                .unwrap_or("")
                .trim()
                .to_ascii_lowercase())
            .as_deref(),
        Some("image/png" | "image/jpeg" | "image/webp")
    )
}

/// Format a byte count into a concise human-readable file size label.
#[cfg_attr(feature = "ffi", uniffi::export(name = "rich_format_size"))]
pub fn format_file_size(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = 1024.0 * 1024.0;
    const GB: f64 = 1024.0 * 1024.0 * 1024.0;
    let b = bytes as f64;
    if bytes < 1024 {
        format!("{bytes} B")
    } else if b < MB {
        format!("{:.1} KB", b / KB)
    } else if b < GB {
        format!("{:.1} MB", b / MB)
    } else {
        format!("{:.2} GB", b / GB)
    }
}

/// Parse a `fueros://resource?v=1&...` URI into a validated [`ResourceLink`].
#[cfg_attr(feature = "ffi", uniffi::export(name = "rich_parse_resource_link"))]
pub fn parse_resource_link(uri: String) -> Option<ResourceLink> {
    let trimmed = uri.trim();
    let rest = trimmed
        .strip_prefix("fueros://resource?")
        .or_else(|| trimmed.strip_prefix("FUEROS://RESOURCE?"))?;
    let mut version: Option<String> = None;
    let mut node: Option<String> = None;
    let mut resource: Option<String> = None;
    let mut path: Option<String> = None;
    let mut subnet: Option<String> = None;
    let mut label: Option<String> = None;
    let mut mime: Option<String> = None;

    for pair in rest.split('&') {
        if pair.is_empty() {
            continue;
        }
        let (k, v) = pair.split_once('=')?;
        let decoded = percent_decode(v)?;
        match k {
            "v" => version = Some(decoded),
            "node" => node = Some(decoded.to_ascii_lowercase()),
            "resource" => resource = Some(decoded.to_ascii_lowercase()),
            "path" => path = Some(decoded),
            "subnet" => subnet = Some(decoded.to_ascii_lowercase()),
            "label" => {
                let t = decoded.trim();
                if !t.is_empty() {
                    label = Some(clamp_utf8(t, MAX_LABEL_BYTES));
                }
            }
            "mime" => {
                let t = decoded.trim();
                if !t.is_empty() {
                    mime = Some(clamp_utf8(t, MAX_MIME_BYTES));
                }
            }
            _ => {}
        }
    }

    if version.as_deref() != Some("1") {
        return None;
    }
    let node = node.filter(|n| is_hex(n, 64))?;
    let resource = resource.filter(|r| is_hex(r, 64))?;
    let path = clean_rooted_path(&path.unwrap_or_else(|| "/".to_string()))?;
    if let Some(ref s) = subnet
        && !is_hex(s, 64)
    {
        return None;
    }
    Some(ResourceLink {
        node,
        resource,
        path,
        subnet,
        label,
        mime,
    })
}

/// Build a canonical `fueros://resource?v=1&...` URI from a [`ResourceLink`].
#[cfg_attr(feature = "ffi", uniffi::export(name = "rich_build_resource_link"))]
pub fn build_resource_link(link: ResourceLink) -> Option<String> {
    let node = link.node.trim().to_ascii_lowercase();
    let resource = link.resource.trim().to_ascii_lowercase();
    if !is_hex(&node, 64) || !is_hex(&resource, 64) {
        return None;
    }
    let path = clean_rooted_path(link.path.trim())?;
    let mut out = format!(
        "fueros://resource?v=1&node={node}&resource={resource}&path={}",
        percent_encode(&path)
    );
    if let Some(s) = link.subnet {
        let s = s.trim().to_ascii_lowercase();
        if !is_hex(&s, 64) {
            return None;
        }
        out.push_str("&subnet=");
        out.push_str(&s);
    }
    if let Some(l) = link.label {
        let l = clamp_utf8(l.trim(), MAX_LABEL_BYTES);
        if !l.is_empty() {
            out.push_str("&label=");
            out.push_str(&percent_encode(&l));
        }
    }
    if let Some(m) = link.mime {
        let m = clamp_utf8(m.trim(), MAX_MIME_BYTES);
        if !m.is_empty() {
            out.push_str("&mime=");
            out.push_str(&percent_encode(&m));
        }
    }
    Some(out)
}

fn trim_url_token(tok: &str) -> &str {
    tok.trim_end_matches(['.', ',', ';', ')', ']', '}', '!', '?', '"'])
}

/// Extract all valid `fueros://resource?v=1&...` links found inside prose text.
#[cfg_attr(feature = "ffi", uniffi::export(name = "rich_extract_resource_links"))]
pub fn extract_resource_links(text: String) -> Vec<ResourceLink> {
    let mut out = Vec::new();
    for tok in text.split_whitespace() {
        let clean = trim_url_token(tok);
        if clean.len() >= 18
            && clean[..18].eq_ignore_ascii_case("fueros://resource?")
            && let Some(link) = parse_resource_link(clean.to_string())
        {
            out.push(link);
        }
    }
    out
}

/// Extract external `https://` / `http://` URLs found inside prose text.
#[cfg_attr(feature = "ffi", uniffi::export(name = "rich_extract_web_urls"))]
pub fn extract_web_urls(text: String) -> Vec<String> {
    let mut out = Vec::new();
    for tok in text.split_whitespace() {
        let clean = trim_url_token(tok);
        let low = clean.to_ascii_lowercase();
        if (low.starts_with("https://") || low.starts_with("http://")) && clean.len() > 10 {
            out.push(clean.to_string());
        }
    }
    out
}

/// Extract custom emoji shortcode references (`:name:` or `:name@<64-hex>:`)
/// found in prose text, returning each matched token without the surrounding colons.
#[cfg_attr(feature = "ffi", uniffi::export(name = "rich_extract_shortcodes"))]
pub fn extract_emoji_shortcodes(text: String) -> Vec<String> {
    let mut out = Vec::new();
    let bytes = text.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b':' {
            let start = i + 1;
            if let Some(rel_end) = bytes[start..].iter().position(|&b| b == b':') {
                let end = start + rel_end;
                if let Ok(token) = std::str::from_utf8(&bytes[start..end]) {
                    let valid = match token.split_once('@') {
                        Some((name, node)) => {
                            is_valid_shortcode(name.to_string()) && is_hex(node, 64)
                        }
                        None => is_valid_shortcode(token.to_string()),
                    };
                    if valid {
                        out.push(token.to_string());
                        i = end + 1;
                        continue;
                    }
                }
            }
        }
        i += 1;
    }
    out
}

/// Encode a [`RichBody`] into wire-ready UTF-8 text. Plain text with no rich
/// attachments passes through unchanged for full backward compatibility.
#[cfg_attr(feature = "ffi", uniffi::export(name = "rich_encode_body"))]
pub fn encode_rich_body(body: RichBody) -> String {
    if body.preview.is_none()
        && body.file_offer.is_none()
        && body.react.is_none()
        && body.sticker.is_none()
        && !body.text.starts_with(ENVELOPE_PREFIX)
    {
        return body.text;
    }
    let mut map = serde_json::Map::new();
    if !body.text.is_empty() {
        map.insert("t".into(), serde_json::Value::String(body.text));
    }
    if let Some(p) = body.preview {
        let mut pm = serde_json::Map::new();
        pm.insert("u".into(), serde_json::Value::String(p.url));
        pm.insert(
            "t".into(),
            serde_json::Value::String(clamp_utf8(&p.title, MAX_LABEL_BYTES)),
        );
        if !p.description.is_empty() {
            pm.insert(
                "d".into(),
                serde_json::Value::String(clamp_utf8(&p.description, MAX_DESCRIPTION_BYTES)),
            );
        }
        if let Some(th) = p.thumb_b64
            && !th.is_empty()
            && th.len() <= MAX_THUMB_B64_BYTES
        {
            pm.insert("th".into(), serde_json::Value::String(th));
        }
        map.insert("p".into(), serde_json::Value::Object(pm));
    }
    if let Some(f) = body.file_offer {
        let mut fm = serde_json::Map::new();
        fm.insert("id".into(), serde_json::Value::String(f.id));
        fm.insert(
            "n".into(),
            serde_json::Value::String(clamp_utf8(&f.name, MAX_LABEL_BYTES)),
        );
        fm.insert("s".into(), serde_json::Value::Number(f.size.into()));
        fm.insert(
            "m".into(),
            serde_json::Value::String(clamp_utf8(&f.mime, MAX_MIME_BYTES)),
        );
        fm.insert("h".into(), serde_json::Value::String(f.sha256));
        map.insert("f".into(), serde_json::Value::Object(fm));
    }
    if let Some(r) = body.react {
        let mut rm = serde_json::Map::new();
        rm.insert("to".into(), serde_json::Value::String(r.target));
        rm.insert("e".into(), serde_json::Value::String(r.emoji));
        rm.insert("on".into(), serde_json::Value::Bool(r.on));
        map.insert("r".into(), serde_json::Value::Object(rm));
    }
    if let Some(st) = body.sticker {
        let mut sm = serde_json::Map::new();
        if !st.node.is_empty() {
            sm.insert("node".into(), serde_json::Value::String(st.node));
        }
        sm.insert("name".into(), serde_json::Value::String(st.name));
        map.insert("st".into(), serde_json::Value::Object(sm));
    }
    format!("{ENVELOPE_PREFIX}{}", serde_json::Value::Object(map))
}

/// Decode a raw UTF-8 message or board post into a [`RichBody`]. Plain text
/// without the sentinel prefix decodes directly as prose.
#[cfg_attr(feature = "ffi", uniffi::export(name = "rich_decode_body"))]
pub fn decode_rich_body(raw: String) -> RichBody {
    let Some(json_str) = raw.strip_prefix(ENVELOPE_PREFIX) else {
        return RichBody {
            text: raw,
            ..RichBody::default()
        };
    };
    let Ok(serde_json::Value::Object(map)) = serde_json::from_str::<serde_json::Value>(json_str)
    else {
        return RichBody {
            text: raw,
            ..RichBody::default()
        };
    };
    let text = map
        .get("t")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let preview = map.get("p").and_then(|v| v.as_object()).and_then(|pm| {
        let url = pm.get("u")?.as_str()?.to_string();
        let low = url.to_ascii_lowercase();
        if !low.starts_with("https://") && !low.starts_with("http://") {
            return None;
        }
        let title = clamp_utf8(
            pm.get("t").and_then(|v| v.as_str()).unwrap_or(""),
            MAX_LABEL_BYTES,
        );
        let description = clamp_utf8(
            pm.get("d").and_then(|v| v.as_str()).unwrap_or(""),
            MAX_DESCRIPTION_BYTES,
        );
        let thumb_b64 = pm
            .get("th")
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty() && s.len() <= MAX_THUMB_B64_BYTES)
            .map(str::to_owned);
        Some(LinkPreview {
            url,
            title,
            description,
            thumb_b64,
        })
    });
    let file_offer = map.get("f").and_then(|v| v.as_object()).and_then(|fm| {
        let id = fm.get("id")?.as_str()?.to_string();
        let name = clamp_utf8(fm.get("n")?.as_str()?, MAX_LABEL_BYTES);
        let size = fm.get("s")?.as_u64()?;
        let mime = clamp_utf8(
            fm.get("m")
                .and_then(|v| v.as_str())
                .unwrap_or("application/octet-stream"),
            MAX_MIME_BYTES,
        );
        let sha256 = fm.get("h")?.as_str()?.to_ascii_lowercase();
        if id.is_empty() || id.len() > 64 || !is_hex(&sha256, 64) {
            return None;
        }
        Some(FileOffer {
            id,
            name,
            size,
            mime,
            sha256,
        })
    });
    let react = map.get("r").and_then(|v| v.as_object()).and_then(|rm| {
        let target = rm.get("to")?.as_str()?.to_string();
        let emoji = rm.get("e")?.as_str()?.to_string();
        let on = rm.get("on").and_then(|v| v.as_bool()).unwrap_or(true);
        if target.is_empty() || emoji.is_empty() || emoji.len() > 128 {
            return None;
        }
        Some(Reaction { target, emoji, on })
    });
    let sticker = map.get("st").and_then(|v| v.as_object()).and_then(|sm| {
        let node = sm
            .get("node")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        let name = sm.get("name")?.as_str()?.to_string();
        if !node.is_empty() && !is_hex(&node, 64) {
            return None;
        }
        if !is_valid_shortcode(name.clone()) {
            return None;
        }
        Some(Sticker { node, name })
    });
    RichBody {
        text,
        preview,
        file_offer,
        react,
        sticker,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resource_link_round_trips_and_rejects_traversal() {
        let node = "aa".repeat(32);
        let res = "bb".repeat(32);
        let sub = "cc".repeat(32);
        let link = ResourceLink {
            node: node.clone(),
            resource: res.clone(),
            path: "/gallery/photo 1.webp".into(),
            subnet: Some(sub.clone()),
            label: Some("Summer photo".into()),
            mime: Some("image/webp".into()),
        };
        let uri = build_resource_link(link.clone()).expect("builds");
        assert!(uri.starts_with("fueros://resource?v=1&node="));
        assert_eq!(parse_resource_link(uri.clone()), Some(link));
        assert_eq!(
            extract_resource_links(format!("Check this out: {uri}.")),
            vec![parse_resource_link(uri).unwrap()]
        );
        // path traversal refused
        assert_eq!(
            parse_resource_link(format!(
                "fueros://resource?v=1&node={node}&resource={res}&path=/../secret"
            )),
            None
        );
        // wrong version refused
        assert_eq!(
            parse_resource_link(format!(
                "fueros://resource?v=2&node={node}&resource={res}&path=/ok"
            )),
            None
        );
    }

    #[test]
    fn rich_body_keeps_plain_text_unchanged_and_round_trips_attachments() {
        assert_eq!(
            encode_rich_body(RichBody {
                text: "hello world 👋".into(),
                ..Default::default()
            }),
            "hello world 👋"
        );
        assert_eq!(
            decode_rich_body("hello world 👋".into()).text,
            "hello world 👋"
        );

        let sha = "12".repeat(32);
        let rich = RichBody {
            text: "See attached".into(),
            preview: Some(LinkPreview {
                url: "https://example.org/post".into(),
                title: "Example".into(),
                description: "A description".into(),
                thumb_b64: Some("UklGRg==".into()),
            }),
            file_offer: Some(FileOffer {
                id: "abcd1234".into(),
                name: "report.pdf".into(),
                size: 42_000,
                mime: "application/pdf".into(),
                sha256: sha,
            }),
            react: None,
            sticker: None,
        };
        let encoded = encode_rich_body(rich.clone());
        assert!(encoded.starts_with(ENVELOPE_PREFIX));
        assert_eq!(decode_rich_body(encoded), rich);
    }

    #[test]
    fn extracts_web_urls_and_custom_emoji_shortcodes() {
        let node = "ab".repeat(32);
        let text = format!("Look at https://example.org/a?x=1, :party_parrot: and :crown@{node}:!");
        assert_eq!(
            extract_web_urls(text.clone()),
            vec!["https://example.org/a?x=1"]
        );
        assert_eq!(
            extract_emoji_shortcodes(text),
            vec!["party_parrot".to_string(), format!("crown@{node}")]
        );
        assert!(is_inline_image_mime(Some(
            "image/webp; charset=binary".into()
        )));
        assert!(!is_inline_image_mime(Some("application/pdf".into())));
        assert_eq!(format_file_size(512), "512 B");
        assert_eq!(format_file_size(2048), "2.0 KB");
    }
}
