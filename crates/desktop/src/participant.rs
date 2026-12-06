//! **The participant client's window**: the pages it shows, what it serves
//! them from, and what it keeps between runs beyond the kernel's own
//! state.  Everything decided here is testable with no desktop libraries
//! present; `main.rs` only carries it to the window.
//!
//! **The pages are served from the window's own scheme**, `rhtn://`, so
//! the shared look (`ui/tokens.css`, written from `crates/brand`) and the
//! Geist faces load as files beside the page rather than being pasted
//! into it, and nothing the window shows is fetched from anywhere else.

use std::path::Path;

/// The file beside the kernel's state that says how this desktop was
/// brought up and, where paired, which identity it is a device of and the
/// run it presents: all public, so a file the owner alone reads is
/// enough.  The seeds are the keyring's (`custody.rs`).
pub const HELD: &str = "device.json";

/// **What this desktop keeps to start again**, by the way it was brought
/// up (design §23.3).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Held {
    /// Paired from the phone: **every identity the phone brought** [author,
    /// 2026-11-23], each its `KeyMaterial` (`wire-format.md` §2.2) and its
    /// run of delegations in window order (§8.2), beside the transport
    /// seed the keyring holds for it.
    Paired(Vec<PairedIdentity>),
    /// Restored from the phrase: the identity's seeds are the keyring's,
    /// and nothing else is needed to start.
    Restored,
}

/// One identity a pairing brought.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PairedIdentity {
    /// The identity's `KeyMaterial`.
    pub material: Vec<u8>,
    /// The run.
    pub run: Vec<Vec<u8>>,
}

impl Held {
    /// Write it under `dir`, whole or not at all.
    pub fn keep(&self, dir: &Path) -> Result<(), String> {
        let v = match self {
            Held::Paired(all) => serde_json::json!({
                "paired": all.iter().map(|p| serde_json::json!({
                    "material": hex(&p.material),
                    "run": p.run.iter().map(|d| hex(d)).collect::<Vec<_>>(),
                })).collect::<Vec<_>>()
            }),
            Held::Restored => serde_json::json!({ "restored": true }),
        };
        crate::platform::write_whole(&dir.join(HELD), v.to_string().as_bytes())
            .map_err(|e| format!("{HELD}: {e}"))
    }

    /// What is kept under `dir`: nothing before the first start, an error
    /// where something is kept and does not read.
    pub fn load(dir: &Path) -> Result<Option<Held>, String> {
        let b = match std::fs::read(dir.join(HELD)) {
            Ok(b) => b,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(format!("{HELD}: {e}")),
        };
        let v: serde_json::Value =
            serde_json::from_slice(&b).map_err(|e| format!("{HELD}: {e}"))?;
        if v.get("restored").and_then(serde_json::Value::as_bool) == Some(true) {
            return Ok(Some(Held::Restored));
        }
        let all = v
            .get("paired")
            .and_then(serde_json::Value::as_array)
            .ok_or_else(|| {
                format!(
                    "{HELD}: neither paired nor restored as this desktop keeps them; \
                     pair it again on a fresh directory"
                )
            })?;
        let bytes = |s: Option<&serde_json::Value>| {
            s.and_then(serde_json::Value::as_str)
                .and_then(unhex)
                .ok_or_else(|| format!("{HELD}: a field is not hex"))
        };
        let mut out = Vec::new();
        for p in all {
            let run = p
                .get("run")
                .and_then(serde_json::Value::as_array)
                .ok_or_else(|| format!("{HELD}: no run"))?
                .iter()
                .map(|d| bytes(Some(d)))
                .collect::<Result<Vec<_>, _>>()?;
            out.push(PairedIdentity {
                material: bytes(p.get("material"))?,
                run,
            });
        }
        if out.is_empty() {
            return Err(format!("{HELD}: paired with no identity"));
        }
        Ok(Some(Held::Paired(out)))
    }
}

/// **The file that asks the next start to pair again**, written from the
/// options and gone once a pairing finishes.
pub const PAIR_AGAIN: &str = "pair-again";

/// **When `run` ends**: the close of its last window, in seconds; none
/// where a delegation of it does not read. The kernel's reading of a
/// delegation, taken across the boundary.
pub use rhtn_ffi::native::run_ends;

/// **Whether this start pairs again rather than standing on the run held**
/// [author, 2026-11-27: re-pairing is the renewal, "so long as local files
/// and history will carry over to the renewed identity instead of spawning
/// a fresh identity scope"]: where the run of any identity held has ended
/// at `now`, or the person asked for it. The pairing is on this same
/// directory, so what is kept here is kept.
pub fn pairs_again(dir: &Path, all: &[PairedIdentity], now: u64) -> bool {
    dir.join(PAIR_AGAIN).exists() || run_ended(all, now)
}

/// Whether the run of any identity held has ended at `now`.
pub fn run_ended(all: &[PairedIdentity], now: u64) -> bool {
    all.iter()
        .any(|p| run_ends(&p.run).is_none_or(|end| end <= now))
}

/// Ask the next start to pair again.
pub fn ask_pair_again(dir: &Path) -> Result<(), String> {
    crate::platform::write_whole(&dir.join(PAIR_AGAIN), b"")
        .map_err(|e| format!("{PAIR_AGAIN}: {e}"))
}

/// A pairing finished: the next start stands on its run.
pub fn paired_again(dir: &Path) -> Result<(), String> {
    match std::fs::remove_file(dir.join(PAIR_AGAIN)) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(format!("{PAIR_AGAIN}: {e}")),
        _ => Ok(()),
    }
}

/// **Where the global colour palette choice is kept** (`standard` or
/// `colourblind`), applying across all identities and contacts on this desktop.
pub const PALETTE_CHOICE: &str = "palette";

/// Read the active palette mode (`"standard"` or `"colourblind"`).
pub fn palette_of(dir: &Path) -> String {
    match std::fs::read_to_string(dir.join(PALETTE_CHOICE))
        .ok()
        .as_deref()
        .map(str::trim)
    {
        Some("colourblind") => "colourblind".to_string(),
        _ => "standard".to_string(),
    }
}

/// Persist the global palette mode (`"standard"` or `"colourblind"`).
pub fn keep_palette(dir: &Path, mode: &str) -> Result<(), String> {
    let val = if mode == "colourblind" {
        "colourblind"
    } else {
        "standard"
    };
    crate::platform::write_whole(&dir.join(PALETTE_CHOICE), val.as_bytes())
        .map_err(|e| format!("{PALETTE_CHOICE}: {e}"))
}

/// **Where each identity's last backup timestamp (Unix seconds) is kept**,
/// powering Home's 7-day backup reminder cooldown and User Options' backup age.
pub const BACKUP_AT: &str = "backup-at.json";

/// Unix timestamp of `me`'s most recent exported backup on this desktop, if any.
pub fn backup_at(dir: &Path, me: &[u8]) -> Option<u64> {
    std::fs::read(dir.join(BACKUP_AT))
        .ok()
        .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok())
        .and_then(|v| v.get(hex(me)).and_then(serde_json::Value::as_u64))
}

/// Record `now` (Unix seconds) as the timestamp of `me`'s latest backup.
pub fn keep_backup_at(dir: &Path, me: &[u8], now: u64) -> Result<(), String> {
    let mut v: serde_json::Value = std::fs::read(dir.join(BACKUP_AT))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .filter(serde_json::Value::is_object)
        .unwrap_or_else(|| serde_json::json!({}));
    v[hex(me)] = serde_json::Value::from(now);
    crate::platform::write_whole(&dir.join(BACKUP_AT), v.to_string().as_bytes())
        .map_err(|e| format!("{BACKUP_AT}: {e}"))
}

/// **Where each identity's colour is kept** [author, 2026-11-12], by its
/// keyhash in hex: a choice of this device's, beside what it keeps to start.
pub const COLOURS: &str = "colours.json";

/// **The colour `me` wears here**: the one chosen on this device, else the
/// active palette's first, which is what the phone gives a device's first
/// identity.
pub fn colour_of(dir: &Path, me: &[u8]) -> String {
    let mode = palette_of(dir);
    let pal = crate::screens::palette_for(&mode);
    std::fs::read(dir.join(COLOURS))
        .ok()
        .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok())
        .and_then(|v| v.get(hex(me)).and_then(|c| c.as_str().map(String::from)))
        .filter(|c| pal.iter().any(|(n, _)| n == c))
        .unwrap_or_else(|| pal[0].0.to_string())
}

/// Keep `name` as the colour `me` wears here, whole or not at all.
pub fn keep_colour(dir: &Path, me: &[u8], name: &str) -> Result<(), String> {
    let mut v: serde_json::Value = std::fs::read(dir.join(COLOURS))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .filter(serde_json::Value::is_object)
        .unwrap_or_else(|| serde_json::json!({}));
    v[hex(me)] = serde_json::Value::String(name.to_string());
    crate::platform::write_whole(&dir.join(COLOURS), v.to_string().as_bytes())
        .map_err(|e| format!("{COLOURS}: {e}"))
}

/// **Where each identity's board pool bound is kept**, as the person set
/// it on Options (`light-client-requirements.md` §4.5), by its keyhash in
/// hex: a choice of this device's beside the colours, handed to the kernel
/// at each start since the kernel does not keep it.
pub const POOLS: &str = "boardpools.json";

/// The bound `me`'s boards are held under here, where the person set one.
pub fn pool_of(dir: &Path, me: &[u8]) -> Option<u64> {
    std::fs::read(dir.join(POOLS))
        .ok()
        .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok())
        .and_then(|v| v.get(hex(me)).and_then(serde_json::Value::as_u64))
}

/// Keep `bytes` as the bound on `me`'s boards here, whole or not at all.
pub fn keep_pool(dir: &Path, me: &[u8], bytes: u64) -> Result<(), String> {
    let mut v: serde_json::Value = std::fs::read(dir.join(POOLS))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .filter(serde_json::Value::is_object)
        .unwrap_or_else(|| serde_json::json!({}));
    v[hex(me)] = serde_json::Value::from(bytes);
    crate::platform::write_whole(&dir.join(POOLS), v.to_string().as_bytes())
        .map_err(|e| format!("{POOLS}: {e}"))
}

/// **Where the identity in focus is kept** [author, 2026-11-23], so the
/// desktop starts again on the one it was left on.
pub const FOCUS: &str = "focus";

/// The identity in focus when the desktop was last left, its keyhash in
/// hex, where one was kept.
pub fn focus_of(dir: &Path) -> Option<String> {
    std::fs::read_to_string(dir.join(FOCUS))
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| s.len() == 64 && s.chars().all(|c| c.is_ascii_hexdigit()))
}

/// Keep `by` as the identity in focus.
pub fn keep_focus(dir: &Path, by: &[u8]) -> Result<(), String> {
    crate::platform::write_whole(&dir.join(FOCUS), hex(by).as_bytes())
        .map_err(|e| format!("{FOCUS}: {e}"))
}

/// **How many days a run covers**: each window is 48 hours and the run
/// is contiguous (`wire-format.md` §8.2).
pub fn run_days(run: &[Vec<u8>]) -> u64 {
    run.len() as u64 * 2
}

/// Bytes in lower-case hex.
pub fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// Lower-case or upper-case hex back as bytes, or none where it is not hex.
pub fn unhex(s: &str) -> Option<Vec<u8>> {
    if !s.len().is_multiple_of(2) {
        return None;
    }
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(s.get(i..i + 2)?, 16).ok())
        .collect()
}

/// **What the window's scheme serves**: the page's own files, and nothing
/// a path could name outside them.  `None` for anything else.
pub fn asset(path: &str) -> Option<(&'static str, &'static [u8])> {
    Some(match path.trim_start_matches('/') {
        "tokens.css" => ("text/css", include_bytes!("../ui/tokens.css")),
        "fn_crown.png" => (
            "image/png",
            include_bytes!("../../mobile/android/app/src/main/res/drawable-nodpi/fn_crown.png"),
        ),
        "fonts/geist.ttf" => ("font/ttf", include_bytes!("../../brand/res/font/geist.ttf")),
        "fonts/geist_italic.ttf" => (
            "font/ttf",
            include_bytes!("../../brand/res/font/geist_italic.ttf"),
        ),
        "fonts/geist_mono.ttf" => (
            "font/ttf",
            include_bytes!("../../brand/res/font/geist_mono.ttf"),
        ),
        "fonts/geist_mono_italic.ttf" => (
            "font/ttf",
            include_bytes!("../../brand/res/font/geist_mono_italic.ttf"),
        ),
        _ => return None,
    })
}

/// **The QR symbol together with its bound `IP:port` and interface switcher**,
/// embedded inside [`pair_page`] or [`pair_again_page`] when a local address
/// is bound.
pub fn pair_code_block(
    code_svg: &str,
    reach: &str,
    candidates: &[(String, String)],
    active_ip: &str,
) -> String {
    let mut out = format!(
        "{code_svg}\n<p class=\"sub pair-addr\">Listening at <code class=\"mono\">{}</code></p>",
        escape(reach)
    );
    if candidates.len() > 1 {
        out.push_str("\n<div class=\"pair-ifaces\">");
        for (iface, ip) in candidates {
            let cls = if ip == active_ip {
                "iface-pill active"
            } else {
                "iface-pill"
            };
            out.push_str(&format!(
                "<button type=\"button\" class=\"{cls}\" data-pair-at=\"{}\">{} <small>({})</small></button>",
                escape(ip),
                escape(ip),
                escape(iface)
            ));
        }
        out.push_str("</div>");
    }
    out
}

/// **The page a desktop starts on the first time**: the code to pair it
/// from the phone, and the phrase to restore it from where the phone
/// never shares a network with it (design §23.3).
pub fn pair_page(code_svg: &str) -> String {
    shell(
        "Set up this desktop",
        &format!(
            "<div class=\"setup-head\"><img class=\"crown\" src=\"fn_crown.png\" alt=\"FuerosNet\">\
             <h1>Pair this desktop with your phone</h1></div>\n\
             <p class=\"sub\">On your phone, open <b>User Options</b> and choose \
             <b>Pair a new device to this identity</b>, then point its camera at this code. \
             This desktop becomes a paired device of that identity: it can read everything \
             and sign nothing.</p>\n\
             <figure class=\"code\">{code_svg}</figure>\n\
             <p class=\"sub\">Both devices must be on the same local network. The code stays \
             valid until this window closes.</p>\n\
             <h2>Or restore from a seed phrase</h2>\n\
             <p class=\"sub\">The 24 words, in order. Restoring holds the identity on this \
             desktop so it can sign directly; it knows only the nodes you introduce it to, \
             and your transaction history can be imported from a backup file.</p>\n\
             <textarea id=\"phrase\" rows=\"4\" autocomplete=\"off\" autocapitalize=\"off\" \
             spellcheck=\"false\" placeholder=\"word word word …\"></textarea>\n\
             <div id=\"phrase-count\" class=\"sub\" style=\"margin-top:.25rem\">0 / 24 words</div>\n\
             <p><button id=\"restore\">Restore</button></p>"
        ),
    )
}

/// **The page a paired desktop shows to pair again**, the run it stood on
/// having `ended` or the person having asked: the same code, and no phrase,
/// since a restore is a desktop of another kind and starts on a fresh
/// directory.
pub fn pair_again_page(code_svg: &str, ended: bool) -> String {
    let why = if ended {
        "The run the phone signed for this desktop has ended."
    } else {
        "You asked to pair this desktop again."
    };
    shell(
        "Pair this desktop again",
        &format!(
            "<div class=\"setup-head\"><img class=\"crown\" src=\"fn_crown.png\" alt=\"FuerosNet\">\
             <h1>Pair this desktop again</h1></div>\n\
             <p class=\"sub\">{why} On your phone, open <b>User Options</b> and choose \
             <b>Pair a new device to this identity</b>, then point its camera at this code. \
             Everything this desktop holds is kept: its conversations, its choices, and \
             what came across before. It presents a new key under the new run.</p>\n\
             <figure class=\"code\">{code_svg}</figure>\n\
             <p class=\"sub\">Both devices must be on the same local network. The code stays \
             valid until this window closes.</p>"
        ),
    )
}

/// **What this desktop is to its identity**, as its home page says it
/// (design §23.3).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Device {
    /// Paired from the phone, presenting a run of `days`.
    Paired {
        /// How long the run lasts.
        days: u64,
        /// Whether the dataset came across, said once on the start that
        /// paired it and not again.
        dataset: Option<bool>,
    },
    /// Restored from the phrase: a signing device, as the phone is.
    Restored,
}

/// **Where this desktop is connected, in one line**: the node it holds a
/// session with first, else the nodes it agreed to and is not reaching,
/// else none.  `attached` is the kernel's sessions, serving node first;
/// `agreed` its agreements with their addresses.
pub fn connection(attached: &[Vec<u8>], agreed: &[(Vec<u8>, Vec<String>)]) -> String {
    let short = |k: &[u8]| -> String { hex(k).chars().take(16).collect() };
    let at = |k: &[u8]| -> String {
        agreed
            .iter()
            .find(|(n, _)| n == k)
            .map(|(_, a)| format!(" at {}", a.join(" ")))
            .unwrap_or_default()
    };
    if let Some(node) = attached.first() {
        return format!("Connected to {}…{}", short(node), at(node));
    }
    match agreed.first() {
        Some((node, _)) => format!(
            "Not connected. {}…{} is tried again at every start.",
            short(node),
            at(node)
        ),
        None => "Not connected to any node.".to_string(),
    }
}

/// **The page that says why the window cannot go on**: no keyring, a
/// state that will not open.  Nothing is offered that would fall back to
/// keeping a secret in a file.
pub fn stopped_page(why: &str) -> String {
    shell(
        "FuerosNet",
        &format!(
            "<h1>This desktop cannot start</h1>\n<pre class=\"bad\">{}</pre>",
            escape(why)
        ),
    )
}

/// A page in the shared look, with the line the shell writes into and the
/// question it asks.
pub(crate) fn shell(title: &str, body: &str) -> String {
    shell_with(title, "standard", body)
}

/// A page in the shared look under the chosen global colour palette
/// (`"standard"` or `"colourblind"`).
pub(crate) fn shell_with(title: &str, palette: &str, body: &str) -> String {
    let attr = if palette == "colourblind" {
        " data-palette=\"colourblind\""
    } else {
        ""
    };
    format!(
        "<!doctype html>\n<html lang=\"en\"{attr}><head><meta charset=\"utf-8\">\n\
         <title>{}</title>\n<link rel=\"stylesheet\" href=\"tokens.css\">\n\
         <style>\n{STYLE}\n</style></head><body>\n{body}\n\
         <div id=\"ask\" class=\"modal\" role=\"dialog\" aria-modal=\"true\" hidden><div class=\"modal-box\">\
         <h3>Confirm</h3><p></p><div class=\"modal-actions\">\
         <button data-yes=\"1\">Yes</button>\
         <button data-yes=\"0\">No</button></div></div></div>\n\
         <div id=\"prd04-modal\" class=\"modal\" hidden><div class=\"modal-box\">\
         <h3>Single patron connection</h3>\
         <p>You are currently connected to FuerosNet through a single patron. This means that \
         your reachability and view of the network flow through a single person and his \
         infrastructure. Consider a second adoption to strengthen your connection to the \
         network as a whole.</p>\
         <p><button id=\"prd04-close\">OK</button></p></div></div>\n\
         <pre id=\"said\"></pre>\n<script>\n{SCRIPT}\n</script></body></html>\n",
        escape(title)
    )
}

/// **The kernel's question, put to the person**: the script that shows it
/// with a yes and a no, whose answer comes back as an `answer` act.
pub fn ask_script(question: &str) -> String {
    format!(
        "(() => {{ const a = document.getElementById('ask'); \
         a.querySelector('p').textContent = {}; a.hidden = false; \
         const yes = a.querySelector('button[data-yes=\"1\"]'); if (yes) yes.focus(); }})();",
        serde_json::Value::String(question.to_string())
    )
}

pub(crate) fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

const STYLE: &str = "body { background: var(--ground); color: var(--ink);\n\
       font: 15px/1.55 var(--sans); margin: 0 auto; padding: 1.5rem; max-width: 46rem }\n\
     h1 { font-size: 1.25rem; font-weight: 600; margin: 0 0 .5rem }\n\
     p.sub { color: var(--sub); margin: 0 0 1rem }\n\
     .mono, pre { font-family: var(--mono) }\n\
     .mono { overflow-wrap: anywhere }\n\
     figure.code { margin: 1.5rem 0; display: flex; flex-direction: column; align-items: center; gap: .6rem }\n\
     figure.code svg { background: #fff; padding: 12px; border-radius: 10px; max-width: 100%; height: auto }\n\
     .pair-addr { margin: 0; font-size: 13px }\n\
     .pair-ifaces { display: flex; flex-wrap: wrap; justify-content: center; gap: 6px }\n\
     button.iface-pill { background: var(--sunken); color: var(--ink); border: 1px solid var(--rule);\n\
       border-radius: 999px; padding: 4px 10px; margin: 0; font: 12px/1.3 var(--mono); cursor: pointer }\n\
     button.iface-pill small { color: var(--muted) }\n\
     button.iface-pill.active { border-color: var(--accent); background: var(--control) }\n\
     h2 { font-size: 1rem; font-weight: 600; margin: 2rem 0 .5rem }\n\
     label { display: block; color: var(--sub); font-size: 13px; margin: .5rem 0 }\n\
     input { display: block; width: 100%; box-sizing: border-box; margin-top: .25rem;\n\
       background: var(--sunken); color: var(--ink); border: 1px solid var(--rule);\n\
       border-radius: 4px; padding: .5rem .6rem; font: 14px/1.5 var(--mono) }\n\
     textarea { width: 100%; box-sizing: border-box; background: var(--sunken); color: var(--ink);\n\
       border: 1px solid var(--rule); border-radius: 4px; padding: .6rem; font: 14px/1.5 var(--mono) }\n\
     #ask { z-index: 50 }\n\
     #ask .modal-box { box-shadow: 0 16px 48px rgba(0,0,0,.45) }\n\
     #ask .modal-box p { color: var(--ink); font-size: 15px; line-height: 1.5; margin: 0 0 1.1rem }\n\
     .modal-actions { display: flex; gap: .5rem; justify-content: flex-end }\n\
     .modal-actions button { margin-right: 0; cursor: pointer }\n\
     button { background: var(--accent); color: var(--on-accent); border: 0;\n\
       border-radius: 4px; padding: .45rem .9rem; margin-right: .5rem; font: inherit }\n\
     button[data-yes=\"0\"] { background: var(--control); color: var(--ink) }\n\
     pre { background: var(--sunken); border-radius: 4px; padding: .6rem .8rem;\n\
       white-space: pre-wrap; font-size: 13px; min-height: 1.5em }\n\
     pre.bad, .bad { color: var(--warn) }\n\
     body:has(#rail) { max-width: none; margin: 0; padding: 0 1.5rem 76px calc(68px + 1.5rem) }\n\
     body:has(header.bar):not(:has(#rail)) { max-width: none; margin: 0; padding: 0 1.5rem 1.5rem }\n\
     #main > p, #main > ul, #main > h2, #main > label, #main > div:not(.cards):not(.cards-wrap),\n\
       body > #said { max-width: 46rem }\n\
     .setup-head { display: flex; align-items: center; gap: 14px; margin-bottom: .5rem }\n\
     .setup-head h1 { margin: 0 }\n\
     img.crown { width: 52px; height: auto; flex: none }\n\
     #rail { position: fixed; top: 0; bottom: 60px; left: 0; width: 68px; box-sizing: border-box;\n\
       overflow-y: auto; scrollbar-width: none; padding: 10px 0; background: var(--rail);\n\
       display: flex; flex-direction: column; align-items: center }\n\
     #rail hr { width: 30px; border: 0; border-top: 1px solid var(--rail-divider); margin: 3px 0 13px }\n\
     a.orb { position: relative; display: block; flex: none; width: 66px; height: 66px;\n\
       margin-bottom: 11px; cursor: pointer; text-decoration: none }\n\
     a.orb svg, a.orb .disc { position: absolute; inset: 0; width: 100%; height: 100% }\n\
     a.orb .disc { display: flex; align-items: center; justify-content: center; border-radius: 50%;\n\
       background: var(--rail-orb); color: var(--rail-ink); font-weight: 700; font-size: 21px; box-sizing: border-box }\n\
     a.orb.dm .disc { font-size: 16px; border: 2px solid var(--rail-ink) }\n\
     a.orb.alert .disc { color: var(--rail-alert); font-size: 26px; font-weight: 800; border: 2px solid var(--rail-alert) }\n\
     a.orb:hover .disc { filter: brightness(1.15) }\n\
     a.orb.here .disc { box-shadow: 0 0 0 2px var(--rail-ink) }\n\
     a.orb sup { position: absolute; top: 0; right: 0; margin: 0; background: var(--rail-count);\n\
       color: var(--rail-ink) }\n\
     #foot { position: fixed; left: 0; right: 0; bottom: 0; height: 60px; box-sizing: border-box;\n\
       display: flex; align-items: center; gap: 10px; padding: 8px 10px; background: var(--sunken) }\n\
     #foot a { cursor: pointer; text-decoration: none; color: var(--rail-ink); background: var(--rail-orb) }\n\
     #foot a.me { flex: none; width: 40px; height: 40px; border-radius: 13px; display: flex;\n\
       align-items: center; justify-content: center; font-weight: 700; font-size: 14px }\n\
     #foot a.plate { flex: 1; display: flex; align-items: center; border-radius: 12px; padding: 10px 12px }\n\
     #foot a.plate b { flex: 1; font-size: 14px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap }\n\
     #foot a.plate small { font-size: 11px }\n\
     #foot a:hover { filter: brightness(1.15) }\n\
     header.bar { display: flex; align-items: center; padding: 14px 0 10px }\n\
     header.bar.pinned { background: var(--rail); color: var(--rail-ink); margin: 0 -1.5rem 1rem;\n\
       padding: 12px 1.5rem; box-shadow: 0 1px 0 var(--rail-divider) }\n\
     header.bar.pinned button.back { color: var(--rail-ink) }\n\
     header.bar h1 { margin: 0; font-size: 19px; font-weight: 700; flex: 1 }\n\
     header.bar h1 a { color: inherit; text-decoration: none; cursor: pointer; display: inline-flex;\n\
       align-items: center; gap: 8px }\n\
     header.bar h1 a .afford { font-size: 15px; color: var(--muted); font-weight: 400 }\n\
     header.bar h1 a:hover .afford { color: var(--accent) }\n\
     button.back { background: none; color: var(--ink); font-size: 26px; line-height: 1;\n\
       padding: 0 14px 2px 0; margin: 0; cursor: pointer }\n\
     button.row { display: block; width: 100%; max-width: 46rem; text-align: left; background: none;\n\
       color: var(--ink); border-radius: 0; padding: 14px 0; margin: 0; border-bottom: 1px solid var(--rule); cursor: pointer }\n\
     button.row span { display: block; font-size: 16px }\n\
     button.row small { display: block; color: var(--sub); font-size: 12px; padding-top: 3px }\n\
     .section-divider { font-size: 13px; font-weight: 700; color: var(--sub); margin: 1.5rem 0 .4rem;\n\
       text-transform: none; letter-spacing: .01em }\n\
     .palette-radios { display: flex; gap: 1rem; margin: .4rem 0 1rem; flex-wrap: wrap }\n\
     .palette-radios label { display: inline-flex; align-items: center; gap: 6px; margin: 0;\n\
       color: var(--ink); font-size: 14px; cursor: pointer }\n\
     .palette-radios input { width: auto; margin: 0; accent-color: var(--accent) }\n\
     .swatch-grid { display: grid; grid-template-columns: repeat(6, minmax(0, 1fr)); gap: 8px;\n\
       max-width: 24rem; margin: .5rem 0 1rem }\n\
     .swatch-tile { height: 34px; border-radius: 8px; border: 2px solid transparent; padding: 0;\n\
       margin: 0; cursor: pointer; position: relative }\n\
     .swatch-tile.active { border-color: var(--ink); box-shadow: 0 0 0 2px var(--ground) inset }\n\
     .node-list { display: flex; flex-direction: column; gap: 8px; max-height: 185px;\n\
       overflow-y: auto; margin: .4rem 0 .75rem; max-width: 46rem }\n\
     .node-block { display: block; width: 100%; text-align: left; background: var(--sunken);\n\
       color: var(--ink); border: 2px solid var(--rule); border-radius: 10px; padding: 10px 12px;\n\
       margin: 0; font: 12px/1.45 var(--mono); cursor: pointer }\n\
     .node-block:hover { background: var(--control) }\n\
     .caution-pinstripe, .danger-pinstripe { display: block; width: 100%; max-width: 46rem;\n\
       text-align: left; color: var(--rail-ink); font-weight: 600; border-radius: 10px;\n\
       padding: 12px 14px; margin: .75rem 0; cursor: pointer; border: 1px solid rgba(195,124,0,.45) }\n\
     .caution-pinstripe { background: repeating-linear-gradient(135deg, #6B4423, #6B4423 12px,\n\
       rgba(195,124,0,.22) 12px, rgba(195,124,0,.22) 14px) }\n\
     .danger-pinstripe { background: repeating-linear-gradient(135deg, #5C2224, #5C2224 12px,\n\
       rgba(195,124,0,.22) 12px, rgba(195,124,0,.22) 14px) }\n\
     .inline-form { display: flex; gap: 8px; align-items: center; max-width: 46rem; margin: .4rem 0 1rem }\n\
     .inline-form input { margin: 0; flex: 1; font-family: var(--sans) }\n\
     .avatar-row { display: flex; align-items: center; gap: 16px; margin: .75rem 0 1rem }\n\
     .avatar-lg { width: 88px; height: 88px; border-radius: 50%; overflow: hidden; flex: none;\n\
       display: flex; align-items: center; justify-content: center; font-size: 30px; font-weight: 700;\n\
       color: var(--rail-ink); background: var(--avatar) }\n\
     .avatar-lg img { width: 100%; height: 100%; object-fit: cover }\n\
     .cards-wrap { max-height: 40vh; overflow-y: auto; padding: 2px 2px 6px; margin: .5rem 0 }\n\
     hr.crown-divider { width: 80%; border: 0; border-top: 1px solid var(--rail-crown-gold);\n\
       margin: 1rem auto }\n\
     a.new-thread { display: flex; align-items: center; gap: 10px; max-width: 46rem;\n\
       background: var(--sunken); border: 1px solid var(--rule); border-radius: 10px;\n\
       padding: 10px 14px; margin: .5rem 0 .85rem; color: var(--ink); text-decoration: none;\n\
       font-weight: 600; font-size: 15px; cursor: pointer }\n\
     a.new-thread:hover { background: var(--control) }\n\
     a.new-thread .carat { font-weight: 800; font-size: 15px }\n\
     .home-backup { margin-top: 1.5rem; padding-top: .75rem; border-top: 1px solid var(--rule) }\n\
     .date-sep { display: flex; align-items: center; gap: 10px; margin: .85rem 0 .45rem;\n\
       color: var(--sub); font-size: 12px }\n\
     .date-sep::before, .date-sep::after { content: \"\"; flex: 1; border-top: 1px solid var(--rule) }\n\
     .link-preview, .resource-card, .file-card { margin-top: .45rem; padding: .55rem .7rem;\n\
       border-radius: 8px; background: rgba(0,0,0,.18); border: 1px solid var(--rule); font-size: 13px }\n\
     .link-preview b, .resource-card b, .file-card b { display: block; color: var(--ink) }\n\
     .link-preview small, .resource-card small, .file-card small { display: block; color: var(--muted) }\n\
     .link-preview img { max-width: 140px; max-height: 90px; border-radius: 6px; margin-top: .35rem; display: block }\n\
     .resource-card button { margin-top: .4rem; font-size: 12px; padding: .25rem .6rem }\n\
     .reactions { display: flex; flex-wrap: wrap; gap: 4px; margin-top: .35rem }\n\
     .react-pill { background: var(--chrome); color: var(--ink); border: 1px solid var(--rule);\n\
       border-radius: 999px; padding: 2px 8px; font-size: 12px; margin: 0; cursor: pointer }\n\
     .react-pill.mine { border-color: var(--accent) }\n\
     .quick-react { opacity: .65; font-size: 12px; background: none; color: var(--muted);\n\
       padding: 1px 5px; margin: 0; cursor: pointer }\n\
     .quick-react:hover { opacity: 1; color: var(--ink) }\n\
     .compose-tools { display: flex; gap: 6px; align-items: center; flex-wrap: wrap; margin: .35rem 0 }\n\
     .emoji-bar { display: flex; flex-wrap: wrap; gap: 4px; padding: 6px; background: var(--sunken);\n\
       border: 1px solid var(--rule); border-radius: 8px; margin-bottom: .4rem }\n\
     .emoji-bar button { background: none; color: var(--ink); padding: 3px 6px; margin: 0;\n\
       font-size: 16px; cursor: pointer }\n\
     .emoji-bar button:hover { background: var(--control) }\n\
     .modal { position: fixed; inset: 0; background: rgba(0,0,0,.6); display: flex;\n\
       align-items: center; justify-content: center; z-index: 40; padding: 1.5rem }\n\
     .modal[hidden] { display: none }\n\
     .modal-box { background: var(--chrome); color: var(--ink); border: 1px solid var(--rule);\n\
       border-radius: 12px; padding: 1.25rem 1.5rem; max-width: 30rem; width: 100% }\n\
     .modal-box h3 { margin: 0 0 .6rem; font-size: 17px }\n\
     .modal-box p { margin: 0 0 1rem; color: var(--muted) }\n\
     ul.rows { list-style: none; padding: 0; margin: 0 }\n\
     i.swatch { display: inline-block; width: 1em; height: 1em; border-radius: 50%;\n\
       vertical-align: -.15em; margin-right: .6em }\n\
     #cost pre { white-space: pre-wrap }\n\
     ul.rows a[data-go] { display: block; padding: .35rem 0; color: var(--ink); cursor: pointer;\n\
       text-decoration: none }\n\
     ul.rows a[data-go]:hover { color: var(--accent) }\n\
     .cards { display: grid; grid-template-columns: repeat(auto-fill, minmax(9rem, 1fr));\n\
       gap: 1rem; margin: 1rem 0 }\n\
     button.card { position: relative; display: flex; flex-direction: column; align-items: center;\n\
       gap: .6rem; background: var(--sunken); color: var(--ink); border: 1px solid var(--rule);\n\
       border-radius: 10px; padding: 1.1rem .75rem .9rem; margin: 0; font-weight: 600;\n\
       cursor: pointer; overflow-wrap: anywhere; text-align: center }\n\
     button.card:hover { background: var(--control) }\n\
     button.card .icon { width: 48px; height: 48px; border-radius: 12px; overflow: hidden;\n\
       display: flex; align-items: center; justify-content: center; background: var(--rail-orb);\n\
       color: var(--rail-ink); font-size: 18px }\n\
     button.card .icon img { width: 100%; height: 100%; object-fit: contain }\n\
     sup { display: inline-block; min-width: 1.1em; margin-left: .35em; padding: 0 .3em;\n\
       border-radius: .6em; background: var(--accent); color: var(--on-accent);\n\
       font-size: 11px; line-height: 1.5; text-align: center; vertical-align: super }\n\
     button.card sup { position: absolute; top: -.5em; right: -.5em; margin: 0 }\n\
     ul.rows small { color: var(--sub) }\n\
     #messages { display: flex; flex-direction: column }\n\
     #messages > :first-child { margin-top: auto }\n\
     body:has(#messages) { height: 100vh; box-sizing: border-box; display: flex;\n\
       flex-direction: column; overflow: hidden; padding-bottom: 1rem }\n\
     body:has(#messages) > * { flex: none }\n\
     body:has(#messages) > #main { flex: 1 1 auto; min-height: 0; display: flex;\n\
       flex-direction: column }\n\
     body:has(#messages) > #main > * { flex: none }\n\
     body:has(#messages) > #main > #messages { flex: 1 1 auto; min-height: 0; overflow-y: auto;\n\
       max-width: none; padding-right: max(0px, calc(100% - 46rem)) }\n\
     .said { align-self: flex-start; margin: .3rem 0; padding: .5rem .75rem; border-radius: 14px;\n\
       background: var(--sunken); max-width: 78%; width: fit-content; box-sizing: border-box }\n\
     .said p { margin: 0; white-space: pre-wrap }\n\
     .said.mine { align-self: flex-end; background: var(--control); border: 2px solid var(--rule) }\n\
     .said small { color: var(--muted) }\n\
     .talks { display: flex; flex-direction: column; gap: 10px; margin: .5rem 0 1rem }\n\
     a.talk { display: flex; align-items: center; gap: 14px; padding: 12px 14px 12px 12px;\n\
       background: var(--sunken); border: 2px solid var(--rule); border-radius: 12px;\n\
       color: var(--ink); text-decoration: none; cursor: pointer }\n\
     a.talk:hover { background: var(--control) }\n\
     a.talk.blocked { opacity: .6 }\n\
     a.talk .lines { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 3px }\n\
     a.talk .lines > span { white-space: nowrap; overflow: hidden; text-overflow: ellipsis }\n\
     a.talk .place { color: var(--muted); font-size: 14px; margin-left: .5em }\n\
     a.talk .place b { color: var(--ink) }\n\
     a.talk small { color: var(--muted); font-size: 13px }\n\
     a.talk sup { margin: 0 }\n\
     sup.muted { background: var(--muted) }\n\
     .who { flex: none; width: 48px; height: 48px; border-radius: 50%; display: flex;\n\
       align-items: center; justify-content: center; overflow: hidden; color: var(--rail-ink);\n\
       font-weight: 700; font-size: 18px; cursor: pointer; user-select: none }\n\
     header.bar .who { width: 40px; height: 40px; margin-right: 12px; font-size: 16px }\n\
     .who img { width: 100%; height: 100%; object-fit: cover }\n\
     #compose { background: var(--ground); padding-top: .5rem }";

const SCRIPT: &str = r#"const post = m => window.ipc.postMessage(JSON.stringify(m));
const say = t => { document.getElementById('said').textContent = t; };
// one listener for the page, since a place's rail and body are redrawn
// under it and anything bound to them would go with them
let opening = null;
document.addEventListener('click', e => {
  // **a person's orb opens their conversation on a click and their options
  // on a double click** [author, 2026-11-23], so the click waits a beat to
  // see which it is
  const w = e.target.closest('[data-person]');
  if (w) {
    clearTimeout(opening);
    const go = w.closest('[data-go]');
    if (go) opening = setTimeout(() => post({ act: 'go', place: go.dataset.go }), 280);
    return;
  }
  const b = e.target.closest('button, a[data-go], a[data-prd04]');
  if (!b) return;
  if (b.dataset.prd04) {
    const m = document.getElementById('prd04-modal');
    if (m) m.hidden = false;
    return;
  }
  if (b.id === 'prd04-close') {
    const m = document.getElementById('prd04-modal');
    if (m) m.hidden = true;
    return;
  }
  if (b.dataset.go) return post({ act: 'go', place: b.dataset.go });
  if (b.dataset.yes) {
    document.getElementById('ask').hidden = true;
    return post({ act: 'answer', yes: b.dataset.yes === '1' });
  }
  if (b.dataset.earlier) return post({ act: 'earlier', peer: b.dataset.earlier });
  if (b.dataset.act) return post({ act: b.dataset.act });
  if (b.dataset.exportBackup) {
    post({ act: 'export-backup' });
    return say('writing encrypted backup…');
  }
  if (b.id === 'save-alias') {
    const f = document.getElementById('default-alias');
    if (!f || !f.value.trim()) return say('enter a display name first');
    post({ act: 'alias', name: f.value.trim() });
    return say('saving display name…');
  }
  if (b.id === 'save-subnet-alias') {
    const f = document.getElementById('subnet-own-alias');
    if (!f || !f.value.trim()) return say('enter an alias first');
    post({ act: 'subnet-alias', subnet: f.dataset.subnet, name: f.value.trim() });
    return say('publishing subnet alias…');
  }
  if (b.id === 'toggle-emoji') {
    const bar = document.getElementById('emoji-bar');
    if (bar) bar.hidden = !bar.hidden;
    return;
  }
  if (b.dataset.emoji) {
    const box = document.getElementById('text') || document.getElementById('board-reply') || document.getElementById('board-text');
    if (box) {
      const start = box.selectionStart ?? box.value.length;
      const end = box.selectionEnd ?? box.value.length;
      box.value = box.value.slice(0, start) + b.dataset.emoji + box.value.slice(end);
      box.focus();
      box.selectionStart = box.selectionEnd = start + b.dataset.emoji.length;
    }
    return;
  }
  if (b.dataset.reactTarget) {
    return post({
      act: 'board-react',
      subnet: b.dataset.subnet,
      thread: b.dataset.thread,
      target: b.dataset.reactTarget,
      emoji: b.dataset.reactEmoji,
      on: b.dataset.reactOn !== '0',
    });
  }
  if (b.dataset.cost) {
    post({ act: 'cost', patron: b.dataset.cost, by: b.dataset.by });
    return say('working out what leaving costs…');
  }
  // **two presses, since it cannot be undone**: the first arms, and the
  // cost on the page is the one the second acts on
  if (b.dataset.leave) {
    if (!b.dataset.armed) {
      b.dataset.armed = '1';
      b.textContent = b.dataset.again;
      return say('This cannot be taken back.');
    }
    b.disabled = true;
    post({ act: 'leave', patron: b.dataset.leave, by: b.dataset.by });
    return say('leaving…');
  }
  if (b.dataset.personSet) {
    const m = { act: 'person', peer: b.dataset.peer, set: b.dataset.personSet };
    if (b.dataset.tint) m.colour = b.dataset.tint;
    return post(m);
  }
  if (b.dataset.colour) return post({ act: 'colour', name: b.dataset.colour });
  if (b.dataset.pool) return post({ act: 'board-pool', bytes: Number(b.dataset.pool) });
  if (b.dataset.pairAgain) return post({ act: 'pair-again' });
  if (b.dataset.pairAt) {
    post({ act: 'pair-at', addr: b.dataset.pairAt });
    return say('switching pairing address…');
  }
  if (b.dataset.focus) return post({ act: 'focus', by: b.dataset.focus });
  if (b.dataset.administer) {
    post({ act: 'administer', by: b.dataset.administer });
    return say('opening a way to the node…');
  }
  if (b.id === 'name') {
    const f = document.getElementById('rename');
    if (!f.value.trim()) return say('type the name first');
    post({ act: 'rename', subnet: f.dataset.subnet, name: f.value });
    return say('publishing…');
  }
  if (b.dataset.open) {
    const m = { act: 'open', resource: b.dataset.open, node: b.dataset.node, by: b.dataset.by, name: b.dataset.name };
    if (b.dataset.path) m.path = b.dataset.path;
    post(m);
    return say('opening ' + b.dataset.name + '…');
  }
  if (b.id === 'restore') {
    const phrase = document.getElementById('phrase');
    if (!phrase.value.trim()) return say('type the phrase first');
    post({ act: 'restore', phrase: phrase.value });
    phrase.value = '';
    return say('restoring…');
  }
  if (b.id === 'connect') {
    const node = document.getElementById('node').value.trim();
    const address = document.getElementById('address').value.trim();
    if (!node || !address) return say('the key and the address, both');
    post({ act: 'attach', node, address });
    return say('connecting to ' + address + '…');
  }
  if (b.id === 'send') send();
  if (b.id === 'board-send') boardReply();
  // **a thread begins with a title, the words, and how far it travels**
  if (b.id === 'board-post') {
    const title = document.getElementById('board-title');
    const text = document.getElementById('board-text');
    if (!title.value.trim() || !text.value.trim()) return say('a title and something to say, both');
    post({
      act: 'board-post', subnet: b.dataset.subnet, title: title.value, text: text.value,
      up: Number(document.getElementById('board-up').value),
      down: Number(document.getElementById('board-down').value),
    });
    return say('posting…');
  }
  if (b.id === 'import') {
    const f = document.getElementById('backup').files[0];
    if (!f) return say('choose the backup file first');
    say('opening ' + f.name + '…');
    f.arrayBuffer().then(buf => {
      const hex = Array.from(new Uint8Array(buf), x => x.toString(16).padStart(2, '0')).join('');
      post({ act: 'backup', data: hex });
    }, err => say('the file did not read: ' + err));
  }
});
function send() {
  const t = document.getElementById('text');
  if (!t.value.trim()) return;
  post({ act: 'send', to: t.dataset.peer, text: t.value });
  t.value = '';
}
function boardReply() {
  const t = document.getElementById('board-reply');
  if (!t.value.trim()) return;
  post({ act: 'board-reply', subnet: t.dataset.subnet, thread: t.dataset.thread, text: t.value });
  t.value = '';
}
// **a double click on the nameplate opens which identity acts** [author,
// 2026-11-23], where the phone presses and holds
// and on a person's orb opens their options
document.addEventListener('dblclick', e => {
  if (e.target.closest('a.plate')) post({ act: 'go', place: 'identities' });
  const w = e.target.closest('[data-person]');
  if (w) {
    clearTimeout(opening);
    post({ act: 'go', place: 'person:' + w.dataset.person });
  }
});
document.addEventListener('change', e => {
  if (e.target && e.target.name === 'palette-mode') {
    post({ act: 'palette', name: e.target.value });
  }
});
document.addEventListener('input', e => {
  if (e.target && e.target.id === 'phrase') {
    const c = document.getElementById('phrase-count');
    if (c) {
      const n = e.target.value.trim() ? e.target.value.trim().split(/\s+/).length : 0;
      c.textContent = n + ' / 24 words';
      c.className = n > 24 ? 'bad' : 'sub';
    }
  }
});
// Enter sends, as a chat's box does; Shift and Enter is a new line
document.addEventListener('keydown', e => {
  if (e.target.id === 'text' && e.key === 'Enter' && !e.shiftKey) { e.preventDefault(); send(); }
  if (e.target.id === 'board-reply' && e.key === 'Enter' && !e.shiftKey) { e.preventDefault(); boardReply(); }
});
// a conversation is the one thing on its page that scrolls, and opens at its newest
const newest = () => { const m = document.getElementById('messages'); if (m) m.scrollTop = m.scrollHeight; };
newest();
if (document.getElementById('text')) document.getElementById('text').focus();"#;

#[cfg(test)]
mod tests {
    use super::*;

    /// **A conversation is the one thing on its page that scrolls**
    /// [author, 2026-11-24]: the bar with the way back stays at the top
    /// and the box at the foot, in a direct thread and a board's alike,
    /// both of which draw their bubbles in `#messages`.
    #[test]
    fn a_conversation_alone_scrolls_between_a_pinned_bar_and_a_pinned_box() {
        let page = shell("t", "<main id=\"main\"><div id=\"messages\"></div></main>");
        // the window does not scroll, and the conversation does
        assert!(page.contains("body:has(#messages) { height: 100vh;"));
        assert!(page.contains("overflow: hidden"));
        assert!(
            page.contains("#main > #messages { flex: 1 1 auto; min-height: 0; overflow-y: auto")
        );
        // the box is laid out beneath it and not floated over it
        assert!(!page.contains("position: sticky"));
        // and it opens at its newest by its own scroll, not the window's
        assert!(page.contains("m.scrollTop = m.scrollHeight"));
        assert!(!page.contains("window.scrollTo"));
    }

    #[test]
    fn what_a_desktop_keeps_reads_back_and_nothing_kept_is_none() {
        let d = std::env::temp_dir().join(format!("rhtn-held-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        crate::platform::create_private(&d).unwrap();
        assert_eq!(Held::load(&d).unwrap(), None);
        let h = Held::Paired(vec![
            PairedIdentity {
                material: vec![1, 2, 0xff],
                run: vec![vec![9; 4], vec![0; 3]],
            },
            PairedIdentity {
                material: vec![7],
                run: vec![vec![1; 2]],
            },
        ]);
        h.keep(&d).unwrap();
        assert_eq!(Held::load(&d).unwrap(), Some(h));
        Held::Restored.keep(&d).unwrap();
        assert_eq!(Held::load(&d).unwrap(), Some(Held::Restored));
        std::fs::write(
            d.join(HELD),
            b"{\"paired\":[{\"material\":\"zz\",\"run\":[]}]}",
        )
        .unwrap();
        assert!(Held::load(&d).is_err(), "a kept file that does not read");
        let _ = std::fs::remove_dir_all(&d);
    }

    // functional: APP-021
    #[test]
    fn the_next_start_pairs_again_where_asked_and_on_a_run_that_does_not_read() {
        let d = std::env::temp_dir().join(format!("rhtn-again-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        crate::platform::create_private(&d).unwrap();
        let unread = [PairedIdentity {
            material: vec![1],
            run: vec![vec![9; 4]],
        }];
        assert!(pairs_again(&d, &unread, 0), "no run to stand on");
        assert!(!pairs_again(&d, &[], 0));
        ask_pair_again(&d).unwrap();
        assert!(pairs_again(&d, &[], 0), "asked");
        paired_again(&d).unwrap();
        assert!(!pairs_again(&d, &[], 0), "the pairing finished");
        paired_again(&d).unwrap();
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn the_scheme_serves_the_pages_files_and_nothing_else() {
        assert_eq!(asset("/tokens.css").unwrap().0, "text/css");
        for f in [
            "fonts/geist.ttf",
            "fonts/geist_italic.ttf",
            "fonts/geist_mono.ttf",
            "fonts/geist_mono_italic.ttf",
        ] {
            assert!(asset(f).unwrap().1.len() > 1000, "{f}");
        }
        for f in ["../Cargo.toml", "/etc/passwd", "fonts/../tokens.css", ""] {
            assert!(asset(f).is_none(), "{f}");
        }
        // every face the stylesheet names is one the scheme serves
        let css = std::str::from_utf8(asset("tokens.css").unwrap().1).unwrap();
        for url in css.split("url(\"").skip(1) {
            let path = url.split('"').next().unwrap();
            assert!(asset(path).is_some(), "{path}");
        }
    }

    #[test]
    fn the_pages_wear_the_shared_look_and_escape_what_they_are_given() {
        let p = pair_page("<svg/>");
        assert!(p.contains("href=\"tokens.css\"") && p.contains("<svg/>"));
        assert!(p.contains("id=\"ask\" class=\"modal\""));
        assert!(stopped_page("<b>no keyring</b>").contains("&lt;b&gt;no keyring"));
        assert!(p.contains("id=\"phrase\"") && p.contains("autocomplete=\"off\""));
        // pairing again shows the code and why, and no phrase
        let (ended, asked) = (
            pair_again_page("<svg/>", true),
            pair_again_page("<svg/>", false),
        );
        assert!(ended.contains("<svg/>") && ended.contains("has ended") && asked.contains("asked"));
        assert!(!ended.contains("id=\"phrase\"") && !asked.contains("id=\"phrase\""));
        assert!(ask_script("Take \"it\"?").contains("\"Take \\\"it\\\"?\""));
    }

    #[test]
    fn the_connection_names_the_session_first_then_the_agreement() {
        let (a, b) = (vec![0x11; 32], vec![0x22; 32]);
        let agreed = vec![(a.clone(), vec!["203.0.113.7:7431".to_string()])];
        assert_eq!(
            connection(std::slice::from_ref(&a), &agreed),
            "Connected to 1111111111111111… at 203.0.113.7:7431"
        );
        assert_eq!(connection(&[b], &agreed), "Connected to 2222222222222222…");
        assert!(connection(&[], &agreed).starts_with("Not connected. 1111"));
        assert_eq!(connection(&[], &[]), "Not connected to any node.");
    }
}
