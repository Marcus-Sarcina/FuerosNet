//! **A resource's web view, as the engine is told to build it** (`frame`):
//! the one definition the window and the engine check
//! (`examples/frame_check.rs`) both build, so the check cannot pass while
//! the window drifts — the phone's `Frames.resource` argument.
//!
//! What is here is the engine's side alone. What a request carries, and
//! where to, is the [`Carrier`]'s: the kernel's in the window, a canned
//! resource in the check.

use crate::frame;
use std::sync::{Arc, Mutex};
use wry::WebViewBuilder;
use wry::http::{Response, StatusCode};

/// **What carries one request to the resource**: its method, its rooted
/// path, its body's declared type, the body, and whether it is the page
/// moving to its answer ([`frame::navigating`]), to the answer the engine
/// is given. Called off the drawing thread, and may wait.
pub type Carrier =
    Arc<dyn Fn(&str, &str, Option<&str>, &[u8], bool) -> frame::Served + Send + Sync>;

/// **Where the engine is sent with everything it would fetch for itself:
/// a port of this machine that nothing may listen on**, as the phone's
/// frame is (`Frames.NOWHERE`).
pub const NOWHERE: (&str, &str) = ("127.0.0.1", "1");

/// **A resource's web view**, in `context`: its origin's scheme answered
/// by `carry` and nothing else, `first` served to the first `GET /` where
/// it is in hand, a navigation anywhere else not followed and `refused`
/// called, no window it could open and no download it could start, and
/// `rhtn.request` published only where `allowed`.
///
/// **And nothing the engine would fetch for itself leaves this machine**
/// ([`NOWHERE`]): a page's markup can ask the engine to open a connection
/// ahead of use, which is no request and is offered to no handler here,
/// and it reached a listener outside [found 2026-11-25, WebKitGTK]. The
/// scheme above is answered before any proxy is consulted.
pub fn builder<'a>(
    context: &'a mut wry::WebContext,
    origin: &str,
    first: Option<frame::Served>,
    allowed: bool,
    carry: Carrier,
    refused: impl Fn() + 'static,
) -> WebViewBuilder<'a> {
    let first = Arc::new(Mutex::new(first));
    let (serving, inside) = (origin.to_string(), origin.to_string());
    let b = WebViewBuilder::new_with_web_context(context)
        .with_asynchronous_custom_protocol(frame::SCHEME.into(), move |_, request, responder| {
            if !frame::inside(&serving, &request.uri().to_string()) {
                return responder.respond(response(frame::nothing()));
            }
            let path = request
                .uri()
                .path_and_query()
                .map_or("/".to_string(), |p| p.as_str().to_string());
            let method = request.method().as_str().to_string();
            if let Err(why) = frame::carried(&method, &path) {
                return responder.respond(response(frame::not_carried(&why)));
            }
            let range = request
                .headers()
                .get("range")
                .and_then(|v| v.to_str().ok())
                .map(String::from);
            if method == "GET"
                && path == "/"
                && let Some(s) = first.lock().unwrap().take()
            {
                return responder.respond(response(frame::slice_range(s, range.as_deref())));
            }
            let media = request
                .headers()
                .get("content-type")
                .and_then(|v| v.to_str().ok())
                .map(String::from);
            let document = frame::navigating(
                request
                    .headers()
                    .get("accept")
                    .and_then(|v| v.to_str().ok()),
            );
            let body = request.body().clone();
            if body.len() > frame::MAX_BODY {
                return responder.respond(response(frame::not_carried(
                    "the request body is larger than this frame carries",
                )));
            }
            let carry = carry.clone();
            // **off the drawing thread**: the kernel and the network are
            // never on it, and the engine waits for its answer meanwhile
            std::thread::spawn(move || {
                responder.respond(response(frame::slice_range(
                    carry(&method, &path, media.as_deref(), &body, document),
                    range.as_deref(),
                )));
            });
        })
        .with_navigation_handler(move |url| {
            let going = frame::inside(&inside, &url);
            if !going {
                refused();
            }
            going
        })
        .with_proxy_config(wry::ProxyConfig::Http(wry::ProxyEndpoint {
            host: NOWHERE.0.into(),
            port: NOWHERE.1.into(),
        }))
        .with_new_window_req_handler(|_, _| wry::NewWindowResponse::Deny)
        .with_download_started_handler(|_, _| false)
        // **the inspector, for whoever is writing the page**, in a
        // field-test build alone
        .with_devtools(cfg!(feature = "fieldtest"))
        .with_url(format!("{origin}/"));
    if allowed {
        b.with_initialization_script(frame::bridge(origin))
    } else {
        b
    }
}

/// **Harden the constructed web view at the engine level** (`light-client-requirements.md` §8):
/// disable WebRTC (`RTCPeerConnection`) and media streams so framed pages
/// cannot leak the host IP or bypass the HTTP proxy over UDP/STUN, and
/// disable JavaScript in the engine itself whenever the user has not granted
/// script consent. Logs a warning if a security property is unavailable on the
/// platform WebKitGTK build so hardening never fails silently.
#[cfg(target_os = "linux")]
pub fn harden(view: &wry::WebView, allowed: bool) {
    use gtk::glib::{ObjectExt, ParamFlags, StaticType};
    use webkit2gtk::WebViewExt;
    use wry::WebViewExtUnix;
    let wk = view.webview();
    // WebKitWebView's `settings` GObject property is construct/write-only, so
    // `wk.property("settings")` panics; always read it via `WebViewExt::settings`.
    let Some(settings) = WebViewExt::settings(&wk) else {
        tracing::warn!(
            target: "desktop",
            "webkit webview returned no settings during frame hardening"
        );
        return;
    };
    for (prop, value) in [
        ("enable-webrtc", false),
        ("enable-media-stream", false),
        ("enable-javascript", allowed),
        ("enable-javascript-markup", allowed),
    ] {
        if let Some(pspec) = settings.find_property(prop)
            && pspec.value_type() == bool::static_type()
            && pspec.flags().contains(ParamFlags::WRITABLE)
        {
            settings.set_property(prop, value);
        } else {
            tracing::warn!(
                target: "desktop",
                property = prop,
                "webkit settings property unavailable during frame hardening"
            );
        }
    }
}

/// Non-Linux no-op placeholder for engine-level hardening.
#[cfg(not(target_os = "linux"))]
pub fn harden(_view: &wry::WebView, _allowed: bool) {}

/// The engine's response for one framed answer.
fn response(s: frame::Served) -> Response<Vec<u8>> {
    let mut r = Response::builder().status(s.status);
    for (name, value) in &s.headers {
        r = r.header(name.as_str(), value.as_str());
    }
    r.body(s.body).unwrap_or_else(|_| {
        Response::builder()
            .status(StatusCode::BAD_GATEWAY)
            .body(Vec::new())
            .unwrap()
    })
}
