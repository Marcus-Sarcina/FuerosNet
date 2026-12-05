//! **A resource's page, framed: what every shell's frame agrees on**
//! (`light-client-requirements.md` §8) [author, 2026-11-15].
//!
//! The engines differ — the phone frames a page in an engine it ships and
//! reaches through a proxy of its own, the desktop in the system's under a
//! scheme it registers — and so does how each keeps a page to its origin.
//! What is the same on both, and is here, is everything that is not the
//! engine: the name an origin's one label carries, the methods a frame
//! carries and the paths it refuses, the headers that say why nothing was
//! carried, the words a delivery status is said in, and the sheet a page
//! is drawn beneath. Each shell writes its own scheme round the label.

use sha2::{Digest, Sha256};

/// How many bytes of the digest an origin's one label carries: 62
/// characters, and a label holds 63.
pub const LABEL: usize = 31;

/// **The largest request or response body a frame carries** (`wire-format.md`
/// §11): 16 MiB, shared by every shell so desktop and mobile enforce the same
/// bound [author, 2026-11-29].
pub const MAX_BODY: usize = 16 * 1024 * 1024;

/// [`MAX_BODY`], exported for shells above the FFI boundary.
#[cfg_attr(feature = "ffi", uniffi::export(name = "frame_max_body"))]
pub fn max_body() -> u64 {
    MAX_BODY as u64
}

/// The methods a frame carries.
pub const METHODS: [&str; 5] = ["GET", "POST", "PUT", "PATCH", "DELETE"];

/// The header naming why the kernel carried nothing, as `rhtn.request`
/// reads it: percent-encoded, since a reason is not always ASCII.
pub const CARRIED: &str = "rhtn-carried";

/// The header marking an answer whose type was not declared.
pub const UNDECLARED: &str = "rhtn-undeclared";

/// The names a frame's carrier and its page's `rhtn.request` share.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct Names {
    /// [`METHODS`].
    pub methods: Vec<String>,
    /// [`CARRIED`].
    pub carried: String,
    /// [`UNDECLARED`].
    pub undeclared: String,
}

/// The names a frame's carrier and its page's `rhtn.request` share.
#[cfg_attr(feature = "ffi", uniffi::export(name = "frame_names"))]
pub fn names() -> Names {
    Names {
        methods: METHODS.iter().map(|m| (*m).to_string()).collect(),
        carried: CARRIED.into(),
        undeclared: UNDECLARED.into(),
    }
}

/// Why an origin cannot be minted.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", derive(uniffi::Error))]
pub enum Unmintable {
    /// What was given for the identity is not one.
    Identity,
    /// What was given for the resource is not one.
    Resource,
}

impl std::fmt::Display for Unmintable {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Unmintable::Identity => "an identity is 64 hex digits",
            Unmintable::Resource => "a resource is 64 hex digits",
        })
    }
}

impl std::error::Error for Unmintable {}

/// **The one label a resource's origin goes by, as one identity opens it**
/// [author, 2026-11-26]: a digest of the identity and the resource, so the
/// page reads neither from its own address, and one per pair, so what a
/// page stored as one identity is not there as another. Case does not
/// matter in what is given.
#[cfg_attr(feature = "ffi", uniffi::export(name = "frame_label"))]
pub fn label(by: String, resource: String) -> Result<String, Unmintable> {
    let (who, what) = (by.to_ascii_lowercase(), resource.to_ascii_lowercase());
    let keyhash = |hex: &str| hex.len() == 64 && hex.bytes().all(|b| b.is_ascii_hexdigit());
    if !keyhash(&who) {
        return Err(Unmintable::Identity);
    }
    if !keyhash(&what) {
        return Err(Unmintable::Resource);
    }
    let digest = Sha256::digest(format!("{who} {what}").as_bytes());
    Ok(digest[..LABEL].iter().map(|b| format!("{b:02x}")).collect())
}

/// **Why a frame does not carry a request**, or nothing where it does: one
/// of [`METHODS`], to a path rooted on the resource and not under
/// `/.rhtn/`, which is the node's own and never a page's
/// (`resource-requirements.md` §3.3).
#[cfg_attr(feature = "ffi", uniffi::export(name = "frame_refused"))]
pub fn refused(method: String, path: String) -> Option<String> {
    if !METHODS.contains(&method.as_str()) {
        return Some(format!("a method this frame does not carry: {method}"));
    }
    if !path.starts_with('/') || path == "/.rhtn" || path.starts_with("/.rhtn/") {
        return Some("a path is rooted on this resource and not under /.rhtn/".into());
    }
    None
}

/// **Percent-encoding for a header value**, as `decodeURIComponent` reads
/// it: unreserved bytes, the space and the colon as they are, every other
/// byte as `%XX`.
#[cfg_attr(feature = "ffi", uniffi::export(name = "frame_escape"))]
pub fn escape(s: String) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' | b' ' | b':' => {
                (b as char).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}

/// What the delivery status of `wire-format.md` §11.1 says.
#[cfg_attr(feature = "ffi", uniffi::export(name = "frame_delivery"))]
pub fn delivery(status: u64) -> String {
    match status {
        0 => "delivered".into(),
        1 => "refused".into(),
        2 => "the resource is unavailable".into(),
        3 => "the request was malformed".into(),
        4 => "no subtree acknowledgment covers you".into(),
        5 => "no role of yours matches".into(),
        n => format!("status {n}"),
    }
}

/// **Why an answer carried no page**, where it did not: not delivered, not
/// readable, or nothing. `unreadable` is what the kernel said where it
/// could not read the answer.
#[cfg_attr(feature = "ffi", uniffi::export(name = "frame_undelivered"))]
pub fn undelivered(status: u64, unreadable: Option<String>, paged: bool) -> Option<String> {
    if status != 0 {
        return Some(format!("not delivered: {}", delivery(status)));
    }
    if let Some(why) = unreadable {
        return Some(format!("the answer could not be read: {why}"));
    }
    (!paged).then(|| "the resource answered with nothing".to_string())
}

/// The ground a framed page is drawn on.
pub const GROUND: &str = "#1C1F24";
/// Its text.
pub const INK: &str = "#E8EAED";
/// What is said beside it.
pub const MUTED: &str = "#9AA1AA";
/// Its rules.
pub const RULE: &str = "#23272E";
/// Its links.
pub const ACCENT: &str = "#5FB3A1";

/// **This client's sheet, which the page's own rules override**: every
/// selector is a bare element, so anything the resource styles for itself
/// wins on specificity alone, and nothing is `!important`.
#[cfg_attr(feature = "ffi", uniffi::export(name = "frame_sheet"))]
pub fn sheet() -> String {
    [
        format!("html{{color-scheme:dark;background:{GROUND};color:{INK};-webkit-text-size-adjust:100%}}"),
        "body{margin:0;padding:16px;font:15px/1.5 -apple-system,Roboto,'Helvetica Neue',Arial,sans-serif}".into(),
        "h1{font-size:21px;margin:0 0 10px}".into(),
        "h2{font-size:17px;margin:18px 0 8px}".into(),
        "h3{font-size:15px;margin:16px 0 6px}".into(),
        "p,ul,ol,dl,blockquote,pre,table{margin:0 0 12px}".into(),
        format!("a{{color:{ACCENT}}}"),
        format!("small,figcaption{{color:{MUTED}}}"),
        format!("hr{{border:0;border-top:1px solid {RULE};margin:16px 0}}"),
        "table{border-collapse:collapse;width:100%}".into(),
        format!("th,td{{border-bottom:1px solid {RULE};padding:8px 6px;text-align:left}}"),
        format!("th{{color:{MUTED};font-weight:600;font-size:13px}}"),
        "pre,code,kbd{font-family:'Roboto Mono',monospace;font-size:13px}".into(),
        "pre{overflow-x:auto;background:#15171A;padding:10px;border-radius:8px}".into(),
        "img,video,canvas,svg{max-width:100%;height:auto}".into(),
        format!(
            "input,select,textarea,button{{font:inherit;color:{INK};background:#15171A;border:1px solid #3A3F47;border-radius:8px;padding:9px 10px}}"
        ),
        "button{background:#2E3540;min-height:44px}".into(),
        format!("blockquote{{border-left:2px solid {RULE};padding-left:11px;color:{MUTED}}}"),
    ]
    .join("\n")
}

/// **The page as the frame loads it**: this client's sheet, then the
/// resource's own markup unaltered. The markup is not rewritten: a client
/// that edited somebody else's document to make it safe would be asserting
/// it understood the document. Where the resource already sent a complete
/// HTML document (`<!doctype` or `<html`), the viewport meta and default
/// sheet are inserted at the start of its `<head>` (or right after its
/// opening `<html>` tag) so the document is not double-wrapped.
#[cfg_attr(feature = "ffi", uniffi::export(name = "frame_styled"))]
pub fn styled(markup: String) -> String {
    let head_bits = format!(
        "<meta name=\"viewport\" content=\"width=device-width,initial-scale=1\"><style>{}</style>",
        sheet()
    );
    let trimmed = markup.trim_start();
    let lower = trimmed.to_ascii_lowercase();
    if lower.starts_with("<!doctype") || lower.starts_with("<html") {
        let lower_full = markup.to_ascii_lowercase();
        if let Some(head_pos) = find_tag_end(&lower_full, "<head") {
            let mut out = String::with_capacity(markup.len() + head_bits.len());
            out.push_str(&markup[..head_pos]);
            out.push_str(&head_bits);
            out.push_str(&markup[head_pos..]);
            return out;
        }
        if let Some(html_pos) = find_tag_end(&lower_full, "<html") {
            let mut out = String::with_capacity(markup.len() + head_bits.len() + 13);
            out.push_str(&markup[..html_pos]);
            out.push_str("<head>");
            out.push_str(&head_bits);
            out.push_str("</head>");
            out.push_str(&markup[html_pos..]);
            return out;
        }
    }
    format!("<!doctype html><html><head>{head_bits}</head><body>{markup}</body></html>")
}

/// Byte offset immediately after the closing `>` of the first tag matching
/// `prefix` (e.g. `"<head"` or `"<html"`) followed by whitespace, `>`, or `/`.
fn find_tag_end(lower: &str, prefix: &str) -> Option<usize> {
    let mut from = 0;
    while let Some(rel) = lower[from..].find(prefix) {
        let idx = from + rel;
        let next = lower.as_bytes().get(idx + prefix.len()).copied();
        if matches!(next, Some(b'>' | b' ' | b'\t' | b'\r' | b'\n' | b'/')) {
            if let Some(close) = lower[idx..].find('>') {
                return Some(idx + close + 1);
            }
            return None;
        }
        from = idx + prefix.len();
    }
    None
}

// ------------------------------------------------- what an answer shows

pub use rhtn_model::{PageShape, ResourceAnswer, ResourcePage, UtilityAsk};

/// **What the frame says it is**, beneath the page: what the page reaches,
/// and whether its code runs.
#[cfg_attr(feature = "ffi", uniffi::export(name = "frame_says"))]
pub fn says(script: bool) -> String {
    if script {
        "The resource's own page, in a frame of its own: it reaches this resource and nothing \
         else, keeps its own storage, and runs its code, as you allowed."
            .into()
    } else {
        "The resource's own page, in a frame of its own: it reaches this resource and nothing \
         else, runs no code, and reaches nothing of yours."
            .into()
    }
}

/// **The question a page that runs code is put with**, once per resource
/// [author, 2026-11-15].
#[cfg_attr(feature = "ffi", uniffi::export(name = "frame_script_asks"))]
pub fn script_asks() -> String {
    "This resource's pages run their own code. In this frame, code reaches the resource it \
     came from and nothing else — not this app, not your files, not another resource — and \
     keeps storage of its own on this device. Allow it for this resource? You can forget the \
     resource later."
        .into()
}

/// Where a page came from, beneath it: the start of the resource's and the
/// node's keys, each as hex.
#[cfg_attr(feature = "ffi", uniffi::export(name = "frame_provenance"))]
pub fn provenance(resource: String, node: String) -> String {
    let start = |hex: &str| -> String { hex.chars().take(12).collect() };
    format!("served for {}… by {}…", start(&resource), start(&node))
}

/// **What a resource's ask is, put to the person** (§8.1): what it asks
/// for, what it says it is for and how long it keeps it, in its own words,
/// and what giving it does and does not do.
#[cfg_attr(feature = "ffi", uniffi::export(name = "frame_asking"))]
pub fn asking(a: UtilityAsk) -> String {
    let what = match a.utility.as_str() {
        "scan" => "a document scanned with the camera".to_string(),
        "capture" => "a photograph or video taken now, with the time it was taken and a claim, \
                      signed by this device, that it took it"
            .to_string(),
        "location" => format!(
            "your place, as a geohash of {} characters, sent once",
            a.precision.unwrap_or(0)
        ),
        "check-in" => "a check-in: that you are at a place, read from a tag there".to_string(),
        "tag" => "a tag read: the code on a thing".to_string(),
        "sign" => format!(
            "a signature over {} bytes it supplied, under this device's key for it",
            a.payload.as_ref().map_or(0, Vec::len)
        ),
        "live" => format!(
            "a live audio/video session of {} seconds",
            a.seconds.unwrap_or(0)
        ),
        "notify" => "standing permission to show you its notifications".to_string(),
        "export" => "a copy of what it holds, handed to you as a file".to_string(),
        "import" => "a file you pick, handed to it".to_string(),
        other => other.to_string(),
    };
    format!(
        "This resource asks for {what}.\n\n\
         It says it is for: \u{201c}{}\u{201d}\n\
         It says it keeps it: \u{201c}{}\u{201d}\n\n\
         Those are its words, not promises this app can hold it to. What you give goes back to \
         this resource and nowhere else, through the node that served it, as something you \
         submitted. Your network identity is not in it: a claim is signed under a key made for \
         this resource alone. Declining is an answer it sees.",
        a.purpose, a.retention
    )
}

/// **What an answer that is not shown is, said to the person**: its
/// declared type and its size. It is not guessed at.
#[cfg_attr(feature = "ffi", uniffi::export(name = "frame_said"))]
pub fn said(page: ResourcePage) -> String {
    let what = page.media.as_deref().unwrap_or("nothing");
    format!(
        "The resource answered with {what}, {} bytes, which this app does not display. It is \
         not guessed at: the declared type decides, and a body read to find out what it is \
         arrives as something you did not agree to see.",
        page.body.len()
    )
}

/// What a first answer comes to on the screen.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", derive(uniffi::Enum))]
pub enum Showing {
    /// A page, for the frame: drawn beneath this client's sheet.
    Page {
        /// The page as the frame loads it.
        html: String,
        /// What the resource sent.
        page: ResourcePage,
    },
    /// Text, which takes no frame.
    Text {
        /// It.
        text: String,
    },
    /// Nothing shown, and why.
    Said {
        /// The words.
        why: String,
    },
    /// A question the resource asked of this client.
    Ask {
        /// The ask.
        ask: UtilityAsk,
    },
}

/// **What a first answer comes to on the screen**, every case said: not
/// carried, not delivered, not readable, an ask, nothing, a page, text, or
/// something named and not shown.
#[cfg_attr(feature = "ffi", uniffi::export(name = "frame_showing"))]
pub fn showing(answer: Option<ResourceAnswer>) -> Showing {
    let said_ = |why: String| Showing::Said { why };
    let Some(a) = answer else {
        return said_("The kernel did not carry the request.".into());
    };
    if a.status != 0 {
        return said_(format!("Not delivered: {}.", delivery(a.status)));
    }
    if let Some(why) = a.unreadable {
        return said_(format!(
            "The resource answered, and the answer could not be read: {why}. Nothing of it is \
             shown rather than some of it."
        ));
    }
    if let Some(ask) = a.ask {
        return Showing::Ask { ask };
    }
    let Some(page) = a.page else {
        return said_("The resource answered with nothing.".into());
    };
    match page.shape {
        PageShape::Page => Showing::Page {
            html: styled(String::from_utf8_lossy(&page.body).into_owned()),
            page,
        },
        PageShape::Text => Showing::Text {
            text: String::from_utf8_lossy(&page.body).into_owned(),
        },
        PageShape::Other => said_(said(page)),
    }
}

/// **Whether a page's code runs**: never where it does not declare that it
/// runs any; otherwise what the person said, and nothing where they have
/// not been asked yet, which is the question to put.
#[cfg_attr(feature = "ffi", uniffi::export(name = "frame_runs"))]
pub fn runs(page: ResourcePage, allowed: Option<bool>) -> Option<bool> {
    if page.runs_script {
        allowed
    } else {
        Some(false)
    }
}

/// **The status an engine is given for an answer**: a redirect is not
/// followed, so it is shown as the page it is; anything outside HTTP's
/// range is a gateway's failure.
#[cfg_attr(feature = "ffi", uniffi::export(name = "frame_engine_status"))]
pub fn engine_status(http: u32) -> u32 {
    match http {
        300..=399 => 200,
        100..=599 => http,
        _ => 502,
    }
}

/// Where a frame will go, as a decision rather than a side-effect.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", derive(uniffi::Enum))]
pub enum FrameGoing {
    /// One of the instance's own acts, which the screen carries out.
    Act,
    /// Inside the origin: the frame goes.
    Inside,
    /// Anywhere else: the frame does not go.
    Refuse,
}

fn inside(origin: &str, going: &str) -> bool {
    going == origin || going.starts_with(&format!("{origin}/"))
}

/// **Where a node's frame will go** (PRD-12; `infra-client-requirements.md`
/// §8.3): an act it bounces is carried out, a load inside its origin goes,
/// and nothing else does.
#[cfg_attr(feature = "ffi", uniffi::export(name = "frame_node_going"))]
pub fn node_going(origin: String, going: String, bounced: bool) -> FrameGoing {
    if bounced {
        FrameGoing::Act
    } else if inside(&origin, &going) {
        FrameGoing::Inside
    } else {
        FrameGoing::Refuse
    }
}

/// **Where a resource's frame will go**: inside its origin, and nowhere
/// else.
#[cfg_attr(feature = "ffi", uniffi::export(name = "frame_resource_going"))]
pub fn resource_going(origin: String, going: String) -> FrameGoing {
    if inside(&origin, &going) {
        FrameGoing::Inside
    } else {
        FrameGoing::Refuse
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_origin_is_one_label_per_identity_and_resource_whatever_the_case() {
        let (me, other, a, b) = (
            "e".repeat(64),
            "f".repeat(64),
            "a".repeat(64),
            "b".repeat(64),
        );
        let one = label(me.clone(), a.clone()).unwrap();
        assert_eq!(one.len(), 62);
        assert!(
            one.bytes()
                .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
        );
        assert_eq!(one, label(me.to_uppercase(), a.to_uppercase()).unwrap());
        assert_ne!(one, label(me.clone(), b.clone()).unwrap());
        assert_ne!(one, label(other, a.clone()).unwrap());
        assert_ne!(one, label(a.clone(), me.clone()).unwrap());
        // the digest of the two, space between, as both shells minted it
        assert_eq!(label("0".repeat(64), "1".repeat(64)).unwrap(), {
            let d = Sha256::digest(format!("{} {}", "0".repeat(64), "1".repeat(64)));
            d[..31]
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect::<String>()
        });
        assert_eq!(label("ab".into(), a.clone()), Err(Unmintable::Identity));
        assert_eq!(label(me.clone(), "g".repeat(64)), Err(Unmintable::Resource));
        assert_eq!(
            Unmintable::Identity.to_string(),
            "an identity is 64 hex digits"
        );
        assert_eq!(
            Unmintable::Resource.to_string(),
            "a resource is 64 hex digits"
        );
    }

    #[test]
    fn a_frame_carries_five_methods_to_the_resources_own_paths() {
        for m in METHODS {
            assert_eq!(refused(m.into(), "/".into()), None);
        }
        for m in ["HEAD", "OPTIONS", "TRACE", "CONNECT"] {
            assert_eq!(
                refused(m.into(), "/".into()),
                Some(format!("a method this frame does not carry: {m}"))
            );
        }
        let rooted = Some("a path is rooted on this resource and not under /.rhtn/".to_string());
        assert_eq!(refused("GET".into(), "/.rhtn/relationships".into()), rooted);
        assert_eq!(refused("GET".into(), "relative".into()), rooted);
        assert_eq!(refused("GET".into(), "/.rhtnx".into()), None);
    }

    #[test]
    fn why_nothing_was_carried_is_said_in_words_a_page_can_read() {
        assert_eq!(escape("a b:c/dé".into()), "a b:c%2Fd%C3%A9");
        assert_eq!(delivery(0), "delivered");
        assert_eq!(delivery(5), "no role of yours matches");
        assert_eq!(delivery(9), "status 9");
        // a status past what a 32-bit number holds is named as itself
        assert_eq!(delivery(1 << 32), "status 4294967296");
        assert_eq!(
            undelivered(2, None, true).as_deref(),
            Some("not delivered: the resource is unavailable")
        );
        assert_eq!(
            undelivered(0, Some("no body".into()), true).as_deref(),
            Some("the answer could not be read: no body")
        );
        assert_eq!(
            undelivered(0, None, false).as_deref(),
            Some("the resource answered with nothing")
        );
        assert_eq!(undelivered(0, None, true), None);
    }

    fn page(shape: PageShape, media: Option<&str>, body: &str, runs: bool) -> ResourcePage {
        ResourcePage {
            http_status: 200,
            media: media.map(str::to_owned),
            charset: None,
            shape,
            policy: None,
            runs_script: runs,
            body: body.as_bytes().to_vec(),
        }
    }

    fn answer(status: u64, page: Option<ResourcePage>) -> ResourceAnswer {
        ResourceAnswer {
            status,
            page,
            unreadable: None,
            ask: None,
        }
    }

    fn ask(utility: &str) -> UtilityAsk {
        UtilityAsk {
            id: 7,
            utility: utility.into(),
            purpose: "the shop".into(),
            retention: "a day".into(),
            resource: [1; 32],
            node: [2; 32],
            payload: Some(vec![0; 9]),
            precision: Some(6),
            media: vec![],
            channel: None,
            seconds: Some(30),
        }
    }

    #[test]
    fn an_answer_is_shown_as_what_it_declares_and_every_other_case_is_said() {
        let html = page(PageShape::Page, Some("text/html"), "<p>hi</p>", false);
        let Showing::Page {
            html: drawn,
            page: kept,
        } = showing(Some(answer(0, Some(html.clone()))))
        else {
            panic!("a page is framed");
        };
        assert_eq!(drawn, styled("<p>hi</p>".into()));
        assert_eq!(kept, html);
        assert_eq!(
            showing(Some(answer(
                0,
                Some(page(PageShape::Text, Some("text/plain"), "plain", false))
            ))),
            Showing::Text {
                text: "plain".into()
            }
        );
        let said_ = |a: Option<ResourceAnswer>| match showing(a) {
            Showing::Said { why } => why,
            other => panic!("shown: {other:?}"),
        };
        assert_eq!(
            said_(Some(answer(
                0,
                Some(page(
                    PageShape::Other,
                    Some("application/pdf"),
                    "%PDF",
                    false
                ))
            ))),
            "The resource answered with application/pdf, 4 bytes, which this app does not \
             display. It is not guessed at: the declared type decides, and a body read to find \
             out what it is arrives as something you did not agree to see."
        );
        assert!(
            said_(Some(answer(
                0,
                Some(page(PageShape::Other, None, "", false))
            )))
            .starts_with("The resource answered with nothing, 0 bytes,")
        );
        assert_eq!(said_(None), "The kernel did not carry the request.");
        assert_eq!(
            said_(Some(answer(2, None))),
            "Not delivered: the resource is unavailable."
        );
        // a status past 32 bits is not read as delivered
        assert_eq!(
            said_(Some(answer(1 << 32, None))),
            "Not delivered: status 4294967296."
        );
        assert_eq!(
            said_(Some(answer(0, None))),
            "The resource answered with nothing."
        );
        let mut unread = answer(0, Some(html));
        unread.unreadable = Some("no body".into());
        assert_eq!(
            said_(Some(unread)),
            "The resource answered, and the answer could not be read: no body. Nothing of it is \
             shown rather than some of it."
        );
        // an ask is put, whatever else came
        let mut asked = answer(0, None);
        asked.ask = Some(ask("scan"));
        assert_eq!(showing(Some(asked)), Showing::Ask { ask: ask("scan") });
    }

    #[test]
    fn a_pages_code_runs_only_where_it_declares_it_and_the_person_said_so() {
        let declares = page(PageShape::Page, Some("text/html"), "", true);
        let silent = page(PageShape::Page, Some("text/html"), "", false);
        assert_eq!(runs(silent.clone(), Some(true)), Some(false));
        assert_eq!(runs(silent, None), Some(false));
        assert_eq!(runs(declares.clone(), Some(true)), Some(true));
        assert_eq!(runs(declares.clone(), Some(false)), Some(false));
        assert_eq!(
            runs(declares, None),
            None,
            "not asked yet: the question is put"
        );
        assert!(says(true).contains("runs its code, as you allowed"));
        assert!(says(false).contains("runs no code"));
        assert!(script_asks().ends_with("You can forget the resource later."));
        assert_eq!(
            provenance("ab".repeat(32), "cd".repeat(32)),
            "served for abababababab… by cdcdcdcdcdcd…"
        );
    }

    #[test]
    fn an_ask_is_put_in_the_resources_words_and_says_what_giving_does() {
        let said_ = asking(ask("location"));
        assert!(said_.starts_with(
            "This resource asks for your place, as a geohash of 6 characters, sent once.\n\n"
        ));
        assert!(said_.contains("It says it is for: \u{201c}the shop\u{201d}\n"));
        assert!(said_.contains("It says it keeps it: \u{201c}a day\u{201d}\n\n"));
        assert!(said_.ends_with("Declining is an answer it sees."));
        assert!(asking(ask("sign")).contains("a signature over 9 bytes it supplied"));
        assert!(asking(ask("live")).contains("a live audio/video session of 30 seconds"));
        assert!(asking(ask("teleport")).starts_with("This resource asks for teleport."));
    }

    #[test]
    fn a_frame_goes_inside_its_origin_and_nowhere_else() {
        let origin = "http://abc.localhost".to_string();
        let to = |s: &str| s.to_string();
        assert_eq!(
            resource_going(origin.clone(), to("http://abc.localhost")),
            FrameGoing::Inside
        );
        assert_eq!(
            resource_going(origin.clone(), to("http://abc.localhost/a?b")),
            FrameGoing::Inside
        );
        assert_eq!(
            resource_going(origin.clone(), to("http://abc.localhostx")),
            FrameGoing::Refuse
        );
        assert_eq!(
            resource_going(origin.clone(), to("https://elsewhere/")),
            FrameGoing::Refuse
        );
        assert_eq!(
            node_going(origin.clone(), to("rhtn-act:reload"), true),
            FrameGoing::Act
        );
        assert_eq!(
            node_going(origin.clone(), to("http://abc.localhost/x"), false),
            FrameGoing::Inside
        );
        assert_eq!(
            node_going(origin, to("file:///etc/hosts"), false),
            FrameGoing::Refuse
        );
        assert_eq!(engine_status(302), 200);
        assert_eq!(engine_status(404), 404);
        assert_eq!(engine_status(42), 502);
        assert_eq!(engine_status(700), 502);
    }

    #[test]
    fn the_sheet_comes_first_and_every_rule_yields_to_the_pages() {
        let out = styled("<style>p{color:red}</style><p>hi</p>".into());
        assert!(out.find(&sheet()).unwrap() < out.find("p{color:red}").unwrap());
        assert!(out.ends_with("<body><style>p{color:red}</style><p>hi</p></body></html>"));
        let s = sheet();
        assert!(
            !s.contains("!important"),
            "!important would win over the page"
        );
        for rule in s.lines() {
            let selectors = rule.split('{').next().unwrap();
            assert!(
                !selectors.contains(['.', '#', '[', ':']),
                "a rule names more than an element: {rule}"
            );
        }
        // complete HTML documents receive the sheet inside <head> without double-wrapping
        let full = styled("<!DOCTYPE html><html><head><style>p{color:blue}</style></head><body><p>ok</p></body></html>".into());
        assert_eq!(full.matches("<html").count(), 1);
        assert_eq!(full.matches("<body").count(), 1);
        assert!(full.find(&sheet()).unwrap() < full.find("p{color:blue}").unwrap());
        assert!(refused("GET".into(), "/.rhtn".into()).is_some());
        assert_eq!(s.lines().count(), 18);
    }
}
