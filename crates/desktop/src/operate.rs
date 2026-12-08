//! **The instances this identity runs, administered from the desktop**
//! (`infra-client-requirements.md` §8.3, `light-client-requirements.md`
//! §10) [author, 2026-11-26]: a restored desktop alone, which holds the
//! seed the machine's keys derive from; a paired one leaves it to the
//! phone.
//!
//! **The way in is the machine's own ssh** [author, 2026-11-27], as every
//! operator's client reaches it: a tunnel opened with the host control
//! key this identity derives, to the socket the instance's surface
//! listens on, where arriving is the authorisation.
//!
//! **What may be asked is the instance's declaration** (`rhtn_daemon::acts`),
//! drawn here as the phone's `Acts.kt` draws it: the same reading, the
//! same checks said before the round trip, the same body. **What is shown**
//! is the instance's own page, framed with script refused, its controls
//! bouncing to the act they name with their values as hints a person
//! confirms. Nothing in a declaration or a page is trusted beyond its
//! shape: the node is a party a seized machine could speak for.

use rhtn_ffi::client::Participant;
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use zeroize::Zeroizing;

// **The declaration, its kinds, the check of an answer and the fields sent
// are `rhtn-shell`'s** [author, 2026-11-29], as the phone's are: what is
// this module's is the page drawn from them, the window's messages and the
// tunnel. The adapters below keep the shapes the page and the window pass.
use rhtn_ffi::shell::acts;
pub use rhtn_ffi::shell::acts::{
    Act, Brings, Declared, Hosted, Kind, Parameter, Person, SURFACE, refused, undrawable, unescape,
};

/// The scheme an act is bounced back through from the node's own page.
pub const ACT_SCHEME: &str = acts::SCHEME;

/// Where a launched instance's surface listens on its own machine: a
/// socket in the node's state, and no port.
pub use rhtn_ffi::native::SURFACE_SOCKET;

/// The scheme the instance's own page is framed under here.
pub const PAGE_SCHEME: &str = "rhtnn";

/// That frame's one origin.
pub const PAGE_ORIGIN: &str = "rhtnn://node";

/// Read a declaration out of what the surface sent.
pub fn read(text: &str) -> Result<Declared, String> {
    acts::read(text).map_err(|e| format!("not a declaration: {e}"))
}

/// **The fields an act is sent with, each answer checked first**: the
/// first of a name given twice is the one read, as a form posts them.
pub fn body(a: &Act, answers: &[(String, String)]) -> Result<Vec<(String, String)>, String> {
    let mut given = std::collections::HashMap::new();
    for (k, v) in answers {
        given.entry(k.clone()).or_insert_with(|| v.clone());
    }
    match acts::checked(a.clone(), given) {
        acts::Checked::Refused { words } => Err(words),
        acts::Checked::Fields { fields } => {
            Ok(fields.into_iter().map(|g| (g.name, g.value)).collect())
        }
    }
}

/// The act named in a link of the act scheme, and its query.
pub fn bounced(url: &str) -> Option<(String, String)> {
    acts::bounced(url.to_string()).map(|b| (b.name, b.query.unwrap_or_default()))
}

/// What a link's query offers for an act's fields, and nothing else.
pub fn hints(a: &Act, query: &str) -> Vec<(String, String)> {
    acts::hints(a, Some(query))
        .into_iter()
        .map(|g| (g.name, g.value))
        .collect()
}

/// `application/x-www-form-urlencoded`, as the surface reads it.
pub fn form(fields: &[(String, String)]) -> Zeroizing<Vec<u8>> {
    let escape = |s: &str| -> String {
        s.bytes()
            .map(|b| match b {
                b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                    (b as char).to_string()
                }
                _ => format!("%{b:02X}"),
            })
            .collect()
    };
    Zeroizing::new(
        fields
            .iter()
            .map(|(k, v)| format!("{k}={}", escape(v)))
            .collect::<Vec<_>>()
            .join("&")
            .into_bytes(),
    )
}

fn escape_html(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// One act drawn as a form, its fields by kind.
fn act_form(a: &Act, resource: Option<&str>, people: &[Person]) -> String {
    let mut out = format!(
        "<form class=\"act\" data-act=\"{}\"{}>\n<h3>{}</h3>\n<p class=\"sub\">{}</p>\n",
        escape_html(&a.name),
        resource.map_or(String::new(), |r| format!(
            " data-resource=\"{}\"",
            escape_html(r)
        )),
        escape_html(&a.label),
        escape_html(&a.help),
    );
    if let Some(why) = undrawable(a) {
        out.push_str(&format!(
            "<p class=\"bad\">Not drawn here: {}.</p>\n</form>\n",
            escape_html(&why)
        ));
        return out;
    }
    for p in &a.parameters {
        let name = escape_html(&p.name);
        let label = escape_html(&p.label);
        // the resource a resource's act is about is the one shown
        let given = match (p.name.as_str(), resource) {
            ("resource", Some(r)) => escape_html(r),
            _ => String::new(),
        };
        let field = match &p.kind {
            Kind::Flag => format!(
                "<label class=\"flag\"><input type=\"checkbox\" name=\"{name}\"> {label}</label>"
            ),
            Kind::Number { low, high } => format!(
                "<label>{label}<input type=\"number\" name=\"{name}\" min=\"{low}\" max=\"{high}\" value=\"{given}\"></label>"
            ),
            Kind::Text { max } if *max > 256 => format!(
                "<label>{label}<textarea name=\"{name}\" maxlength=\"{max}\" rows=\"6\" spellcheck=\"false\"></textarea></label>"
            ),
            Kind::Text { max } => format!(
                "<label>{label}<input name=\"{name}\" maxlength=\"{max}\" value=\"{given}\" autocomplete=\"off\" spellcheck=\"false\"></label>"
            ),
            Kind::Choice { of } => {
                let options: String = of
                    .iter()
                    .map(|o| format!("<option>{}</option>", escape_html(o)))
                    .collect();
                format!("<label>{label}<select name=\"{name}\">{options}</select></label>")
            }
            Kind::Several { of } => {
                let boxes: String = of
                    .iter()
                    .map(|o| {
                        format!(
                            "<label class=\"flag\"><input type=\"checkbox\" name=\"{name}\" value=\"{0}\"> {0}</label>",
                            escape_html(o)
                        )
                    })
                    .collect();
                format!("<fieldset><legend>{label}</legend>{boxes}</fieldset>")
            }
            Kind::Keyhash => format!(
                "<label>{label}<input name=\"{name}\" maxlength=\"64\" value=\"{given}\" autocomplete=\"off\" spellcheck=\"false\" class=\"hex\"></label>"
            ),
            // **a person is chosen, never typed** [author, 2026-11-28].
            // For `install`'s `owner` parameter, the operator's own horizon is
            // the only valid owner, so lock the field to `people.first()` (you)
            // instead of offering a dropdown of contacts.
            Kind::Member if a.name == "install" && p.name == "owner" => {
                if let Some(me) = people.first() {
                    format!(
                        "<label>{label}<input type=\"hidden\" name=\"{name}\" value=\"{}\">\
                         <span class=\"fixed-value\">{} — your horizon</span></label>",
                        escape_html(&me.hex),
                        escape_html(&me.name),
                    )
                } else {
                    format!(
                        "<label>{label}<input type=\"hidden\" name=\"{name}\" value=\"\"></label>"
                    )
                }
            }
            Kind::Member => {
                let options: String = people
                    .iter()
                    .map(|p| {
                        format!(
                            "<option value=\"{}\">{}</option>",
                            escape_html(&p.hex),
                            escape_html(&p.name)
                        )
                    })
                    .collect();
                format!(
                    "<label>{label}<select name=\"{name}\"><option value=\"\">{}</option>{options}</select></label>",
                    acts::NOBODY
                )
            }
            // **a time is chosen as never, a span or a date** [author,
            // 2026-11-28]; the window's script turns the choice into the
            // seconds the instance reads
            Kind::Expiry => {
                // the lines are the shared crate's, in its order: never,
                // each span, a date; what each is worth to the script is
                // this page's
                let worth = std::iter::once(String::new())
                    .chain(acts::SPANS.iter().map(|d| format!("days:{d}")))
                    .chain(std::iter::once("date".to_string()));
                let options: String = acts::expiry(String::new(), None)
                    .names
                    .iter()
                    .zip(worth)
                    .map(|(line, value)| {
                        format!("<option value=\"{value}\">{}</option>", escape_html(line))
                    })
                    .collect();
                format!(
                    "<label>{label}<select name=\"{name}\" data-expiry>{options}</select>\
                     <input type=\"date\" data-date-for=\"{name}\"></label>"
                )
            }
            Kind::Unknown { .. } => String::new(),
        };
        out.push_str(&field);
        out.push('\n');
    }
    let brings = match a.brings {
        Brings::HostKey => {
            " Host key required: this desktop derives your machine key for this action alone."
        }
        Brings::SignedRunner => {
            " Host key required: brings your machine key and a runner signed by your identity."
        }
        _ => "",
    };
    let btn_class = match a.name.as_str() {
        "remove" | "stop" => " class=\"danger-pinstripe\"",
        "move" => " class=\"caution-pinstripe\"",
        _ => "",
    };
    out.push_str(&format!(
        "<p><button type=\"submit\"{btn_class}>{}</button><span class=\"sub\">{brings}</span></p>\n\
         <div class=\"said-plain\"></div>\n\
         <details class=\"raw-details\" hidden><summary>Details</summary><pre class=\"said\"></pre></details>\n</form>\n",
        escape_html(&a.label)
    ));
    out
}

/// **The operator window** (Screens 4A–4D): pinned russet header bar with
/// `Open administration page` (for reference and third-party node surfaces),
/// tabbed in-app Resource Store (`Resource Store` + `Link / Paste`) with
/// structured manifest summaries, plain-language progress with collapsible raw
/// `Details`, `Advanced options` fold, and FN Gold dexter pinstripe styling on
/// destructive operations.
pub fn page(label: &str, d: &Declared, people: &[Person]) -> String {
    let default_store = rhtn_ffi::shell::store::default_url();
    let mut body = format!(
        "<header class=\"bar pinned\"><h1>{}</h1>\
         <button id=\"own\" type=\"button\" class=\"header-btn\">Open administration page</button></header>\n\
         <div class=\"content\">\n",
        escape_html(label)
    );
    if !d.understood() {
        body.push_str(&format!(
            "<p class=\"bad\">This node declares its controls in `{}`, and this desktop reads `{SURFACE}`: a \
             newer desktop is needed to draw them.</p>\n",
            escape_html(&d.surface)
        ));
    } else {
        body.push_str(&format!(
            "<section id=\"store-section\">\n\
             <div id=\"upgrade-banner\" class=\"review-card\" hidden></div>\n\
             <div class=\"tab-row\">\
             <button type=\"button\" class=\"tab active\" data-store-tab=\"browse\">Resource Store</button>\
             <button type=\"button\" class=\"tab\" data-store-tab=\"paste\">Link / Paste</button>\
             </div>\n\
             <div id=\"store-pane-browse\">\n\
             <p class=\"sub\">Browse container-packaged applications. Listings are distributor claims; \
             review every package&#39;s declared roles and resource budgets before installing.</p>\n\
             <div class=\"inline-row\">\
             <input id=\"store-url\" value=\"{}\" placeholder=\"https://…/catalog.json\" spellcheck=\"false\">\
             <button id=\"store-fetch\" type=\"button\">Browse catalog</button>\
             </div>\n\
             <div id=\"store-status\" class=\"sub\"></div>\n\
             <div id=\"store-apps\" class=\"store-grid\"></div>\n\
             </div>\n\
             <div id=\"store-pane-paste\" hidden>\n\
             <p class=\"sub\">Paste a distributor&#39;s <code>fueros://install?…</code> offering link. \
             Its manifest is summarized below and nothing installs until you confirm.</p>\n\
             <textarea id=\"offering\" rows=\"3\" spellcheck=\"false\" \
             placeholder=\"fueros://install?v=1&amp;…\"></textarea>\n\
             <p><button id=\"offered\" type=\"button\">Review offering</button></p>\n\
             </div>\n\
             <div id=\"offering-review\"></div>\n\
             <pre class=\"said\" id=\"offering-said\"></pre>\n\
             </section>\n",
            escape_html(&default_store),
        ));
        body.push_str("<section><h2>Node controls</h2>\n");
        for a in d.node.iter().filter(|a| !a.advanced) {
            body.push_str(&act_form(a, None, people));
        }
        if d.node.iter().any(|a| a.advanced) {
            body.push_str("<details class=\"adv-fold\"><summary>Advanced options</summary>\n");
            for a in d.node.iter().filter(|a| a.advanced) {
                body.push_str(&act_form(a, None, people));
            }
            body.push_str("</details>\n");
        }
        body.push_str("</section>\n");
        for h in &d.resources {
            let upgrade_btn = if h.installed {
                format!(
                    "<button type=\"button\" data-upgrade-resource=\"{}\" data-upgrade-authority=\"{}\">Upgrade package</button>",
                    escape_html(&h.resource),
                    escape_html(&h.authority),
                )
            } else {
                String::new()
            };
            body.push_str(&format!(
                "<section><div class=\"inline-row\"><h2 style=\"margin:0;flex:1\">{}</h2>\
                 {upgrade_btn}<button type=\"button\" data-own-resource=\"{}\">Open admin page</button></div>\n\
                 <p class=\"sub hex\">{}{}</p>\n",
                escape_html(&h.authority),
                escape_html(&h.resource),
                escape_html(&h.resource),
                if h.installed {
                    ""
                } else {
                    " — written into the hosting file by hand"
                }
            ));
            let everyday: Vec<&Act> = h
                .acts
                .iter()
                .filter(|a| !matches!(a.name.as_str(), "logs" | "relate" | "unrelate" | "remove"))
                .collect();
            let advanced: Vec<&Act> = h
                .acts
                .iter()
                .filter(|a| matches!(a.name.as_str(), "logs" | "relate" | "unrelate" | "remove"))
                .collect();
            for a in everyday {
                body.push_str(&act_form(a, Some(&h.resource), people));
            }
            if !advanced.is_empty() {
                body.push_str("<details class=\"adv-fold\"><summary>Advanced options</summary>\n");
                for a in advanced {
                    body.push_str(&act_form(a, Some(&h.resource), people));
                }
                body.push_str("</details>\n");
            }
            body.push_str("</section>\n");
        }
    }
    body.push_str("</div>\n");
    format!(
        "<!doctype html>\n<html lang=\"en\"><head><meta charset=\"utf-8\">\n<title>{}</title>\n\
         <style>\n{STYLE}\n</style></head><body>\n{body}<script>\n{SCRIPT}\n</script></body></html>\n",
        escape_html(label)
    )
}

/// Render parsed Resource Store catalog results into the operator window.
pub fn store_script(catalog: &rhtn_ffi::shell::store::StoreCatalog) -> String {
    let j = |s: &str| serde_json::Value::String(s.to_string()).to_string();
    if let Some(ref err) = catalog.error {
        return format!("renderStore({}, []);", j(err));
    }
    let items: Vec<serde_json::Value> = catalog
        .apps
        .iter()
        .map(|a| {
            serde_json::json!({
                "name": a.name,
                "authority": a.authority,
                "category": a.category,
                "status": a.status,
                "tagline": a.tagline,
                "budget": a.budget_summary,
                "roles": a.roles.join(", "),
                "offering": a.offering,
            })
        })
        .collect();
    let status = if catalog.apps.is_empty() {
        format!(
            "{}: no digest-pinned packages available in this catalog.",
            catalog.title
        )
    } else {
        format!(
            "{} — {} package{} available (listings are untrusted distributor claims).",
            catalog.title,
            catalog.apps.len(),
            if catalog.apps.len() == 1 { "" } else { "s" }
        )
    };
    format!(
        "renderStore({}, {});",
        j(&status),
        serde_json::Value::Array(items)
    )
}

/// Call `startUpgrade(resource, authority)` in the operator window when a
/// package admin page bounces an in-place `rhtn-act:install?resource=...` link.
pub fn upgrade_script(resource: &str, authority: &str) -> String {
    let j = |s: &str| serde_json::Value::String(s.to_string()).to_string();
    format!("startUpgrade({}, {});", j(resource), j(authority))
}

/// One installed package parsed from `GET /node/packages`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstalledPackage {
    /// 64-hex resource identity.
    pub resource: String,
    /// Loopback port (`7460`, etc.), if present.
    pub port: String,
    /// Current digest-pinned container image.
    pub image: String,
    /// Authority the package answers under.
    pub authority: String,
}

/// Parse `GET /node/packages` plain-text lines into a map keyed by lowercase
/// 64-hex resource identity.
pub fn parse_packages(text: &str) -> std::collections::HashMap<String, InstalledPackage> {
    let mut out = std::collections::HashMap::new();
    for line in text.lines() {
        let line = line.trim();
        let Some(rest) = line.strip_prefix("package ") else {
            continue;
        };
        let parts: Vec<&str> = rest.splitn(5, char::is_whitespace).collect();
        if parts.len() < 5 {
            continue;
        }
        let resource = parts[0].trim().to_ascii_lowercase();
        if resource.len() != 64 || !resource.bytes().all(|b| b.is_ascii_hexdigit()) {
            continue;
        }
        let image = parts[2].trim().to_string();
        let port = parts[3]
            .trim()
            .rsplit_once(':')
            .map(|(_, p)| p)
            .filter(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
            .unwrap_or("")
            .to_string();
        let authority = parts[4].trim().to_string();
        out.insert(
            resource.clone(),
            InstalledPackage {
                resource,
                port,
                image,
                authority,
            },
        );
    }
    out
}

/// Whether an offering review is targeting an in-place upgrade or a fresh install.
pub enum ReviewMode<'a> {
    /// Minting a new resource ID (with an optional matching installed package to switch to).
    Fresh {
        /// Matching installed `(resource, authority)`, if any exists on this node.
        matching: Option<(&'a str, &'a str)>,
        /// The raw offering link so the one-click switch button can re-open it as an upgrade.
        offering_text: &'a str,
    },
    /// Upgrading an existing installed package in place, keeping resource ID, grants, and storage.
    Upgrade {
        /// Existing 64-hex resource identity being upgraded.
        resource: &'a str,
        /// Existing authority.
        authority: &'a str,
        /// Whether the existing container already runs this exact image digest.
        same_image: bool,
        /// The raw offering link so the one-click button can switch to a fresh install if wanted.
        offering_text: &'a str,
    },
}

/// Render a structured manifest summary review card for a parsed offering.
pub fn review_script(
    summary: &rhtn_ffi::shell::store::ManifestSummary,
    raw_manifest: &str,
    mode: &ReviewMode<'_>,
) -> String {
    let mut rows = String::new();
    let heading = match mode {
        ReviewMode::Upgrade {
            resource,
            authority,
            same_image,
            offering_text,
        } => {
            let short = &resource[..resource.len().min(12)];
            let same_note = if *same_image {
                " <em>(Already running this exact image digest; confirming reinstalls in place.)</em>"
            } else {
                ""
            };
            rows.push_str(&format!(
                "<p><b>Upgrading existing instance:</b> {} (<code>{}…</code>) — preserves resource \
                 identity, permissions, and storage.{same_note}</p>\
                 <p><button type=\"button\" data-review-fresh=\"{}\">Install as new separate instance instead</button></p>",
                escape_html(authority),
                escape_html(short),
                escape_html(offering_text),
            ));
            "Package upgrade review"
        }
        ReviewMode::Fresh {
            matching: Some((resource, authority)),
            offering_text,
        } => {
            let short = &resource[..resource.len().min(12)];
            rows.push_str(&format!(
                "<p><b>Fresh install:</b> minting a new resource identity. An instance of {} \
                 (<code>{}…</code>) is already installed on this node.</p>\
                 <p><button type=\"button\" data-review-upgrade=\"{}\" data-review-text=\"{}\">\
                 Upgrade existing instance instead</button></p>",
                escape_html(authority),
                escape_html(short),
                escape_html(resource),
                escape_html(offering_text),
            ));
            "Package manifest review"
        }
        ReviewMode::Fresh { matching: None, .. } => "Package manifest review",
    };
    if !summary.roles.is_empty() {
        rows.push_str(&format!(
            "<p><b>Declared roles:</b> {}</p>",
            escape_html(&summary.roles.join(", "))
        ));
    }
    if !summary.host_versions.is_empty() {
        rows.push_str(&format!(
            "<p><b>Host API:</b> <code>{}</code></p>",
            escape_html(&summary.host_versions.join(", "))
        ));
    }
    let mut budgets = Vec::new();
    if let Some(ref b) = summary.storage_budget {
        budgets.push(format!("Storage: {b}"));
    }
    if let Some(ref b) = summary.log_budget {
        budgets.push(format!("Logs: {b}"));
    }
    if let Some(ref b) = summary.rate_budget {
        budgets.push(format!("Rate: {b}"));
    }
    if !budgets.is_empty() {
        rows.push_str(&format!(
            "<p><b>Budgets:</b> {}</p>",
            escape_html(&budgets.join(" · "))
        ));
    }
    if let Some(ref port) = summary.media_port {
        rows.push_str(&format!("<p><b>Media port:</b> {}</p>", escape_html(port)));
    }
    let html = format!(
        "<div class=\"review-card\"><h3>{heading}</h3>{rows}\
         <details><summary>Raw manifest</summary><pre>{}</pre></details></div>",
        escape_html(raw_manifest)
    );
    let j = serde_json::Value::String(html).to_string();
    format!(
        "(() => {{ const r = document.getElementById('offering-review'); if (r) r.innerHTML = {j}; }})();"
    )
}

/// What the window says back to one form, or to the offering's, pairing a
/// plain-language summary with the collapsible raw reply.
pub fn said_script(act: &str, resource: Option<&str>, ok: bool, text: &str) -> String {
    let j = |s: &str| serde_json::Value::String(s.to_string()).to_string();
    let plain = rhtn_ffi::shell::store::plain_status(
        text.lines().map(String::from).collect(),
        String::new(),
        String::new(),
        None,
    );
    format!(
        "said({}, {}, {}, {}, {});",
        j(act),
        resource.map_or("null".into(), j),
        ok,
        j(text),
        j(&plain),
    )
}

/// Whether an answer says nothing is granted on what was installed.
pub fn ungranted(answer: &str) -> bool {
    acts::ungranted(Some(answer))
}

/// **A form filled with hints**, shown and scrolled to, sent by nobody.
pub fn fill_script(act: &str, resource: Option<&str>, values: &[(String, String)]) -> String {
    let j = |s: &str| serde_json::Value::String(s.to_string()).to_string();
    let pairs: Vec<String> = values
        .iter()
        .map(|(k, v)| format!("[{}, {}]", j(k), j(v)))
        .collect();
    format!(
        "fill({}, {}, [{}]);",
        j(act),
        resource.map_or("null".into(), j),
        pairs.join(", ")
    )
}

const STYLE: &str = ":root { color-scheme: dark light; --ground:#1C1F24; --chrome:#15171A; --sunken:#101215;\n\
       --control:#2E3540; --ink:#E8EAED; --muted:#9AA1AA; --sub:#808891; --rule:#23272E;\n\
       --accent:#5FB3A1; --on-accent:#10211E; --warn:#D08A3E; --rail:#6B2F2B; --rail-ink:#F0E2D6; }\n\
     @media (prefers-color-scheme: light) { :root { --ground:#F4F3F8; --chrome:#E6E5EE; --sunken:#FFFFFF;\n\
       --control:#E0DFE9; --ink:#15171A; --muted:#4A5059; --sub:#5B626B; --rule:#D2D1DC;\n\
       --accent:#246D5C; --on-accent:#FFFFFF; --warn:#8A4A08; } }\n\
     body { background: var(--ground); color: var(--ink); font: 15px/1.55 system-ui, sans-serif; margin: 0 }\n\
     header.bar.pinned { position: sticky; top: 0; z-index: 10; display: flex; align-items: center;\n\
       justify-content: space-between; gap: 12px; background: var(--rail); color: var(--rail-ink); padding: 12px 1.5rem }\n\
     header.bar h1 { font-size: 19px; font-weight: 700; margin: 0 }\n\
     .header-btn { background: rgba(255,255,255,.15); color: var(--rail-ink); border: 1px solid rgba(255,255,255,.35);\n\
       border-radius: 6px; padding: .38rem .75rem; font: 13px system-ui, sans-serif; font-weight: 600; cursor: pointer }\n\
     .content { margin: 0 auto; padding: 1.25rem 1.5rem 2.5rem; max-width: 54rem }\n\
     h2 { font-size: 1.05rem; margin: 0 0 .35rem } h3 { font-size: .95rem; margin: .5rem 0 .15rem }\n\
     .sub { color: var(--sub); margin: 0 0 .5rem } .hex { font: 12px ui-monospace, monospace; overflow-wrap: anywhere }\n\
     section { background: var(--chrome); border: 1px solid var(--rule); border-radius: 10px; padding: 1rem 1.15rem; margin: 1rem 0 }\n\
     form.act { border-top: 1px solid var(--rule); padding-top: .65rem; margin-top: .65rem }\n\
     form.act.lit { outline: 2px solid var(--accent); outline-offset: 4px; border-radius: 6px }\n\
     label { display: block; margin: .35rem 0; color: var(--muted); font-size: 13px }\n\
     label.flag { display: inline-block; margin-right: 1rem; color: var(--ink) }\n\
     input:not([type=checkbox]), select, textarea { display: block; width: 100%; box-sizing: border-box;\n\
       background: var(--sunken); color: var(--ink); border: 1px solid var(--rule); border-radius: 6px;\n\
       padding: .45rem .55rem; margin: .2rem 0; font: 13px ui-monospace, monospace }\n\
     button { background: var(--accent); color: var(--on-accent); border: 0; border-radius: 6px;\n\
       padding: .45rem .85rem; margin-right: .4rem; font: inherit; font-weight: 600; cursor: pointer }\n\
     .tab-row { display: flex; gap: 6px; margin-bottom: .75rem }\n\
     button.tab { background: var(--control); color: var(--ink); font-size: 13px; padding: .38rem .85rem }\n\
     button.tab.active { background: var(--accent); color: var(--on-accent) }\n\
     .inline-row { display: flex; gap: 8px; align-items: center; margin: .4rem 0 .6rem }\n\
     .inline-row input { flex: 1; margin: 0 }\n\
     .store-grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(15rem, 1fr)); gap: 10px; margin-top: .65rem }\n\
     .store-card { background: var(--sunken); border: 1px solid var(--rule); border-radius: 8px; padding: .75rem .85rem;\n\
       display: flex; flex-direction: column; gap: 6px }\n\
     .store-card b { font-size: 15px } .store-card small { color: var(--muted) }\n\
     .pill { display: inline-block; font-size: 11px; padding: 1px 6px; border-radius: 999px;\n\
       background: var(--control); color: var(--ink); margin-left: 6px }\n\
     .review-card { background: var(--sunken); border: 1px solid var(--accent); border-radius: 8px;\n\
       padding: .75rem .9rem; margin: .75rem 0; font-size: 13px }\n\
     .review-card p { margin: .25rem 0 }\n\
     details.adv-fold { margin-top: .85rem; border-top: 1px solid var(--rule); padding-top: .6rem }\n\
     details.adv-fold > summary { cursor: pointer; font-size: 13px; font-weight: 700; color: var(--sub) }\n\
     .caution-pinstripe { background: repeating-linear-gradient(135deg, #6B4423, #6B4423 12px,\n\
       rgba(195,124,0,.22) 12px, rgba(195,124,0,.22) 14px); color: var(--rail-ink); border: 1px solid rgba(195,124,0,.45) }\n\
     .danger-pinstripe { background: repeating-linear-gradient(135deg, #5C2224, #5C2224 12px,\n\
       rgba(195,124,0,.22) 12px, rgba(195,124,0,.22) 14px); color: var(--rail-ink); border: 1px solid rgba(195,124,0,.45) }\n\
     .said-plain { font-size: 13px; margin: .35rem 0 }\n\
     .said-plain.ok { color: var(--accent); font-weight: 600 } .said-plain.bad { color: var(--warn); font-weight: 600 }\n\
     details.raw-details summary { cursor: pointer; font-size: 12px; color: var(--sub) }\n\
     pre.said { white-space: pre-wrap; font: 13px/1.5 ui-monospace, monospace; margin: .3rem 0;\n\
       background: var(--sunken); padding: .5rem .65rem; border-radius: 6px; border: 1px solid var(--rule) }\n\
     pre.said:empty { display: none } pre.said.bad, p.bad { color: var(--warn) }";

const SCRIPT: &str = r#"const post = m => window.ipc.postMessage(JSON.stringify(m));
let upgradeTarget = null;
let lastStore = null;
function matchesUpgrade(app) {
  if (!upgradeTarget) return false;
  const want = (upgradeTarget.authority || '').trim().toLowerCase();
  const got = (app.authority || '').trim().toLowerCase();
  return want !== '' && got === want;
}
function renderUpgradeBanner() {
  const b = document.getElementById('upgrade-banner');
  if (!b) return;
  if (!upgradeTarget) { b.hidden = true; b.innerHTML = ''; if (lastStore) renderStore(lastStore.status, lastStore.apps); return; }
  b.hidden = false;
  b.innerHTML = '';
  const p = document.createElement('p');
  const strong = document.createElement('b');
  strong.textContent = 'Upgrading ' + upgradeTarget.authority + ' (' + upgradeTarget.resource.slice(0, 12) + '…)';
  p.appendChild(strong);
  p.appendChild(document.createTextNode(' — choose a matching version below or paste an offering link. Resource identity, permissions, and storage are preserved.'));
  b.appendChild(p);
  const cancel = document.createElement('button');
  cancel.type = 'button';
  cancel.textContent = 'Cancel upgrade';
  cancel.addEventListener('click', () => { upgradeTarget = null; renderUpgradeBanner(); });
  b.appendChild(cancel);
  if (lastStore) renderStore(lastStore.status, lastStore.apps);
}
function startUpgrade(resource, authority) {
  upgradeTarget = { resource, authority: authority || '' };
  renderUpgradeBanner();
  const sec = document.getElementById('store-section');
  if (sec) sec.scrollIntoView({ behavior: 'smooth', block: 'start' });
  const grid = document.getElementById('store-apps');
  const fetchBtn = document.getElementById('store-fetch');
  if ((!lastStore || (grid && grid.children.length === 0)) && fetchBtn) fetchBtn.click();
}
const formOf = (act, resource) => [...document.querySelectorAll('form.act')].find(f =>
  f.dataset.act === act && (resource === null ? !f.dataset.resource : f.dataset.resource === resource));
function said(act, resource, ok, text, plain) {
  if (act === 'offering') {
    const out = document.getElementById('offering-said');
    if (out) { out.textContent = text; out.className = 'said ' + (ok ? 'ok' : 'bad'); }
    return;
  }
  const f = formOf(act, resource);
  if (f) {
    const p = f.querySelector('.said-plain');
    const d = f.querySelector('.raw-details');
    const out = f.querySelector('pre.said');
    if (p) { p.textContent = plain || text; p.className = 'said-plain ' + (ok ? 'ok' : 'bad'); }
    if (out) { out.textContent = text; out.className = 'said ' + (ok ? 'ok' : 'bad'); }
    if (d) d.hidden = false;
    const btn = f.querySelector('button[type=submit]');
    if (btn) btn.disabled = false;
  }
}
function renderStore(status, apps) {
  lastStore = { status, apps };
  const st = document.getElementById('store-status');
  const shown = upgradeTarget ? apps.filter(matchesUpgrade) : apps;
  if (st) {
    st.textContent = upgradeTarget && apps.length > 0 && shown.length === 0
      ? 'No matching entry for ' + upgradeTarget.authority + ' in this registry — paste a newer offering link below.'
      : status;
  }
  const grid = document.getElementById('store-apps');
  if (!grid) return;
  grid.innerHTML = '';
  for (const app of shown) {
    const card = document.createElement('div');
    card.className = 'store-card';
    const head = document.createElement('div');
    const b = document.createElement('b');
    b.textContent = app.name;
    head.appendChild(b);
    if (app.category) {
      const pill = document.createElement('span');
      pill.className = 'pill';
      pill.textContent = app.category;
      head.appendChild(pill);
    }
    card.appendChild(head);
    const tag = document.createElement('small');
    tag.textContent = app.tagline;
    card.appendChild(tag);
    if (app.budget || app.roles) {
      const meta = document.createElement('small');
      meta.textContent = [app.budget, app.roles ? 'Roles: ' + app.roles : ''].filter(Boolean).join(' · ');
      card.appendChild(meta);
    }
    const btn = document.createElement('button');
    btn.type = 'button';
    btn.textContent = upgradeTarget ? 'Review & upgrade' : 'Review & install';
    btn.addEventListener('click', () => post({
      act: 'offering',
      text: app.offering,
      upgrade_resource: upgradeTarget ? upgradeTarget.resource : null
    }));
    card.appendChild(btn);
    grid.appendChild(card);
  }
}
function lapses(f, el) {
  const now = Math.floor(Date.now() / 1000);
  if (el.value.startsWith('days:')) return String(now + Number(el.value.slice(5)) * 86400);
  if (el.value !== 'date') return '';
  const d = f.querySelector('[data-date-for="' + CSS.escape(el.name) + '"]');
  if (!d || !d.value) return '';
  const [y, m, day] = d.value.split('-').map(Number);
  return String(Math.floor(new Date(y, m - 1, day, 23, 59, 59).getTime() / 1000));
}
function fill(act, resource, values) {
  const f = formOf(act, resource) || formOf(act, null);
  if (!f) return;
  const fold = f.closest('details');
  if (fold) fold.open = true;
  for (const [k, v] of values) {
    const all = f.querySelectorAll('[name="' + CSS.escape(k) + '"]');
    for (const el of all) {
      if (el.type === 'checkbox') el.checked = el.value === 'on' ? v === 'on' : v.split(',').includes(el.value);
      else el.value = v;
    }
  }
  document.querySelectorAll('form.lit').forEach(x => x.classList.remove('lit'));
  f.classList.add('lit');
  f.scrollIntoView({ block: 'center' });
}
for (const tab of document.querySelectorAll('[data-store-tab]')) {
  tab.addEventListener('click', () => {
    const which = tab.dataset.storeTab;
    document.querySelectorAll('[data-store-tab]').forEach(t => t.classList.toggle('active', t === tab));
    const b = document.getElementById('store-pane-browse');
    const p = document.getElementById('store-pane-paste');
    if (b) b.hidden = which !== 'browse';
    if (p) p.hidden = which !== 'paste';
  });
}
const storeFetch = document.getElementById('store-fetch');
if (storeFetch) storeFetch.addEventListener('click', () => {
  const url = (document.getElementById('store-url')?.value || '').trim();
  if (!url.startsWith('https://')) {
    const st = document.getElementById('store-status');
    if (st) st.textContent = 'Registry URL must start with https://';
    return;
  }
  const st = document.getElementById('store-status');
  if (st) st.textContent = 'Fetching Resource Store catalog…';
  post({ act: 'store-fetch', url });
});
document.addEventListener('submit', e => {
  e.preventDefault();
  const f = e.target;
  const fields = [];
  const several = {};
  for (const el of f.querySelectorAll('[name]')) {
    if (el.type === 'checkbox' && el.value !== 'on') {
      if (el.checked) (several[el.name] = several[el.name] || []).push(el.value);
      else several[el.name] = several[el.name] || [];
    } else if (el.type === 'checkbox') fields.push([el.name, el.checked ? 'on' : 'off']);
    else if ('expiry' in el.dataset) fields.push([el.name, lapses(f, el)]);
    else fields.push([el.name, el.value]);
  }
  for (const [k, v] of Object.entries(several)) fields.push([k, v.join(',')]);
  f.querySelector('button[type=submit]').disabled = true;
  const p = f.querySelector('.said-plain');
  if (p) { p.textContent = 'Working…'; p.className = 'said-plain'; }
  post({ act: f.dataset.act, resource: f.dataset.resource || null, fields });
});
document.getElementById('own').addEventListener('click', () => post({ act: 'own-page' }));
for (const btn of document.querySelectorAll('[data-own-resource]')) {
  btn.addEventListener('click', () => post({ act: 'resource-page', resource: btn.dataset.ownResource }));
}
for (const btn of document.querySelectorAll('[data-upgrade-resource]')) {
  btn.addEventListener('click', () => {
    startUpgrade(btn.dataset.upgradeResource, btn.dataset.upgradeAuthority || '');
  });
}
const reviewBox = document.getElementById('offering-review');
if (reviewBox) reviewBox.addEventListener('click', e => {
  const freshBtn = e.target.closest('[data-review-fresh]');
  if (freshBtn) {
    upgradeTarget = null;
    renderUpgradeBanner();
    post({ act: 'offering', text: freshBtn.dataset.reviewFresh, fresh: true });
    return;
  }
  const upgBtn = e.target.closest('[data-review-upgrade]');
  if (upgBtn) {
    post({ act: 'offering', text: upgBtn.dataset.reviewText || '', upgrade_resource: upgBtn.dataset.reviewUpgrade });
  }
});
const offered = document.getElementById('offered');
if (offered) offered.addEventListener('click', () => {
  const text = document.getElementById('offering').value.trim();
  if (!text) return said('offering', null, false, 'paste the offering first', 'paste the offering first');
  post({ act: 'offering', text, upgrade_resource: upgradeTarget ? upgradeTarget.resource : null });
});"#;

/// **What the operator window sent**: an act with its fields, the
/// offering pasted, a Resource Store catalog fetch, or the door to the
/// node's own administration page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Asked {
    /// Send this act.
    Act {
        /// Its name.
        name: String,
        /// The resource it is about, where it is a resource's.
        resource: Option<String>,
        /// The fields, as typed.
        fields: Vec<(String, String)>,
    },
    /// Fill the install from this offering (optionally upgrading an existing resource in place).
    Offering {
        /// The offering link text.
        text: String,
        /// Explicit 64-hex resource identity to upgrade in place, if chosen.
        upgrade_resource: Option<String>,
        /// True when the operator explicitly chose a fresh install over an auto-matched upgrade.
        fresh: bool,
    },
    /// Fetch an informational Resource Store `catalog.json` over HTTPS.
    StoreFetch(String),
    /// Open the instance's own page.
    OwnPage,
    /// Open one hosted resource's tab on the instance's own page.
    ResourcePage(String),
}

/// Read one message the operator window sent.
pub fn asked(message: &str) -> Result<Asked, String> {
    let v: serde_json::Value =
        serde_json::from_str(message).map_err(|e| format!("not a message: {e}"))?;
    let act = v
        .get("act")
        .and_then(|x| x.as_str())
        .ok_or("`act` is missing")?;
    match act {
        "own-page" => Ok(Asked::OwnPage),
        "resource-page" => Ok(Asked::ResourcePage(
            v.get("resource")
                .and_then(|x| x.as_str())
                .filter(|r| !r.is_empty() && r.bytes().all(|b| b.is_ascii_hexdigit()))
                .ok_or("`resource` is missing")?
                .to_string(),
        )),
        "offering" => Ok(Asked::Offering {
            text: v
                .get("text")
                .and_then(|x| x.as_str())
                .ok_or("`text` is missing")?
                .to_string(),
            upgrade_resource: v
                .get("upgrade_resource")
                .and_then(|x| x.as_str())
                .map(str::trim)
                .filter(|r| r.len() == 64 && r.bytes().all(|b| b.is_ascii_hexdigit()))
                .map(str::to_ascii_lowercase),
            fresh: v.get("fresh").and_then(|x| x.as_bool()).unwrap_or(false),
        }),
        "store-fetch" => Ok(Asked::StoreFetch(
            v.get("url")
                .and_then(|x| x.as_str())
                .filter(|u| u.starts_with("https://"))
                .ok_or("`url` must start with https://")?
                .to_string(),
        )),
        name => {
            let fields = v
                .get("fields")
                .and_then(|x| x.as_array())
                .ok_or("`fields` is missing")?
                .iter()
                .filter_map(|p| {
                    let p = p.as_array()?;
                    Some((
                        p.first()?.as_str()?.to_string(),
                        p.get(1)?.as_str()?.to_string(),
                    ))
                })
                .collect();
            Ok(Asked::Act {
                name: name.to_string(),
                resource: v.get("resource").and_then(|x| x.as_str()).map(String::from),
                fields,
            })
        }
    }
}

/// **The machine a node of this identity's answers on**: the first
/// address among its points, its port dropped, since the tunnel goes to
/// the machine's ssh and the surface is a socket on it.
pub fn machine(addresses: &[String]) -> Option<String> {
    addresses.iter().find_map(|a| {
        let s: SocketAddr = a.parse().ok()?;
        Some(s.ip().to_string())
    })
}

/// **How long before a run ends the next is signed**, in seconds: thirty
/// days of a run's ninety (`Upkeep.kt`, `light-client-requirements.md` §10).
pub const RENEW_WITHIN_SECONDS: u64 = 30 * 24 * 3600;

/// **Credentials in one renewed run** (`infra-client-requirements.md` §7):
/// 45 × 48 hours = 90 days.
pub const RENEW_RUN: u32 = 45;

/// **How long between attach-driven upkeep visits**, in seconds (12 hours,
/// matching `Upkeep.kt`).
pub const REVISIT_SECONDS: u64 = 12 * 3600;

/// **An instance's administration surface, reached in-process via
/// `rhtn-reach`** (`Participant::surface_exchange` / `machine_run`): no
/// system `ssh` child process, no temporary private key file on disk, no
/// unauthenticated loopback TCP port, and TOFU host-key pinning stored in
/// the kernel's `ClientStore::operator_instances` (shared with Android and
/// carried in encrypted backups).
pub struct Surface {
    /// The machine's address (host/IP).
    pub machine: String,
    p: Arc<Participant>,
    pinned: Mutex<Option<String>>,
}

impl Surface {
    /// Open a handle to `machine`'s administration surface through `p`,
    /// loading any previously pinned SSH host key from `ClientStore`.
    pub fn open(machine: String, p: Arc<Participant>) -> Result<Surface, String> {
        let pinned = p.operator_host_key(machine.clone());
        Ok(Surface {
            machine,
            p,
            pinned: Mutex::new(pinned),
        })
    }

    /// Persist a newly seen host-key fingerprint on first contact (TOFU) into
    /// `ClientStore`.
    fn note_host_key(&self, shown: String) {
        if shown.is_empty() {
            return;
        }
        let mut guard = self.pinned.lock().unwrap();
        if guard.is_none() {
            let _ = self
                .p
                .pin_operator_host_key(self.machine.clone(), shown.clone());
            *guard = Some(shown);
        }
    }

    /// **One exchange with the surface**: status and body, over `rhtn-reach`.
    pub fn exchange(
        &self,
        method: &str,
        path: &str,
        media: Option<&str>,
        body: &[u8],
        budget: Duration,
    ) -> Result<(u16, Vec<u8>), String> {
        let pinned = self.pinned.lock().unwrap().clone();
        let secs = u32::try_from(budget.as_secs().clamp(5, 600)).unwrap_or(60);
        let ans = self
            .p
            .surface_exchange(
                self.machine.clone(),
                pinned,
                method.to_string(),
                path.to_string(),
                media.map(str::to_string),
                body.to_vec(),
                secs,
            )
            .map_err(|e| e.to_string())?;
        self.note_host_key(ans.host_key);
        Ok((ans.status, ans.body))
    }

    /// **Run one command on the machine** (`Participant::machine_run`), e.g.
    /// reading `first-boot.sh` status when a newly launched node is silent.
    pub fn run(&self, command: &str, budget: Duration) -> Result<(Option<u32>, String), String> {
        let pinned = self.pinned.lock().unwrap().clone();
        let secs = u32::try_from(budget.as_secs().clamp(5, 600)).unwrap_or(30);
        let said = self
            .p
            .machine_run(self.machine.clone(), pinned, command.to_string(), secs)
            .map_err(|e| e.to_string())?;
        self.note_host_key(said.host_key);
        Ok((said.status, said.said))
    }

    /// **Read the machine's first-boot status record**, if present, returning
    /// its raw text for diagnostics when a launched node is not yet serving.
    pub fn first_boot_status(&self) -> Result<String, String> {
        let (_, text) = self.run(
            "cat /var/lib/rhtn/first-boot.status 2>/dev/null || true",
            Duration::from_secs(15),
        )?;
        Ok(text)
    }

    /// **Attach-driven upkeep** (`Upkeep.kt`, `light-client-requirements.md`
    /// §10): inspect `/node` on this identity's own instance and, if its
    /// standing run ends within [`RENEW_WITHIN_SECONDS`] and its transport
    /// key carries this identity's own delegation, deliver a contiguous
    /// [`RENEW_RUN`]-credential run. Silent when current or unreached.
    pub fn upkeep(&self, now_secs: u64) -> Result<bool, String> {
        let (code, body) = self.exchange("GET", "/node", None, b"", Duration::from_secs(15))?;
        if code != 200 {
            return Ok(false);
        }
        let text = String::from_utf8_lossy(&body);
        let Some(cred_hex) = field_of(&text, "credential") else {
            return Ok(false);
        };
        let Some(transport_hex) = field_of(&text, "transport") else {
            return Ok(false);
        };
        let (Some(cred), Some(transport)) = (unhex(&cred_hex), unhex(&transport_hex)) else {
            return Ok(false);
        };
        let Some(own) = self.p.own_delegation(cred) else {
            return Ok(false);
        };
        if own.transport_key != transport {
            return Ok(false);
        }
        if own.not_after <= now_secs || own.not_after - now_secs >= RENEW_WITHIN_SECONDS {
            return Ok(false);
        }
        let run = self
            .p
            .delegate(own.transport_key, own.not_after, RENEW_RUN)
            .map_err(|e| e.to_string())?;
        for credential in run {
            let (c, resp) = self.exchange(
                "PUT",
                "/node/run",
                Some("application/octet-stream"),
                &credential,
                Duration::from_secs(15),
            )?;
            if c != 200 {
                return Err(format!(
                    "renewal rejected ({c}): {}",
                    String::from_utf8_lossy(&resp).trim()
                ));
            }
        }
        Ok(true)
    }
}

/// **Attach-driven upkeep for a restored/signing desktop**: if this identity
/// runs an instance whose address is known and at least [`REVISIT_SECONDS`]
/// have passed since the last visit (recorded in `ClientStore`), check and
/// renew its run in the background.
pub fn upkeep_if_due(p: Arc<Participant>) {
    let me = p
        .me()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<String>();
    let addresses = p
        .instances()
        .into_iter()
        .find(|i| {
            i.keyhash
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect::<String>()
                == me
        })
        .map(|i| i.addresses)
        .unwrap_or_default();
    let Some(machine) = machine(&addresses) else {
        return;
    };
    let now_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX));
    let now = now_ms / 1000;
    let last_ms = p.operator_visited(machine.clone());
    if last_ms > 0 && now_ms >= last_ms && (now_ms - last_ms) / 1000 < REVISIT_SECONDS {
        return;
    }
    std::thread::spawn(move || {
        let Ok(surface) = Surface::open(machine.clone(), p.clone()) else {
            return;
        };
        if surface.upkeep(now).is_ok() {
            let _ = p.set_operator_visited(machine, now_ms);
        }
    });
}

fn field_of(text: &str, key: &str) -> Option<String> {
    text.lines().find_map(|l| {
        let (k, v) = l.split_once(':')?;
        (k.trim() == key).then(|| v.trim().to_string())
    })
}

fn unhex(s: &str) -> Option<Vec<u8>> {
    let b = s.as_bytes();
    let (chunks, rem) = b.as_chunks::<2>();
    if !rem.is_empty() {
        return None;
    }
    let mut out = Vec::with_capacity(chunks.len());
    for chunk in chunks {
        let hi = (chunk[0] as char).to_digit(16)? as u8;
        let lo = (chunk[1] as char).to_digit(16)? as u8;
        out.push((hi << 4) | lo);
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    const DECLARED: &str = r#"{"surface":"rhtn/administration@2",
      "node":[{"name":"install","label":"Install a package","help":"h","about":"node","brings":"host-key",
        "parameters":[{"name":"resource","label":"r","kind":"keyhash"},
                      {"name":"port","label":"p","kind":"number","low":1,"high":65535},
                      {"name":"sealed","label":"s","kind":"flag"}]},
              {"name":"odd","label":"Odd","help":"","about":"node","brings":"nothing",
        "parameters":[{"name":"x","label":"x","kind":"colour"}]},
              {"name":"stop","label":"Stop this node","help":"","about":"node","brings":"nothing",
        "tier":"advanced","parameters":[]}],
      "resources":[{"resource":"ab","authority":"shop.internal","installed":true,
        "acts":[{"name":"grant","label":"Grant a role","help":"","about":"resource","brings":"nothing",
          "parameters":[{"name":"resource","label":"r","kind":"keyhash"},
                        {"name":"roles","label":"roles","kind":"several","of":["reader","writer"]},
                        {"name":"of","label":"who","kind":"choice","of":["everyone","named"]},
                        {"name":"member","label":"who, where it names one","kind":"member"},
                        {"name":"until","label":"when it lapses","kind":"expiry"}]}]}]}"#;

    /// **A person is chosen and a time is chosen, and maintenance is
    /// folded away** [author, 2026-11-28]: a member drawn as the people
    /// offered, an expiry as never, a span or a date, and the acts marked
    /// as maintenance inside a fold beneath the rest.
    // functional: OPS-039
    #[test]
    fn a_member_and_an_expiry_are_drawn_as_what_they_are_and_maintenance_is_folded() {
        let d = read(DECLARED).unwrap();
        let grant = d.act("grant", Some("ab")).unwrap();
        let kind = |n: &str| {
            grant
                .parameters
                .iter()
                .find(|p| p.name == n)
                .map(|p| p.kind.clone())
        };
        assert_eq!(kind("member"), Some(Kind::Member));
        assert_eq!(kind("until"), Some(Kind::Expiry));
        assert_eq!(undrawable(grant), None);
        assert!(d.act("stop", None).unwrap().advanced);
        assert!(!d.act("install", None).unwrap().advanced);

        let who = "ab".repeat(32);
        let member = grant
            .parameters
            .iter()
            .find(|p| p.name == "member")
            .unwrap();
        let until = grant.parameters.iter().find(|p| p.name == "until").unwrap();
        assert_eq!(refused(member, &who), None);
        assert!(refused(member, "Dana").is_some());
        assert_eq!(refused(until, "1800000000"), None);
        assert!(refused(until, "next week").is_some());
        // never is the field left out
        assert_eq!(
            body(
                grant,
                &[
                    ("member".into(), who.clone()),
                    ("until".into(), String::new())
                ]
            ),
            Ok(vec![("member".into(), who.clone())])
        );

        let people = [Person {
            hex: who.clone(),
            name: "Dana <the baker>".into(),
        }];
        let p = page("GXV's node", &d, &people);
        assert!(
            p.contains(&format!(
                "<select name=\"member\"><option value=\"\">nobody chosen</option><option value=\"{who}\">Dana &lt;the baker&gt;</option></select>"
            )),
            "a member is chosen by name, the name shown as text"
        );
        assert!(
            p.contains("<select name=\"until\" data-expiry>")
                && p.contains("<option value=\"\">never</option>")
                && p.contains("data-date-for=\"until\""),
            "an expiry is never, a span or a date"
        );
        // advanced options sit in a fold after everyday node controls
        let fold = p
            .find("<details class=\"adv-fold\"><summary>Advanced options</summary>")
            .expect("a fold");
        let stop = p.find("data-act=\"stop\"").expect("the act");
        let install = p.find("data-act=\"install\"").expect("the act");
        let close_fold = fold + p[fold..].find("</details>").unwrap();
        assert!(install < fold && fold < stop && stop < close_fold);
    }

    #[test]
    fn a_declaration_is_read_and_what_this_desktop_cannot_draw_is_said() {
        let d = read(DECLARED).unwrap();
        assert!(d.understood());
        assert_eq!(d.node.len(), 3);
        assert_eq!(d.act("install", None).unwrap().brings, Brings::HostKey);
        assert!(d.act("grant", Some("ab")).is_some());
        assert!(
            d.act("grant", Some("cd")).is_none(),
            "a resource's act is that resource's"
        );
        assert_eq!(undrawable(d.act("install", None).unwrap()), None);
        assert!(
            undrawable(d.act("odd", None).unwrap())
                .unwrap()
                .contains("colour")
        );
        let p = page("GXV's node", &d, &[]);
        assert!(p.contains("data-act=\"install\"") && p.contains("data-resource=\"ab\""));
        assert!(p.contains("Not drawn here"));
        assert!(
            !page(
                "x",
                &Declared {
                    surface: "rhtn/administration@9".into(),
                    ..d
                },
                &[]
            )
            .contains("data-act=")
        );
    }

    #[test]
    fn a_body_is_the_declared_fields_checked_and_a_set_is_one_field_a_value() {
        let d = read(DECLARED).unwrap();
        let grant = d.act("grant", Some("ab")).unwrap();
        let f = |v: &[(&str, &str)]| {
            v.iter()
                .map(|(k, x)| (k.to_string(), x.to_string()))
                .collect::<Vec<_>>()
        };
        let kh = "ab".repeat(32);
        assert_eq!(
            body(
                grant,
                &f(&[
                    ("resource", &kh),
                    ("roles", "reader,writer"),
                    ("of", "everyone"),
                    ("stray", "x")
                ])
            )
            .unwrap(),
            f(&[
                ("resource", &kh),
                ("roles", "reader"),
                ("roles", "writer"),
                ("of", "everyone")
            ])
        );
        assert!(
            body(grant, &f(&[("roles", "admin")]))
                .unwrap_err()
                .contains("admin")
        );
        assert!(body(grant, &f(&[("of", "someone")])).is_err());
        let install = d.act("install", None).unwrap();
        assert!(
            body(install, &f(&[("port", "70000")]))
                .unwrap_err()
                .contains("between 1 and 65535")
        );
        assert!(body(install, &f(&[("resource", "AB")])).is_err());
        assert_eq!(
            body(install, &f(&[("sealed", "off"), ("port", "")])).unwrap(),
            f(&[("sealed", "off")])
        );
    }

    #[test]
    fn a_bounce_names_a_declared_act_and_carries_only_its_fields() {
        let d = read(DECLARED).unwrap();
        assert_eq!(
            bounced("rhtn-act:grant?resource=ab&of=named"),
            Some(("grant".into(), "resource=ab&of=named".into()))
        );
        assert_eq!(
            bounced("rhtn-act:grant"),
            Some(("grant".into(), String::new()))
        );
        assert_eq!(bounced("rhtn-act:../x"), None);
        assert_eq!(bounced("https://example.com"), None);
        let grant = d.act("grant", Some("ab")).unwrap();
        assert_eq!(
            hints(grant, "resource=ab&key=stolen&of=named%20x"),
            vec![
                ("resource".to_string(), "ab".to_string()),
                ("of".to_string(), "named x".to_string())
            ]
        );
        assert_eq!(unescape("a+b%2Cc%"), "a b,c%");
    }

    #[test]
    fn the_window_says_what_it_was_asked() {
        assert_eq!(asked(r#"{"act":"own-page"}"#).unwrap(), Asked::OwnPage);
        assert_eq!(
            asked(r#"{"act":"resource-page","resource":"ab"}"#).unwrap(),
            Asked::ResourcePage("ab".into())
        );
        assert!(asked(r#"{"act":"resource-page","resource":"../bad"}"#).is_err());
        let r64 = "ab".repeat(32);
        assert_eq!(
            asked(r#"{"act":"offering","text":"fueros://x"}"#).unwrap(),
            Asked::Offering {
                text: "fueros://x".into(),
                upgrade_resource: None,
                fresh: false,
            }
        );
        assert_eq!(
            asked(&format!(
                r#"{{"act":"offering","text":"fueros://x","upgrade_resource":"{r64}","fresh":false}}"#
            ))
            .unwrap(),
            Asked::Offering {
                text: "fueros://x".into(),
                upgrade_resource: Some(r64.clone()),
                fresh: false,
            }
        );
        assert_eq!(
            asked(r#"{"act":"offering","text":"fueros://x","fresh":true}"#).unwrap(),
            Asked::Offering {
                text: "fueros://x".into(),
                upgrade_resource: None,
                fresh: true,
            }
        );
        let parsed_pkgs = parse_packages(&format!(
            "packages 1\npackage {r64} rhtn-pkg-abababababababab docker.io/sarcina/fn-academy@sha256:{} 127.0.0.1:7462 academy.fuerosnet.local\n",
            "0".repeat(64)
        ));
        let pkg = parsed_pkgs.get(&r64).expect("parsed installed package");
        assert_eq!(pkg.port, "7462");
        assert_eq!(pkg.authority, "academy.fuerosnet.local");
        assert!(
            pkg.image
                .starts_with("docker.io/sarcina/fn-academy@sha256:")
        );
        assert_eq!(
            asked(r#"{"act":"grant","resource":"ab","fields":[["roles","reader"]]}"#).unwrap(),
            Asked::Act {
                name: "grant".into(),
                resource: Some("ab".into()),
                fields: vec![("roles".into(), "reader".into())]
            }
        );
        assert_eq!(
            machine(&["203.0.113.9:7447".into()]).as_deref(),
            Some("203.0.113.9")
        );
        assert_eq!(
            machine(&["[2001:db8::1]:7447".into()]).as_deref(),
            Some("2001:db8::1")
        );
        assert_eq!(machine(&["nonsense".into()]), None);
        assert!(said_script("grant", Some("ab"), true, "granted \"x\"").contains("\\\"x\\\""));
        // **an install that grants only the operator (or nothing on older nodes)
        // says so in a line of its own**, which is what the grant is offered on
        assert!(ungranted(
            "installed ab\ngrants none\nnext nobody may reach it until a role is granted on it"
        ));
        assert!(ungranted(
            "installed ab\ngrants owner\nnext you hold all declared roles; nobody else may reach it until a role is granted on it"
        ));
        assert!(!ungranted("installed ab\ngrants 2, kept from before"));
        assert!(!ungranted("the manifest grants none of them"));
        let p = page("GXV's node", &read(DECLARED).unwrap(), &[]);
        assert!(
            p.contains("data-own-resource=\"ab\""),
            "every hosted resource section links directly to its admin page"
        );
        assert!(
            p.contains("data-upgrade-resource=\"ab\""),
            "every installed resource section offers an in-place upgrade button"
        );
        let summary = rhtn_ffi::shell::store::manifest_summary("roles = [\"admin\"]\n".into());
        let upg_js = review_script(
            &summary,
            "roles = [\"admin\"]\n",
            &ReviewMode::Upgrade {
                resource: &r64,
                authority: "academy.fuerosnet.local",
                same_image: true,
                offering_text: "fueros://install?v=1",
            },
        );
        assert!(upg_js.contains("Package upgrade review"));
        assert!(upg_js.contains("data-review-fresh"));
        assert!(upg_js.contains("Already running this exact image digest"));
        let fresh_js = review_script(
            &summary,
            "roles = [\"admin\"]\n",
            &ReviewMode::Fresh {
                matching: Some((&r64, "academy.fuerosnet.local")),
                offering_text: "fueros://install?v=1",
            },
        );
        assert!(fresh_js.contains("data-review-upgrade"));
        assert!(
            fill_script("install", None, &[("name".into(), "Ledger".into())])
                .starts_with("fill(\"install\", null")
        );
    }
}
