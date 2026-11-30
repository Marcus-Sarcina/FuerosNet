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
    if !path.starts_with('/') || path.starts_with("/.rhtn/") {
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
        4 => "no subtree acknowledgement covers you".into(),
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
        format!("html{{background:{GROUND};color:{INK};-webkit-text-size-adjust:100%}}"),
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
/// it understood the document.
#[cfg_attr(feature = "ffi", uniffi::export(name = "frame_styled"))]
pub fn styled(markup: String) -> String {
    format!(
        "<!doctype html><html><head><meta name=\"viewport\" \
         content=\"width=device-width,initial-scale=1\"><style>{}</style></head>\
         <body>{markup}</body></html>",
        sheet()
    )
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
        assert_eq!(s.lines().count(), 18);
    }
}
