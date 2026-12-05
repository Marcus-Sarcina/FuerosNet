//! **In-app Resource Store catalog parsing, manifest summaries, and
//! plain-language operator progress** (`light-client-requirements.md` §10;
//! `resource-requirements.md` §8).
//!
//! Pure functions over strings and JSON — no network, no storage, no clock —
//! shared by Android, Desktop, and future shells via `uniffi.rhtn_shell`.
//! Every store listing is treated as untrusted distributor claims; installing
//! hands the package's `fueros://install?...` offering to the kernel's
//! offering reader and the node's declared-act confirmation flow.

/// Default informational registry catalog URL served by the project site.
pub const DEFAULT_STORE_URL: &str = "https://sarcina.co/fuerosnet/catalog.json";

/// Return the default Resource Store catalog URL.
#[cfg_attr(feature = "ffi", uniffi::export(name = "store_default_url"))]
pub fn default_url() -> String {
    DEFAULT_STORE_URL.to_string()
}

/// One resource package entry parsed from a registry `catalog.json`.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct StoreApp {
    /// Stable package slug (e.g. `fn-commons`).
    pub id: String,
    /// Distributor-claimed display name.
    pub name: String,
    /// Short one-line summary for list cards.
    pub tagline: String,
    /// Full description shown on expand or review.
    pub description: String,
    /// Category label (e.g. `groupware`, `commerce`, `learning`).
    pub category: String,
    /// Version string, if provided.
    pub version: String,
    /// Status badge (e.g. `core`, `reference`, `community`).
    pub status: String,
    /// Licence identifier, if provided.
    pub license: String,
    /// Container image reference.
    pub image: String,
    /// Suggested resource authority.
    pub authority: String,
    /// Suggested loopback port, if present.
    pub port: Option<u16>,
    /// Declared role names.
    pub roles: Vec<String>,
    /// Optional initiation templates / modes.
    pub templates: Vec<String>,
    /// Client utilities the package may ask for.
    pub utilities: Vec<String>,
    /// Human-readable budget summary (e.g. `"256 MB storage"`), empty if none declared.
    pub budget_summary: String,
    /// The `fueros://install?v=1&…` offering URI handed to the kernel reader.
    pub offering: String,
}

/// Result of parsing a Resource Store `catalog.json` document.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct StoreCatalog {
    /// Registry display name.
    pub title: String,
    /// Registry description / disclaimer.
    pub description: String,
    /// Valid package listings carrying a `fueros://install?` offering.
    pub apps: Vec<StoreApp>,
    /// Non-empty refusal message when the document could not be parsed.
    pub error: Option<String>,
}

/// Structured summary extracted from a package's TOML manifest for review cards.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct ManifestSummary {
    /// Role names declared by the package.
    pub roles: Vec<String>,
    /// Supported host surface versions (e.g. `rhtn/host@1`).
    pub host_versions: Vec<String>,
    /// Storage block ceiling formatted for humans (e.g. `"256 MB"`).
    pub storage_budget: Option<String>,
    /// Log retention ceiling formatted for humans.
    pub log_budget: Option<String>,
    /// Rate limit ceiling formatted for humans (e.g. `"120 req/min"`).
    pub rate_budget: Option<String>,
    /// Declared UDP media port on the host, if any.
    pub media_port: Option<String>,
    /// External streaming endpoints declared, if any.
    pub media_endpoints: Vec<String>,
    /// Whether direct member-to-member streaming is declared.
    pub media_members: bool,
}

fn str_field(v: &serde_json::Value, key: &str, max: usize) -> String {
    v.get(key)
        .and_then(serde_json::Value::as_str)
        .map(|s| s.trim().chars().take(max).collect())
        .unwrap_or_default()
}

fn str_list(v: &serde_json::Value, key: &str, max_items: usize, max_len: usize) -> Vec<String> {
    v.get(key)
        .and_then(serde_json::Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(serde_json::Value::as_str)
                .map(|s| s.trim().chars().take(max_len).collect::<String>())
                .filter(|s| !s.is_empty())
                .take(max_items)
                .collect()
        })
        .unwrap_or_default()
}

/// Format a byte count into a short human-readable string (`256 MB`, `64 KB`, `1.5 GB`).
pub fn format_bytes(bytes: u64) -> String {
    const KB: u64 = 1024;
    const MB: u64 = 1024 * 1024;
    const GB: u64 = 1024 * 1024 * 1024;
    if bytes >= GB {
        if bytes.is_multiple_of(GB) {
            format!("{} GB", bytes / GB)
        } else {
            format!("{:.1} GB", bytes as f64 / GB as f64)
        }
    } else if bytes >= MB {
        if bytes.is_multiple_of(MB) {
            format!("{} MB", bytes / MB)
        } else {
            format!("{:.1} MB", bytes as f64 / MB as f64)
        }
    } else if bytes >= KB {
        format!("{} KB", bytes / KB)
    } else {
        format!("{bytes} B")
    }
}

fn parse_toml_string_array(rhs: &str) -> Vec<String> {
    let inner = rhs.trim().trim_start_matches('[').trim_end_matches(']');
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut in_quote = false;
    let mut quote_ch = '"';
    for ch in inner.chars() {
        if in_quote {
            if ch == quote_ch {
                in_quote = false;
                let s = cur.trim().to_string();
                if !s.is_empty() {
                    out.push(s);
                }
                cur.clear();
            } else {
                cur.push(ch);
            }
        } else if ch == '"' || ch == '\'' {
            in_quote = true;
            quote_ch = ch;
        }
    }
    out
}

/// Strip a TOML `#` comment outside single/double quotes.
fn strip_toml_comment(line: &str) -> &str {
    let mut quote: Option<char> = None;
    let mut escaped = false;
    for (idx, ch) in line.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        match quote {
            Some('"') if ch == '\\' => escaped = true,
            Some(q) if ch == q => quote = None,
            Some(_) => {}
            None if ch == '"' || ch == '\'' => quote = Some(ch),
            None if ch == '#' => return &line[..idx],
            None => {}
        }
    }
    line
}

/// Digest-pinning check matching `rhtn_client::offering` and `rhtn_daemon::packages::image`.
fn pinned_digest(image: &str) -> bool {
    let Some((repo, digest)) = image.split_once("@sha256:") else {
        return false;
    };
    !repo.is_empty()
        && !image.starts_with('-')
        && digest.len() == 64
        && digest
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// Extract the `image` query field from a `fueros://install?...` URI.
fn offering_image(uri: &str) -> Option<String> {
    let (_, query) = uri.split_once('?')?;
    for pair in query.split('&') {
        if let Some((k, v)) = pair.split_once('=')
            && k == "image"
        {
            return Some(crate::acts::unescape(v));
        }
    }
    None
}

/// Parse key fields of a package's TOML manifest into structured display fields,
/// supporting multi-line arrays and quoted `#` characters.
#[cfg_attr(feature = "ffi", uniffi::export(name = "manifest_summary"))]
pub fn manifest_summary(toml_text: String) -> ManifestSummary {
    let mut out = ManifestSummary {
        roles: Vec::new(),
        host_versions: Vec::new(),
        storage_budget: None,
        log_budget: None,
        rate_budget: None,
        media_port: None,
        media_endpoints: Vec::new(),
        media_members: false,
    };
    let mut section = String::new();
    let mut pending_key: Option<(String, String)> = None;
    let mut pending_val = String::new();

    let mut apply = |sec: &str, key: &str, val: &str| match (sec, key) {
        ("", "roles") => out.roles = parse_toml_string_array(val),
        ("", "host") => out.host_versions = parse_toml_string_array(val),
        ("", "media_port") | ("media", "port") => {
            if let Ok(p) = val.parse::<u16>() {
                out.media_port = Some(format!("UDP {p}"));
            }
        }
        ("", "media_endpoints") | ("media", "endpoints") => {
            out.media_endpoints = parse_toml_string_array(val);
        }
        ("", "media_members") | ("media", "members") => {
            out.media_members = val.eq_ignore_ascii_case("true");
        }
        ("budget", "block_bytes") | ("", "block_bytes") => {
            if let Ok(n) = val.replace('_', "").parse::<u64>() {
                out.storage_budget = Some(format_bytes(n));
            }
        }
        ("budget", "log_bytes") | ("", "log_bytes") => {
            if let Ok(n) = val.replace('_', "").parse::<u64>() {
                out.log_budget = Some(format_bytes(n));
            }
        }
        ("budget", "requests_per_minute") | ("", "requests_per_minute") => {
            if let Ok(n) = val.replace('_', "").parse::<u64>() {
                out.rate_budget = Some(format!("{n} req/min"));
            }
        }
        _ => {}
    };

    for raw in toml_text.lines() {
        let line = strip_toml_comment(raw).trim();
        if line.is_empty() {
            continue;
        }
        if let Some((sec, key)) = pending_key.clone() {
            pending_val.push(' ');
            pending_val.push_str(line);
            if line.contains(']') {
                apply(&sec, &key, pending_val.trim());
                pending_key = None;
                pending_val.clear();
            }
            continue;
        }
        if line.starts_with("[[") && line.ends_with("]]") {
            section = line[2..line.len() - 2].trim().to_ascii_lowercase();
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            section = line[1..line.len() - 1].trim().to_ascii_lowercase();
            continue;
        }
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        let key = k.trim().to_ascii_lowercase();
        let val = v.trim();
        if val.starts_with('[') && !val.contains(']') {
            pending_key = Some((section.clone(), key));
            pending_val.clear();
            pending_val.push_str(val);
            continue;
        }
        apply(&section, &key, val);
    }
    out
}

/// Parse a `fueros-registry/1` `catalog.json` payload into a [`StoreCatalog`].
#[cfg_attr(feature = "ffi", uniffi::export(name = "store_parse"))]
pub fn parse(json_text: String) -> StoreCatalog {
    const MAX_JSON_BYTES: usize = 512 * 1024;
    if json_text.len() > MAX_JSON_BYTES {
        return StoreCatalog {
            title: String::new(),
            description: String::new(),
            apps: Vec::new(),
            error: Some("Registry catalog is larger than 512 KB and was refused.".into()),
        };
    }
    let root: serde_json::Value = match serde_json::from_str(&json_text) {
        Ok(v) => v,
        Err(e) => {
            return StoreCatalog {
                title: String::new(),
                description: String::new(),
                apps: Vec::new(),
                error: Some(format!("Could not read registry catalog: {e}")),
            };
        }
    };
    let reg = root.get("registry");
    let title = reg
        .map(|r| str_field(r, "name", 120))
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "FuerosNet Resource Store".into());
    let description = reg
        .map(|r| str_field(r, "description", 400))
        .unwrap_or_default();
    let Some(pkgs) = root.get("packages").and_then(serde_json::Value::as_array) else {
        return StoreCatalog {
            title,
            description,
            apps: Vec::new(),
            error: Some("Registry catalog has no package list.".into()),
        };
    };
    let mut apps = Vec::new();
    for p in pkgs.iter().take(128) {
        let offering = str_field(p, "offering", 8192);
        if !offering.starts_with("fueros://install?") {
            continue;
        }
        // Require digest-pinned images (`@sha256:<64 hex>`) and bind the
        // displayed image strictly to what the offering URI carries so a
        // registry cannot spoof a card's image reference.
        let Some(uri_image) = offering_image(&offering) else {
            continue;
        };
        if !pinned_digest(&uri_image) {
            continue;
        }
        let name = str_field(p, "name", 120);
        if name.is_empty() {
            continue;
        }
        let manifest_raw = str_field(p, "manifest", 4096);
        let ms = manifest_summary(manifest_raw);
        let mut budget_parts = Vec::new();
        if let Some(s) = ms.storage_budget {
            budget_parts.push(format!("{s} storage"));
        }
        if let Some(r) = ms.rate_budget {
            budget_parts.push(r);
        }
        let port = p
            .get("port")
            .and_then(serde_json::Value::as_u64)
            .and_then(|n| u16::try_from(n).ok());
        let mut roles = str_list(p, "roles", 64, 48);
        if roles.is_empty() {
            roles = ms.roles;
        }
        apps.push(StoreApp {
            id: str_field(p, "id", 64),
            name,
            tagline: str_field(p, "tagline", 280),
            description: str_field(p, "description", 2000),
            category: str_field(p, "category", 48),
            version: str_field(p, "version", 32),
            status: str_field(p, "status", 32),
            license: str_field(p, "license", 48),
            image: uri_image,
            authority: str_field(p, "authority", 128),
            port,
            roles,
            templates: str_list(p, "templates", 24, 48),
            utilities: str_list(p, "utilities", 16, 32),
            budget_summary: budget_parts.join(" · "),
            offering,
        });
    }
    StoreCatalog {
        title,
        description,
        apps,
        error: None,
    }
}

/// Convert raw launch, enrollment, move, or act narration lines into a single
/// plain-language progress line for the operator while raw details stay tucked
/// behind an expandable control.
#[cfg_attr(feature = "ffi", uniffi::export(name = "operator_plain_status"))]
pub fn plain_status(
    raw_lines: Vec<String>,
    provider: String,
    instance_name: String,
    ip: Option<String>,
) -> String {
    let last = raw_lines
        .iter()
        .rev()
        .map(|s| s.trim())
        .find(|s| !s.is_empty())
        .unwrap_or("");
    if last.is_empty() {
        return String::new();
    }
    let low = last.to_ascii_lowercase();
    let label = if instance_name.trim().is_empty() {
        "Node".to_string()
    } else {
        instance_name.trim().to_string()
    };
    let ip_str = ip
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.split(':').next().unwrap_or(s).to_string());

    if low.contains("refused") || low.contains("failed") || low.contains("could not") {
        if low.contains("token") || low.contains("credential") || low.contains("unauthorized") {
            return format!(
                "{} rejected your API token. Open details for steps to replace it.",
                if provider.is_empty() {
                    "The provider"
                } else {
                    provider.as_str()
                }
            );
        }
        return "Action did not complete — expand details for the exact error.".into();
    }
    if low.contains("moved.") || low.contains("your members are invited") {
        return match ip_str {
            Some(addr) => format!("{label} moved to {addr} and is ready."),
            None => format!("{label} moved and is ready."),
        };
    }
    if low.contains("the node holds") && low.contains("horizon") {
        return match ip_str {
            Some(addr) => format!("{label} is live at {addr} and synced with your subnet."),
            None => format!("{label} is live and synced with your subnet."),
        };
    }
    if low.contains("sending the node to") {
        return match ip_str {
            Some(addr) => format!("Transferring {label} to {addr}…"),
            None => format!("Transferring {label} to the new server…"),
        };
    }
    if low.contains("signing its records") {
        return "Updating node address records…".into();
    }
    if low.contains("enrolling") || low.contains("surface answers") || low.contains("node answers")
    {
        return "Enrolling node with your identity…".into();
    }
    if low.contains("pull") || low.contains("downloading") || low.contains("image") {
        return "Downloading node image…".into();
    }
    if low.contains("podman")
        || low.contains("docker")
        || low.contains("engine")
        || low.contains("install")
    {
        return match (&ip_str, provider.is_empty()) {
            (Some(addr), false) => {
                format!("{label} launched by {provider} at {addr} — installing…")
            }
            (Some(addr), true) => format!("{label} at {addr} — installing…"),
            (None, _) => "Installing container runtime…".into(),
        };
    }
    if low.contains("created machine") {
        return if provider.is_empty() {
            format!("Creating {label}…")
        } else {
            format!("{label} created by {provider} — waiting for IP address…")
        };
    }
    if low.starts_with("address ") {
        return match (&ip_str, provider.is_empty()) {
            (Some(addr), false) => {
                format!("{label} launched by {provider} at {addr} — waiting for server boot…")
            }
            (Some(addr), true) => format!("{label} launched at {addr} — waiting for server boot…"),
            (None, _) => "Waiting for server to boot…".into(),
        };
    }
    if low.contains("waiting") {
        return match ip_str {
            Some(addr) => format!("Waiting for {label} at {addr} to finish starting…"),
            None => format!("Waiting for {label} to finish starting…"),
        };
    }
    if low.contains("destroying") {
        return format!("Destroying {label}…");
    }
    if low.contains("destroyed") {
        return format!("{label} destroyed.");
    }
    if low.contains("asking ") {
        return "Contacting server…".into();
    }
    // Fall back to the first concise sentence if already short and readable.
    let first_line = last.lines().next().unwrap_or(last);
    if first_line.len() <= 110 {
        first_line.to_string()
    } else {
        format!("{}…", first_line.chars().take(107).collect::<String>())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_registry_catalog_and_skips_invalid_offerings() {
        let digest = "a".repeat(64);
        let json = format!(
            r#"{{
          "schema": "fueros-registry/1",
          "registry": {{ "name": "Test Registry", "description": "Catalog notes." }},
          "packages": [
            {{
              "id": "fn-commons",
              "name": "Commons",
              "tagline": "Groupware for teams.",
              "category": "groupware",
              "port": 7461,
              "roles": ["coordinator", "member"],
              "manifest": "roles = [\n  \"coordinator\",\n  \"member\"\n]\nhost = [\"rhtn/host@1\"]\n[budget]\nblock_bytes = 268435456\nrequests_per_minute = 120\n",
              "offering": "fueros://install?v=1&name=Commons&image=docker.io%2Fsarcina%2Ffn-commons%40sha256%3A{digest}"
            }},
            {{
              "id": "unpinned",
              "name": "Mutable Tag",
              "offering": "fueros://install?v=1&name=Mutable&image=docker.io%2Fsarcina%2Ffn-commons%3Alatest"
            }},
            {{
              "id": "bad",
              "name": "Bad",
              "offering": "https://evil.example/install"
            }}
          ]
        }}"#
        );
        let cat = parse(json);
        assert_eq!(cat.error, None);
        assert_eq!(cat.title, "Test Registry");
        assert_eq!(cat.apps.len(), 1);
        assert_eq!(cat.apps[0].id, "fn-commons");
        assert_eq!(cat.apps[0].budget_summary, "256 MB storage · 120 req/min");
        assert_eq!(
            cat.apps[0].image,
            format!("docker.io/sarcina/fn-commons@sha256:{digest}")
        );
    }

    #[test]
    fn summarizes_manifest_budgets_and_media() {
        let toml = r#"
roles = ["admin", "member"]
host = ["rhtn/host@1"]
media_port = 7480
media_members = true

[budget]
block_bytes = 1073741824
log_bytes = 1048576
requests_per_minute = 240
"#;
        let s = manifest_summary(toml.into());
        assert_eq!(s.roles, vec!["admin", "member"]);
        assert_eq!(s.host_versions, vec!["rhtn/host@1"]);
        assert_eq!(s.storage_budget.as_deref(), Some("1 GB"));
        assert_eq!(s.log_budget.as_deref(), Some("1 MB"));
        assert_eq!(s.rate_budget.as_deref(), Some("240 req/min"));
        assert_eq!(s.media_port.as_deref(), Some("UDP 7480"));
        assert!(s.media_members);
    }

    #[test]
    fn plain_status_interprets_launch_and_install_lines() {
        assert_eq!(
            plain_status(
                vec!["address 159.89.1.2; waiting for the node to install, pull the image and open its surface".into()],
                "DigitalOcean".into(),
                "rhtn-1234".into(),
                Some("159.89.1.2".into()),
            ),
            "Downloading node image…"
        );
        assert_eq!(
            plain_status(
                vec!["DigitalOcean created machine 42 in nyc1; waiting for its address".into()],
                "DigitalOcean".into(),
                "rhtn-1234".into(),
                None,
            ),
            "rhtn-1234 created by DigitalOcean — waiting for IP address…"
        );
    }
}
