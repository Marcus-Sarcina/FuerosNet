//! **The window** (`rhtn_desktop`): the participant client of a device
//! that holds no seed, and the operator's launch page as one of its
//! screens, each a web view of the system's rather than a browser shipped
//! with this binary.
//!
//! **What is here is only the window.** Every decision — what a page
//! says, what an act means, what is kept and where — is the library's,
//! tested with no desktop libraries present. This file carries the event
//! loop, and the one rule it keeps for itself: **neither the network nor
//! the kernel runs on the thread that draws**, so a pairing that waits on
//! a phone or a provider that takes five seconds to answer does not
//! freeze the window.
//!
//! **The pages are served from the window's own scheme** (`rhtn://`), the
//! current one at `index.html` and its stylesheet and faces beside it
//! (`participant::asset`); nothing the window shows is fetched from
//! elsewhere, except a provider's console, which is their page in a
//! window of ours and which nothing here reads.

use rhtn_desktop::custody::Keyring;
use rhtn_desktop::participant::{self, Device, Held, PairedIdentity, hex};
use rhtn_desktop::platform::{self, Desk};
use rhtn_desktop::screens::{
    self, BoardList, Body, Crown, History, Holder, LineRow, Person, Place, ResourceRow, Snapshot,
    SubnetRow,
};
use rhtn_desktop::threads::{Delivery, Record, Threads};
use rhtn_desktop::{
    Act, Change, act, code, credentials_with, directory, frame, operate, pairing, phrase, said,
    verify,
};
use rhtn_ffi::client::{PageShape, Participant, ResourceAnswer, UtilityOutcome};
use rhtn_ffi::native::TlsTransport;
use rhtn_ffi::net::Event as Kernel;
use rhtn_ffi::types::kind_application;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex};
use tao::dpi::LogicalSize;
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy};
use tao::window::WindowBuilder;
use wry::WebViewBuilder;
use wry::http::{Response, StatusCode};
use zeroize::Zeroizing;

/// The current page, as the scheme serves it.
const INDEX: &str = "rhtn://localhost/index.html";

/// What reaches the event loop from somewhere else: the page's messages,
/// and what a worker thread brings back.
enum Said {
    /// One message from our own page, as it sent it.
    FromPage(String),
    /// A line for the person, and whether it went through.
    ToPage(bool, String),
    /// A whole page to show in place of the current one.
    Show(String),
    /// A place's rail and body redrawn where they stand, for the place
    /// they were drawn for: dropped where the window has gone elsewhere.
    Redraw(Place, String),
    /// The kernel's question for the person, and where the answer goes.
    Ask(String, Sender<bool>),
    /// A resource's first answer, to be framed in a window of its own.
    Frame(Framed),
    /// What a resource answered with that this desktop does not show, the
    /// person having said to keep it: a save dialog for it.
    Save(Offered),
    /// A resource's `import` ask, the person having said yes: the file
    /// picker, offering the types it takes, and where the path goes.
    Pick(Vec<String>, Sender<Option<PathBuf>>),
    /// **An instance this identity runs, reached** (`operate`): its
    /// operator window to open.
    Operate(Operating),
    /// What one operator window sent.
    Operator(tao::window::WindowId, String),
    /// Script for one operator window.
    OperatorSay(tao::window::WindowId, String),
    /// One operator window drawn again, then that script.
    OperatorRedraw(tao::window::WindowId, String, String),
    /// A control on an instance's own page, bounced to its operator
    /// window as the act it names and its query.
    Bounced(tao::window::WindowId, String, String),
}

/// **An instance reached, to be administered**: who runs it, what to call
/// it, the surface handle (`rhtn-reach`) and what it declared.
struct Operating {
    by: Vec<u8>,
    label: String,
    surface: Arc<operate::Surface>,
    declared: operate::Declared,
    /// Installed package metadata (`GET /node/packages`) for in-place upgrades.
    packages: std::collections::HashMap<String, operate::InstalledPackage>,
    /// Who a member field offers ([`people`]).
    people: Vec<operate::Person>,
}

/// **One operator window**, with the surface handle it is reached through
/// and the instance's own page where opened.
struct OperatorWindow {
    by: Vec<u8>,
    window: tao::window::Window,
    view: wry::WebView,
    surface: Arc<operate::Surface>,
    declared: Arc<Mutex<operate::Declared>>,
    packages: Arc<Mutex<std::collections::HashMap<String, operate::InstalledPackage>>>,
    own: Option<(tao::window::Window, wry::WebView)>,
}

/// **An answer offered for saving**: the name to suggest and the bytes.
struct Offered {
    suggested: String,
    body: Vec<u8>,
}

/// **What opening a resource came to**, for the window to frame.
struct Framed {
    /// **The identity that opened it**, which is the one its window asks
    /// as for as long as it is open.
    by: Vec<u8>,
    node: Vec<u8>,
    resource: Vec<u8>,
    name: String,
    /// The answer to `GET /`, as the engine is to be given it.
    first: frame::Served,
    /// Whether the person allowed this resource's code.
    allowed: bool,
}

/// **One resource's window**: the window, its web view, and the web
/// context its storage lives in, held together since dropping any of them
/// is the window gone.
struct FrameWindow {
    by: Vec<u8>,
    resource: Vec<u8>,
    window: tao::window::Window,
    _view: wry::WebView,
    _context: wry::WebContext,
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // `rhtn-desktop [--at ADDRESS] [DIRECTORY]`: the local address a
    // pairing offers, where the one the system routes outward from is not
    // the network the phone is on; and the directory this desktop keeps
    // its state in, else the platform's own. Said under the name it was
    // started by: `fuerosnet` where installed, `rhtn-desktop` from a build
    let me = std::env::args()
        .next()
        .and_then(|a| {
            std::path::Path::new(&a)
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
        })
        .unwrap_or_else(|| "fuerosnet".into());
    let Args {
        at,
        dir: named,
        phrase: given,
    } = match arguments(std::env::args().skip(1)) {
        Ok(a) => a,
        Err(e) => {
            eprintln!("{me}: {e}\nusage: {me} {USAGE}");
            std::process::exit(2);
        }
    };
    let dir = match directory(named.as_deref()) {
        Ok(d) => d,
        Err(e) => {
            eprintln!("{me}: {e}");
            std::process::exit(2);
        }
    };

    let event_loop = EventLoopBuilder::<Said>::with_user_event().build();
    let window = WindowBuilder::new()
        .with_title("FuerosNet")
        .with_inner_size(LogicalSize::new(820.0, 900.0))
        .build(&event_loop)?;

    let current = Arc::new(Mutex::new(participant::stopped_page("Starting…")));
    let served = current.clone();
    let to_loop = event_loop.create_proxy();
    let builder = WebViewBuilder::new()
        .with_custom_protocol("rhtn".into(), move |_, request| {
            let path = request.uri().path();
            let (mime, body): (&str, Vec<u8>) = if path == "/index.html" {
                ("text/html", served.lock().unwrap().clone().into_bytes())
            } else if let Some((mime, bytes)) = participant::asset(path) {
                (mime, bytes.to_vec())
            } else {
                return Response::builder()
                    .status(StatusCode::NOT_FOUND)
                    .body(Vec::new().into())
                    .unwrap();
            };
            Response::builder()
                .header("Content-Type", mime)
                .body(body.into())
                .unwrap()
        })
        .with_url(INDEX)
        .with_ipc_handler(move |request| {
            let _ = to_loop.send_event(Said::FromPage(request.into_body()));
        });
    let ours = web_view(builder, &window)?;

    // the kernel and what the screens are drawn from, shared with the
    // workers that ask it, since none of that happens on this thread
    let up = Arc::new(Up {
        running: Mutex::new(None),
        held: Mutex::new(Vec::new()),
        device: Mutex::new(None),
        place: Mutex::new(History::default()),
        closing: AtomicBool::new(false),
        focused: AtomicBool::new(true),
        dir: dir.clone(),
        earlier: Mutex::new(HashMap::new()),
    });
    // where a phrase typed on the first start goes, while one is wanted
    let phrases: Arc<Mutex<Option<Sender<First>>>> = Arc::new(Mutex::new(None));
    {
        let (back, dir, up) = (event_loop.create_proxy(), dir.clone(), up.clone());
        let phrases = phrases.clone();
        std::thread::spawn(move || match start(&dir, at, given, &back, &phrases) {
            Ok((d, kernels)) => {
                // **every identity held, each with its conversations,
                // and the one in focus** as it was last left
                let idents: Vec<Ident> = kernels
                    .into_iter()
                    .inspect(|p| {
                        // the bound the person set for this identity's
                        // boards, handed over at each start
                        if let Some(n) = participant::pool_of(&dir, &p.me()) {
                            let _ = p.set_board_pool(n);
                        }
                    })
                    .map(|p| Ident {
                        // the kernel keeps them, in this identity's own
                        // storage; this is the window's use of it
                        threads: Arc::new(Threads::new(p.clone(), &hex(&p.me()))),
                        p,
                    })
                    .collect();
                let focus = participant::focus_of(&dir);
                let Some(first) = idents
                    .iter()
                    .find(|i| Some(hex(&i.p.me())) == focus)
                    .or(idents.first())
                    .map(|i| i.p.clone())
                else {
                    return;
                };
                *up.running.lock().unwrap() = Some(first);
                *up.held.lock().unwrap() = idents.clone();
                // **the one line that carries the wall clock**, so a
                // field-test build's diagnostics are placed beside the
                // phones'
                tracing::info!(
                    target: "diag",
                    unix_ms = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map_or(0, |d| d.as_millis() as u64),
                    pid = std::process::id(),
                    process = "rhtn-desktop",
                    "diag.anchor"
                );
                SIGNS.store(d == Device::Restored, Ordering::Relaxed);
                *up.device.lock().unwrap() = Some(d);
                draw(&up, &back, true);
                for i in &idents {
                    let (up, back, i) = (up.clone(), back.clone(), i.clone());
                    std::thread::spawn(move || pump(&up, &back, &i));
                }
                // **the nodes each identity agreed to are attached at
                // every start**, as the phone's are: the first that
                // answers, for every identity
                for i in idents.iter().filter(|i| !i.p.agreed().is_empty()) {
                    reattach(&i.p);
                    draw(&up, &back, false);
                    let _ = sweep(&i.p);
                    draw(&up, &back, false);
                    if SIGNS.load(Ordering::Relaxed) {
                        operate::upkeep_if_due(i.p.clone());
                    }
                }
            }
            Err(why) => {
                let _ = back.send_event(Said::Show(participant::stopped_page(&why)));
            }
        });
    }

    // the provider's own windows, held so that they stay open; a web view
    // dropped is a window gone
    let mut consoles: Vec<(tao::window::Window, wry::WebView)> = Vec::new();
    // the question the kernel is waiting on, one at a time
    let mut asking: Option<Sender<bool>> = None;
    // every resource's window, one per resource
    let mut frames: Vec<FrameWindow> = Vec::new();
    // every instance's operator window, one per identity
    let mut operators: Vec<OperatorWindow> = Vec::new();
    let worker = event_loop.create_proxy();
    let root = dir.clone();

    event_loop.run(move |event, target, control_flow| {
        *control_flow = ControlFlow::Wait;
        match event {
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                window_id,
                ..
            } => {
                if window_id == window.id() {
                    // a question unanswered at close is a no
                    if let Some(a) = asking.take() {
                        let _ = a.send(false);
                    }
                    // the session closed cleanly, so the node queues for
                    // this desktop from now and not after missed intervals
                    up.closing.store(true, Ordering::Relaxed);
                    for i in up.idents() {
                        let _ = i.p.detach();
                        // **written before it goes**: the shell's point
                        // for it, as the kernel's `save` asks
                        let _ = i.p.save();
                    }
                    *control_flow = ControlFlow::Exit;
                } else {
                    // a provider's console or a resource's window closed:
                    // let it go, keep ours
                    consoles.retain(|(w, _)| w.id() != window_id);
                    frames.retain(|f| f.window.id() != window_id);
                    // an operator window takes its tunnel and its
                    // instance's page with it; the page closes alone
                    operators.retain(|o| o.window.id() != window_id);
                    for o in &mut operators {
                        if o.own.as_ref().is_some_and(|(w, _)| w.id() == window_id) {
                            o.own = None;
                        }
                    }
                }
            }
            Event::WindowEvent {
                event: WindowEvent::Focused(on),
                ..
            } => up.focused.store(on, Ordering::Relaxed),
            Event::UserEvent(Said::Show(page)) => {
                *current.lock().unwrap() = page;
                let _ = ours.load_url(INDEX);
            }
            Event::UserEvent(Said::Redraw(place, script)) => {
                if *up.place.lock().unwrap().here() == place {
                    let _ = ours.evaluate_script(&script);
                }
            }
            Event::UserEvent(Said::Frame(framed)) => {
                // **as the identity that opened it**, whichever is in
                // focus by now
                let Some(p) = up.by(&framed.by).map(|i| i.p) else {
                    return;
                };
                match open_frame(target, &root, framed, p, worker.clone()) {
                    Ok(f) => frames.push(f),
                    Err(e) => {
                        let _ = ours.evaluate_script(&said(false, &e.to_string()));
                    }
                }
            }
            Event::UserEvent(Said::Save(offered)) => {
                let line = match save(offered) {
                    Ok(Some(path)) => (true, format!("saved to {}", path.display())),
                    Ok(None) => (true, "not saved".to_string()),
                    Err(why) => (false, format!("not saved: {why}")),
                };
                let _ = ours.evaluate_script(&said(line.0, &line.1));
            }
            Event::UserEvent(Said::Pick(media, answer)) => {
                let _ = answer.send(pick(&media));
            }
            Event::UserEvent(Said::Operate(o)) => {
                if let Some(open) = operators.iter().find(|w| w.by == o.by) {
                    open.window.set_focus();
                    return;
                }
                match open_operator(target, o, worker.clone()) {
                    Ok(w) => operators.push(w),
                    Err(e) => {
                        let _ = ours.evaluate_script(&said(false, &e.to_string()));
                    }
                }
            }
            Event::UserEvent(Said::Operator(id, message)) => {
                let Some(o) = operators.iter_mut().find(|o| o.window.id() == id) else {
                    return;
                };
                match operate::asked(&message) {
                    Err(why) => {
                        let _ = o
                            .view
                            .evaluate_script(&operate::said_script("offering", None, false, &why));
                    }
                    Ok(operate::Asked::OwnPage) => {
                        if let Some((w, _)) = &o.own {
                            w.set_focus();
                            return;
                        }
                        match open_own_page(target, &o.surface, id, worker.clone(), "/") {
                            Ok(own) => o.own = Some(own),
                            Err(e) => {
                                let _ = o.view.evaluate_script(&operate::said_script(
                                    "offering",
                                    None,
                                    false,
                                    &format!("its page did not open: {e}"),
                                ));
                            }
                        }
                    }
                    Ok(operate::Asked::ResourcePage(resource)) => {
                        let path = format!("/?resource={resource}");
                        if let Some((w, view)) = &o.own {
                            let _ = view.load_url(&format!("{}{path}", operate::PAGE_ORIGIN));
                            w.set_focus();
                            return;
                        }
                        match open_own_page(target, &o.surface, id, worker.clone(), &path) {
                            Ok(own) => o.own = Some(own),
                            Err(e) => {
                                let _ = o.view.evaluate_script(&operate::said_script(
                                    "offering",
                                    None,
                                    false,
                                    &format!("its page did not open: {e}"),
                                ));
                            }
                        }
                    }
                    Ok(operate::Asked::Offering {
                        text,
                        upgrade_resource,
                        fresh,
                    }) => {
                        let d = o.declared.lock().unwrap().clone();
                        let pkgs = o.packages.lock().unwrap().clone();
                        let _ = o.view.evaluate_script(&offered(
                            &o.by,
                            &text,
                            &d,
                            &pkgs,
                            upgrade_resource.as_deref(),
                            fresh,
                        ));
                    }
                    Ok(operate::Asked::StoreFetch(url)) => {
                        let back = worker.clone();
                        std::thread::spawn(move || {
                            let catalog = match rhtn_ffi::native::TlsTransport::new() {
                                Ok(t) => match rhtn_ffi::native::Transport::exchange(
                                    &t,
                                    "GET",
                                    &url,
                                    &[],
                                    None,
                                ) {
                                    Ok((200, body)) => rhtn_ffi::shell::store::parse(body),
                                    Ok((code, _)) => rhtn_ffi::shell::store::StoreCatalog {
                                        title: String::new(),
                                        description: String::new(),
                                        apps: Vec::new(),
                                        error: Some(format!("Registry returned HTTP {code}.")),
                                    },
                                    Err(e) => rhtn_ffi::shell::store::StoreCatalog {
                                        title: String::new(),
                                        description: String::new(),
                                        apps: Vec::new(),
                                        error: Some(format!("Could not reach registry: {e}")),
                                    },
                                },
                                Err(e) => rhtn_ffi::shell::store::StoreCatalog {
                                    title: String::new(),
                                    description: String::new(),
                                    apps: Vec::new(),
                                    error: Some(format!("TLS client unavailable: {e}")),
                                },
                            };
                            let _ = back
                                .send_event(Said::OperatorSay(id, operate::store_script(&catalog)));
                        });
                    }
                    Ok(operate::Asked::Act {
                        name,
                        resource,
                        fields,
                    }) => {
                        let Some(p) = up.by(&o.by).map(|i| i.p) else {
                            return;
                        };
                        let (surface, declared, packages, back) = (
                            o.surface.clone(),
                            o.declared.clone(),
                            o.packages.clone(),
                            worker.clone(),
                        );
                        std::thread::spawn(move || {
                            invoke(
                                &p,
                                &surface,
                                &declared,
                                &packages,
                                id,
                                &name,
                                resource.as_deref(),
                                &fields,
                                &back,
                            );
                        });
                    }
                }
            }
            Event::UserEvent(Said::OperatorSay(id, script)) => {
                if let Some(o) = operators.iter().find(|o| o.window.id() == id) {
                    let _ = o.view.evaluate_script(&script);
                }
            }
            Event::UserEvent(Said::OperatorRedraw(id, html, script)) => {
                if let Some(o) = operators.iter().find(|o| o.window.id() == id) {
                    let _ = o.view.load_html(&html);
                    // **said once the page is drawn again**, which a load
                    // finishes after this returns
                    let (back, id) = (worker.clone(), id);
                    std::thread::spawn(move || {
                        std::thread::sleep(std::time::Duration::from_millis(400));
                        let _ = back.send_event(Said::OperatorSay(id, script));
                    });
                }
            }
            Event::UserEvent(Said::Bounced(id, name, query)) => {
                if let Some(o) = operators.iter().find(|o| o.window.id() == id) {
                    let d = o.declared.lock().unwrap();
                    // a resource's act is looked for under the resource
                    // the control named, and the node's otherwise
                    let resource = query
                        .split('&')
                        .find_map(|p| p.strip_prefix("resource="))
                        .map(operate::unescape);
                    if name == "install"
                        && let Some(ref res_hex) = resource
                    {
                        let res_lc = res_hex.trim().to_ascii_lowercase();
                        if res_lc.len() == 64 && res_lc.bytes().all(|b| b.is_ascii_hexdigit()) {
                            let authority = query
                                .split('&')
                                .find_map(|p| p.strip_prefix("authority="))
                                .map(operate::unescape)
                                .or_else(|| {
                                    o.packages
                                        .lock()
                                        .unwrap()
                                        .get(&res_lc)
                                        .map(|p| p.authority.clone())
                                })
                                .unwrap_or_default();
                            let _ = o
                                .view
                                .evaluate_script(&operate::upgrade_script(&res_lc, &authority));
                            o.window.set_focus();
                            return;
                        }
                    }
                    let act = d
                        .act(&name, resource.as_deref())
                        .or_else(|| d.act(&name, None));
                    if let Some(a) = act {
                        let values = operate::hints(a, &query);
                        let _ = o.view.evaluate_script(&operate::fill_script(
                            &name,
                            resource.as_deref(),
                            &values,
                        ));
                        o.window.set_focus();
                    }
                }
            }
            Event::UserEvent(Said::Ask(question, answer)) => {
                if let Some(a) = asking.replace(answer) {
                    let _ = a.send(false);
                }
                let _ = ours.evaluate_script(&participant::ask_script(&question));
            }
            Event::UserEvent(Said::FromPage(message)) => match act(&message) {
                Err(why) => {
                    let _ = ours.evaluate_script(&said(false, &why));
                }
                Ok(Act::Answer { yes }) => {
                    if let Some(a) = asking.take() {
                        let _ = a.send(yes);
                    }
                }
                Ok(Act::Restore { phrase }) => {
                    let phrase = Zeroizing::new(phrase);
                    let sent = match phrases.lock().unwrap().as_ref() {
                        Some(tx) => tx.send(First::Phrase(phrase)).is_ok(),
                        None => false,
                    };
                    if !sent {
                        let _ =
                            ours.evaluate_script(&said(false, "this desktop is set up already"));
                    }
                }
                Ok(Act::PairAt { addr }) => match addr.parse::<std::net::IpAddr>() {
                    Ok(ip) => {
                        let sent = match phrases.lock().unwrap().as_ref() {
                            Some(tx) => tx.send(First::UseAddress(ip)).is_ok(),
                            None => false,
                        };
                        if !sent {
                            let _ = ours.evaluate_script(&said(
                                false,
                                "this desktop is not waiting to pair",
                            ));
                        }
                    }
                    Err(_) => {
                        let _ = ours.evaluate_script(&said(
                            false,
                            &format!("not a valid IP address: {addr}"),
                        ));
                    }
                },
                Ok(Act::Launch) => {
                    *current.lock().unwrap() = rhtn_desktop::page();
                    let _ = ours.load_url(INDEX);
                }
                Ok(Act::PairAgain) => {
                    let _ = ours.evaluate_script(&match participant::ask_pair_again(&root) {
                        Ok(()) => said(
                            true,
                            "Start the desktop again and it shows the code to pair with \
                             the phone; everything it holds is kept.",
                        ),
                        Err(why) => said(false, &format!("not asked: {why}")),
                    });
                }
                Ok(Act::Earlier { peer }) => {
                    let (back, up) = (worker.clone(), up.clone());
                    std::thread::spawn(move || {
                        {
                            let mut e = up.earlier.lock().unwrap();
                            e.retain(|p, _| *p == peer);
                            *e.entry(peer).or_insert(0) += 1;
                        }
                        draw(&up, &back, false);
                    });
                }
                Ok(Act::Administer { by }) => {
                    let (back, up) = (worker.clone(), up.clone());
                    std::thread::spawn(move || {
                        let said_back = |ok: bool, t: String| {
                            let _ = back.send_event(Said::ToPage(ok, t));
                        };
                        match reach(&up, &by) {
                            Ok(o) => {
                                said_back(true, format!("{} reached", o.label));
                                let _ = back.send_event(Said::Operate(o));
                            }
                            Err(why) => {
                                said_back(false, format!("the node was not reached: {why}"))
                            }
                        }
                    });
                }
                Ok(Act::Go { place }) => {
                    up.place.lock().unwrap().go(place.clone());
                    let (back, up) = (worker.clone(), up.clone());
                    std::thread::spawn(move || {
                        draw(&up, &back, true);
                        if let Place::Subnet(id) = place {
                            opened(&up, &back, &id);
                        }
                    });
                }
                Ok(Act::Cost { by, patron }) => {
                    let (back, up) = (worker.clone(), up.clone());
                    std::thread::spawn(move || cost(&up, &back, by, patron));
                }
                // **which identity is in focus** [author, 2026-11-23], kept
                // so the desktop starts again on it
                Ok(Act::Focus { by }) => {
                    let (back, up) = (worker.clone(), up.clone());
                    std::thread::spawn(move || {
                        if let Some(i) = up.by(&by) {
                            *up.running.lock().unwrap() = Some(i.p.clone());
                            if let Err(why) = participant::keep_focus(&up.dir, &by) {
                                let _ = back
                                    .send_event(Said::ToPage(false, format!("not kept: {why}")));
                            }
                        }
                        up.place.lock().unwrap().back();
                        draw(&up, &back, true);
                    });
                }
                // **leaving is the person's right, and signed**: a paired
                // desktop is never offered it, and the kernel refuses a
                // departure from a key it holds no seed for in any case
                Ok(Act::Leave { by, patron }) => {
                    let (back, up) = (worker.clone(), up.clone());
                    std::thread::spawn(move || {
                        // **left by the identity that holds the line**, never
                        // by whichever is in focus
                        let Some(i) = up.by(&by) else {
                            return;
                        };
                        let said = match i.p.depart(patron, None) {
                            Ok(_) => (true, "Left. The line is ended.".to_string()),
                            Err(why) => (false, format!("not left: {why}")),
                        };
                        let _ = back.send_event(Said::ToPage(said.0, said.1));
                        draw(&up, &back, true);
                    });
                }
                Ok(Act::Rename { subnet, name }) => {
                    let (back, up) = (worker.clone(), up.clone());
                    std::thread::spawn(move || {
                        let Some(i) = up.for_subnet(&hex(&subnet)) else {
                            return;
                        };
                        let said = match i.p.publish_profile(subnet, 1, name.clone(), None, None) {
                            Ok(()) => (true, format!("Named {name}; published to your node.")),
                            Err(why) => (false, format!("not published: {why}")),
                        };
                        let _ = back.send_event(Said::ToPage(said.0, said.1));
                        draw(&up, &back, false);
                    });
                }
                Ok(Act::BoardPool { bytes }) => {
                    let (back, up) = (worker.clone(), up.clone());
                    std::thread::spawn(move || {
                        let p = up.running.lock().unwrap().clone();
                        if let Some(p) = p {
                            let said =
                                participant::keep_pool(&up.dir, &p.me(), bytes).and_then(|()| {
                                    p.set_board_pool(bytes).map_err(|e| e.reason().to_string())
                                });
                            match said {
                                Ok(0) => {}
                                Ok(n) => {
                                    let _ = back.send_event(Said::ToPage(
                                        true,
                                        format!("{n} of the oldest posts went to make room"),
                                    ));
                                }
                                Err(why) => {
                                    let _ = back.send_event(Said::ToPage(
                                        false,
                                        format!("not kept: {why}"),
                                    ));
                                }
                            }
                        }
                        up.place.lock().unwrap().back();
                        draw(&up, &back, true);
                    });
                }
                Ok(Act::Colour { name }) => {
                    let (back, up) = (worker.clone(), up.clone());
                    std::thread::spawn(move || {
                        let me = up.running.lock().unwrap().as_ref().map(|p| p.me());
                        if let Some(me) = me
                            && let Err(why) = participant::keep_colour(&up.dir, &me, &name)
                        {
                            let _ =
                                back.send_event(Said::ToPage(false, format!("not kept: {why}")));
                        }
                        let is_colour_screen =
                            matches!(up.place.lock().unwrap().here(), screens::Place::Colour);
                        if is_colour_screen {
                            up.place.lock().unwrap().back();
                        }
                        draw(&up, &back, is_colour_screen);
                    });
                }
                Ok(Act::Palette { name }) => {
                    let (back, up) = (worker.clone(), up.clone());
                    std::thread::spawn(move || {
                        if let Err(why) = participant::keep_palette(&up.dir, &name) {
                            let _ =
                                back.send_event(Said::ToPage(false, format!("not kept: {why}")));
                        }
                        draw(&up, &back, false);
                    });
                }
                Ok(Act::Alias { name }) => {
                    let (back, up) = (worker.clone(), up.clone());
                    std::thread::spawn(move || {
                        if let Some(p) = up.running.lock().unwrap().clone() {
                            match p.set_default_alias(name) {
                                Ok(()) => {
                                    let _ = back.send_event(Said::ToPage(
                                        true,
                                        "Display name saved.".into(),
                                    ));
                                }
                                Err(e) => {
                                    let _ = back.send_event(Said::ToPage(
                                        false,
                                        format!("Display name not saved: {e}"),
                                    ));
                                }
                            }
                        }
                        draw(&up, &back, false);
                    });
                }
                Ok(Act::SubnetAlias { subnet, name }) => {
                    let (back, up) = (worker.clone(), up.clone());
                    std::thread::spawn(move || {
                        if let Some(i) = up.for_subnet(&hex(&subnet)) {
                            match i.p.publish_profile(subnet, 0, name, None, None) {
                                Ok(_) => {
                                    let _ = back.send_event(Said::ToPage(
                                        true,
                                        "Subnet alias published.".into(),
                                    ));
                                }
                                Err(e) => {
                                    let _ = back.send_event(Said::ToPage(
                                        false,
                                        format!("Subnet alias not published: {e}"),
                                    ));
                                }
                            }
                        }
                        draw(&up, &back, false);
                    });
                }
                Ok(Act::ExportBackup) => {
                    let (back, up) = (worker.clone(), up.clone());
                    std::thread::spawn(move || {
                        let Some(p) = up.running.lock().unwrap().clone() else {
                            return;
                        };
                        match p.export_backup() {
                            Ok(bytes) => {
                                let name = format!("fuerosnet-backup-{}.rhtn", &hex(&p.me())[..8]);
                                match save(Offered {
                                    suggested: name,
                                    body: bytes,
                                }) {
                                    Ok(Some(path)) => {
                                        let _ =
                                            participant::keep_backup_at(&up.dir, &p.me(), now_s());
                                        let _ = back.send_event(Said::ToPage(
                                            true,
                                            format!("Backup written to {}.", path.display()),
                                        ));
                                        draw(&up, &back, false);
                                    }
                                    Ok(None) => {
                                        let _ = back.send_event(Said::ToPage(
                                            false,
                                            "Backup cancelled.".into(),
                                        ));
                                    }
                                    Err(why) => {
                                        let _ = back.send_event(Said::ToPage(
                                            false,
                                            format!("Backup failed: {why}"),
                                        ));
                                    }
                                }
                            }
                            Err(e) => {
                                let _ = back.send_event(Said::ToPage(
                                    false,
                                    format!("Backup unavailable: {e}"),
                                ));
                            }
                        }
                    });
                }
                Ok(Act::BoardReact {
                    subnet,
                    thread,
                    target,
                    emoji,
                    on,
                }) => {
                    let (back, up) = (worker.clone(), up.clone());
                    std::thread::spawn(move || {
                        let Some(i) = up.for_subnet(&hex(&subnet)) else {
                            return;
                        };
                        let payload = rhtn_ffi::shell::rich::encode_rich_body(
                            rhtn_ffi::shell::rich::RichBody {
                                text: String::new(),
                                react: Some(rhtn_ffi::shell::rich::Reaction { target, emoji, on }),
                                ..Default::default()
                            },
                        );
                        if let Err(why) = i.p.board_reply(subnet, thread, payload) {
                            let _ = back.send_event(Said::ToPage(
                                false,
                                format!("Reaction not posted: {why}"),
                            ));
                        }
                        draw(&up, &back, false);
                    });
                }
                // **what is chosen about a party** [author, 2026-11-23], kept
                // by the identity their conversation is held as
                Ok(Act::Person { peer, change }) => {
                    let (back, up) = (worker.clone(), up.clone());
                    std::thread::spawn(move || {
                        let peer = hex(&peer);
                        if let Some(i) = up.for_peer(&peer) {
                            let kept = i.threads.choose(&peer, |c| match change {
                                Change::Colour(name) => c.colour = name,
                                Change::Muted => c.muted = !c.muted,
                                Change::Silent => c.silent = !c.silent,
                                Change::Blocked => c.blocked = !c.blocked,
                            });
                            if let Err(why) = kept {
                                let _ = back
                                    .send_event(Said::ToPage(false, format!("not kept: {why}")));
                            }
                        }
                        draw(&up, &back, false);
                    });
                }
                Ok(Act::Back) => {
                    up.place.lock().unwrap().back();
                    let (back, up) = (worker.clone(), up.clone());
                    std::thread::spawn(move || draw(&up, &back, true));
                }
                Ok(Act::Backup { bytes }) => {
                    let (back, up) = (worker.clone(), up.clone());
                    std::thread::spawn(move || import(&up, &back, bytes));
                }
                Ok(Act::Open {
                    by,
                    node,
                    resource,
                    name,
                    path,
                }) => {
                    // **one window per resource and identity**: one
                    // already open is brought forward rather than opened
                    // twice, and the same resource as another identity
                    // is a window of its own [author, 2026-11-26]
                    if let Some(f) = frames.iter().find(|f| f.resource == resource && f.by == by) {
                        f.window.set_focus();
                        return;
                    }
                    let (back, up, root) = (worker.clone(), up.clone(), root.clone());
                    let start_path = path.unwrap_or_else(|| "/".to_string());
                    std::thread::spawn(move || {
                        // **opened as the identity that holds the subnet**
                        if let Some(i) = up.by(&by) {
                            open(&i.p, &back, &root, node, resource, name, &start_path)
                        }
                    });
                }
                Ok(Act::Send { to, text }) => {
                    let (back, up) = (worker.clone(), up.clone());
                    std::thread::spawn(move || send(&up, &back, to, text));
                }
                // **a thread begun on a subnet's board**, as the identity
                // that holds the subnet: posted, the way back is the
                // subnet's page, where it now heads the list
                Ok(Act::BoardPost {
                    subnet,
                    up: levels_up,
                    down,
                    title,
                    text,
                }) => {
                    let (back, up) = (worker.clone(), up.clone());
                    std::thread::spawn(move || {
                        let Some(i) = up.for_subnet(&hex(&subnet)) else {
                            return;
                        };
                        match i.p.board_post(subnet, levels_up, down, title, text) {
                            Ok(()) => {
                                up.place.lock().unwrap().back();
                                draw(&up, &back, true);
                            }
                            Err(why) => {
                                let _ = back
                                    .send_event(Said::ToPage(false, format!("not posted: {why}")));
                            }
                        }
                    });
                }
                Ok(Act::BoardReply {
                    subnet,
                    thread,
                    text,
                }) => {
                    let (back, up) = (worker.clone(), up.clone());
                    std::thread::spawn(move || {
                        let Some(i) = up.for_subnet(&hex(&subnet)) else {
                            return;
                        };
                        if let Err(why) = i.p.board_reply(subnet, thread, text) {
                            let _ =
                                back.send_event(Said::ToPage(false, format!("not posted: {why}")));
                        }
                        draw(&up, &back, false);
                    });
                }
                Ok(Act::Attach { node, address }) => {
                    let p = up.running.lock().unwrap().clone();
                    let Some(p) = p else {
                        let _ =
                            ours.evaluate_script(&said(false, "this desktop is not set up yet"));
                        return;
                    };
                    // **off the drawing thread**: an attach dials and waits
                    let (back, up) = (worker.clone(), up.clone());
                    std::thread::spawn(move || match serve_from(&p, node, address) {
                        Ok(()) => {
                            draw(&up, &back, false);
                            if let Some(why) = sweep(&p) {
                                let _ = back.send_event(Said::ToPage(false, why));
                            }
                            draw(&up, &back, false);
                        }
                        Err(why) => {
                            let _ = back.send_event(Said::ToPage(false, why));
                        }
                    });
                }
                Ok(Act::Console { provider }) => match open_console(target, &provider) {
                    Ok(open) => {
                        consoles.push(open);
                        let _ = ours.evaluate_script(&said(
                            true,
                            "The console is open in a window of its own. Make the token \
                                 there, then paste it here.",
                        ));
                    }
                    Err(e) => {
                        let _ = ours.evaluate_script(&said(false, &e.to_string()));
                    }
                },
                Ok(Act::Token { provider, token }) => {
                    // **off the drawing thread**: a TLS round trip to a
                    // provider is seconds, and the window must stay alive
                    // while it happens
                    //
                    // **kept by the kernel, as the phone keeps it**
                    // [author, 2026-11-28]: identity state, sealed under
                    // the key the keyring holds and carried in the
                    // backup, and in no file
                    let Some(ident) = up.focused() else {
                        let _ = ours.evaluate_script(&said(
                            false,
                            "This desktop holds no identity yet to keep a token under: pair it \
                             with your phone, or restore from your phrase, and paste it again.",
                        ));
                        return;
                    };
                    let back = worker.clone();
                    std::thread::spawn(move || {
                        let out = TlsTransport::new()
                            .and_then(|t| verify(&t, &provider, &token))
                            .and_then(|line| {
                                let doc = credentials_with(
                                    ident.p.provider_credentials().as_deref(),
                                    &provider,
                                    &token,
                                );
                                ident
                                    .p
                                    .hold_provider_credentials(doc)
                                    .map_err(|e| e.to_string())?;
                                Ok(format!(
                                    "{line} It is kept sealed with this identity, and its backup \
                                     carries it."
                                ))
                            });
                        let _ = back.send_event(match out {
                            Ok(line) => Said::ToPage(true, line),
                            Err(why) => Said::ToPage(false, why),
                        });
                    });
                }
            },
            Event::UserEvent(Said::ToPage(ok, line)) => {
                let _ = ours.evaluate_script(&said(ok, &line));
            }
            _ => {}
        }
    })
}

/// **Bring the kernel up**: as it was brought up before, from what is
/// kept; else for the first time, by whichever of the two ways the person
/// takes (design §23.3) — the phone reading the code, or the phrase typed
/// here.  The page to show once it is up, or why it cannot be.
fn start(
    dir: &Path,
    at: Option<std::net::IpAddr>,
    given: Option<Zeroizing<String>>,
    back: &EventLoopProxy<Said>,
    phrases: &Mutex<Option<Sender<First>>>,
) -> Result<(Device, Vec<Arc<Participant>>), String> {
    platform::create_private(dir)?;
    let keyring = Arc::new(Keyring::new(dir));
    let asker = {
        let back = back.clone();
        Arc::new(move |question: &str| {
            let (tx, rx) = channel();
            back.send_event(Said::Ask(question.to_string(), tx)).is_ok()
                && rx.recv().unwrap_or(false)
        })
    };
    let teller = {
        let back = back.clone();
        Arc::new(move |told| {
            let _ = back.send_event(Said::ToPage(true, format!("{told:?}")));
        })
    };
    let desk = Desk::new(&state(dir), asker.clone(), teller.clone())?;
    let platform = desk.platform(keyring.clone());
    // **each paired identity keeps its state apart** [author, 2026-11-23]:
    // a directory of its own under the state, by its keyhash
    let platform_for = {
        let (dir, keyring) = (dir.to_path_buf(), keyring.clone());
        Arc::new(
            move |material: &[u8]| -> Result<Arc<rhtn_ffi::device::Platform>, String> {
                let who = keyhash_of(material)?;
                Ok(
                    Desk::new(&state(&dir).join(&who), asker.clone(), teller.clone())?
                        .platform(keyring.clone()),
                )
            },
        )
    };

    let held = Held::load(dir)?;
    if held.is_some() && given.is_some() {
        return Err(
            "this desktop is set up already, and a phrase given is not taken over \
                    it: start it on another directory"
                .into(),
        );
    }
    // **a run that has ended is renewed by pairing again, on this
    // directory**, so what it holds is kept; so is one the person asked to
    let again = match &held {
        Some(Held::Paired(all)) if participant::pairs_again(dir, all, now_s()) => {
            Some(participant::run_ended(all, now_s()))
        }
        _ => None,
    };
    match held {
        Some(Held::Paired(_)) if again.is_some() => {}
        Some(Held::Paired(all)) => {
            let days = participant::run_days(&all[0].run);
            let mut kernels = Vec::new();
            for PairedIdentity { material, run } in all {
                let who = keyhash_of(&material)?;
                let seed = keyring.seed_for(&who)?.ok_or_else(|| {
                    format!(
                        "this desktop was paired, and the keyring holds no transport seed \
                         for {}…",
                        &who[..16]
                    )
                })?;
                let p = Participant::start_delegated(
                    material.clone(),
                    seed.to_vec(),
                    run,
                    vec![],
                    platform_for(&material)?,
                )
                .map_err(|e| custody_said(&keyring, e.to_string()))?;
                kernels.push(Arc::new(p));
            }
            return Ok((
                Device::Paired {
                    days,
                    dataset: None,
                },
                kernels,
            ));
        }
        Some(Held::Restored) => {
            let seeds = keyring
                .identity()?
                .ok_or("this desktop was restored, and the keyring holds no seeds for it")?;
            let p = Participant::start(seeds.to_vec(), vec![], platform)
                .map_err(|e| custody_said(&keyring, e.to_string()))?;
            return Ok((Device::Restored, vec![Arc::new(p)]));
        }
        None => {}
    }

    // **a phrase given on the command line restores at once** (a
    // field-test build's bench), with no code shown and nothing typed
    if let Some(typed) = given {
        let seeds = phrase::seeds(&typed)?;
        return restore(dir, &keyring, platform, &seeds);
    }

    // **the transport seed is kept before the code is shown**: a keyring
    // that will not keep it stops the pairing before the phone signs
    // anything, and a seed kept for a pairing never finished is the one
    // the next shows
    // **pairing again offers a new key**, so no key this desktop presented
    // under the last run comes to stand for another identity under this one
    let seed = match keyring.seed()? {
        Some(s) if again.is_none() => s,
        held => {
            let s = pairing::fresh_seed();
            if held.is_some() {
                keyring.replace_seed(&s)?;
            } else {
                keyring.keep_seed(&s)?;
            }
            s
        }
    };
    // no local network is no code, and the phrase is still offered
    let mut candidates: Vec<(String, String)> = pairing::lan_addresses()
        .into_iter()
        .map(|(iface, ip)| (iface, ip.to_string()))
        .collect();
    if let Some(ip) = at {
        let s = ip.to_string();
        if !candidates.iter().any(|(_, existing)| *existing == s) {
            candidates.insert(0, ("specified".into(), s));
        }
    }
    let initial = at.or_else(pairing::preferred_lan_address);
    let render_page = |offer: Option<&pairing::Offer>,
                       active: Option<std::net::IpAddr>|
     -> Result<String, String> {
        let shown = match (offer, active) {
            (Some(o), Some(ip)) => {
                let svg = code::svg(&o.code(), 360)?;
                participant::pair_code_block(&svg, o.reach(), &candidates, &ip.to_string())
            }
            _ => "<p class=\"sub\">This desktop is on no local network a phone could reach \
                  it on; name one with <code>--at</code>, or restore from the phrase.</p>"
                .to_string(),
        };
        Ok(match again {
            Some(ended) => participant::pair_again_page(&shown, ended),
            None => participant::pair_page(&shown),
        })
    };

    let (tx, rx) = channel();
    *phrases.lock().unwrap() = Some(tx.clone());

    let mut active = initial;
    let mut stop = Arc::new(AtomicBool::new(false));
    let mut waiting: Option<std::thread::JoinHandle<()>> = {
        let offer = match active {
            Some(ip) => Some(pairing::Offer::new(seed.clone(), ip).map_err(|e| e.to_string())?),
            None => None,
        };
        let _ = back.send_event(Said::Show(render_page(offer.as_ref(), active)?));
        offer.map(|offer| {
            let stop = stop.clone();
            let tx = tx.clone();
            let platform_for = platform_for.clone();
            std::thread::spawn(move || {
                let _ = tx.send(First::Paired(offer.pair(
                    vec![],
                    platform_for.as_ref(),
                    &stop,
                )));
            })
        })
    };

    loop {
        match rx.recv().map_err(|_| "the window closed".to_string())? {
            First::Paired(Ok(paired)) => {
                *phrases.lock().unwrap() = None;
                return finish_paired(dir, &keyring, paired, again.is_some());
            }
            First::Paired(Err(why)) if why == pairing::STOPPED => {}
            First::Paired(Err(why)) => return Err(custody_said(&keyring, why)),
            First::UseAddress(new_ip) => {
                if active == Some(new_ip) {
                    continue;
                }
                let next_offer = match pairing::Offer::new(seed.clone(), new_ip) {
                    Ok(o) => o,
                    Err(e) => {
                        let _ = back.send_event(Said::ToPage(false, e.to_string()));
                        continue;
                    }
                };
                stop.store(true, Ordering::Relaxed);
                if let Some(h) = waiting.take() {
                    let _ = h.join();
                }
                while let Ok(m) = rx.try_recv() {
                    if let First::Paired(Ok(paired)) = m {
                        *phrases.lock().unwrap() = None;
                        return finish_paired(dir, &keyring, paired, again.is_some());
                    }
                }
                active = Some(new_ip);
                let _ = back.send_event(Said::Show(render_page(Some(&next_offer), active)?));
                stop = Arc::new(AtomicBool::new(false));
                let next_stop = stop.clone();
                let next_tx = tx.clone();
                let next_platform = platform_for.clone();
                waiting = Some(std::thread::spawn(move || {
                    let _ = next_tx.send(First::Paired(next_offer.pair(
                        vec![],
                        next_platform.as_ref(),
                        &next_stop,
                    )));
                }));
            }
            First::Phrase(typed) => {
                let seeds = match phrase::seeds(&typed) {
                    Ok(s) => s,
                    Err(why) => {
                        let _ = back.send_event(Said::ToPage(false, why));
                        continue;
                    }
                };
                // the pairing ends first, so one kernel and only one stands
                // on this desktop's state; one that finished meanwhile wins
                stop.store(true, Ordering::Relaxed);
                if let Some(h) = waiting.take() {
                    let _ = h.join();
                }
                *phrases.lock().unwrap() = None;
                while let Ok(m) = rx.try_recv() {
                    if let First::Paired(Ok(paired)) = m {
                        return finish_paired(dir, &keyring, paired, again.is_some());
                    }
                }
                return restore(dir, &keyring, platform, &seeds);
            }
        }
    }
}

/// What reaches a first start: the pairing's outcome, an interface switch, or a phrase typed.
enum First {
    Paired(Result<Vec<pairing::Paired>, String>),
    Phrase(Zeroizing<String>),
    UseAddress(std::net::IpAddr),
}

/// **Restore from the identity's seeds**: kept by the keyring first, so a
/// keyring that will not keep them stops it before the kernel stands on
/// them, then the kernel, then the note that says how to start again.
fn restore(
    dir: &Path,
    keyring: &Keyring,
    platform: Arc<rhtn_ffi::device::Platform>,
    seeds: &[u8],
) -> Result<(Device, Vec<Arc<Participant>>), String> {
    keyring.keep_identity(seeds)?;
    let p = Participant::start(seeds.to_vec(), vec![], platform)
        .map_err(|e| custody_said(keyring, e.to_string()))?;
    Held::Restored.keep(dir)?;
    Ok((Device::Restored, vec![Arc::new(p)]))
}

/// An identity's keyhash in hex, from its key material.
fn keyhash_of(material: &[u8]) -> Result<String, String> {
    rhtn_ffi::native::keyhash_of(material)
        .map(|k| hex(&k))
        .ok_or_else(|| "key material that is no identity's".to_string())
}

/// **A pairing finished**: each identity's transport seed kept by the
/// keyring and its colour beside it, what starts every one of them again
/// kept, and what it made said. Pairing `again`, each seed replaces the
/// one the last run presented.
fn finish_paired(
    dir: &Path,
    keyring: &Keyring,
    paired: Vec<pairing::Paired>,
    again: bool,
) -> Result<(Device, Vec<Arc<Participant>>), String> {
    for p in &paired {
        let who = keyhash_of(&p.material)?;
        if again {
            keyring.replace_seed_for(&who, &p.seed)?;
        } else {
            keyring.keep_seed_for(&who, &p.seed)?;
        }
        if let Some(c) = p
            .colour
            .as_deref()
            .filter(|c| rhtn_desktop::screens::PALETTE.iter().any(|(n, _)| n == c))
        {
            participant::keep_colour(dir, &p.participant.me(), c)?;
        }
    }
    Held::Paired(
        paired
            .iter()
            .map(|p| PairedIdentity {
                material: p.material.clone(),
                run: p.run.clone(),
            })
            .collect(),
    )
    .keep(dir)?;
    participant::paired_again(dir)?;
    let device = Device::Paired {
        days: participant::run_days(&paired[0].run),
        dataset: Some(paired.iter().all(|p| p.dataset)),
    };
    Ok((device, paired.into_iter().map(|p| p.participant).collect()))
}

/// **What the window's workers share**: the identity in focus, every
/// identity held, what this desktop is to them, where the window is, and
/// whether the window is closing.
struct Up {
    /// **The identity in focus** [author, 2026-11-23]: the one a direct
    /// message starts as, a node is connected for, and the foot names.
    running: Mutex<Option<Arc<Participant>>>,
    /// **Every identity this desktop holds**, each with its conversations;
    /// what a row shows acts as the identity that holds it.
    held: Mutex<Vec<Ident>>,
    device: Mutex<Option<Device>>,
    place: Mutex<History>,
    /// Where this desktop keeps what it keeps, its colours among it.
    dir: PathBuf,
    closing: AtomicBool,
    /// **Whether a window of this desktop has the focus**: while one
    /// does, a resource's notice is seen where it is and told nowhere
    /// else, as the phone tells none while a screen of its own shows.
    focused: AtomicBool,
    /// **How many earlier pages each thread shows**, by the party in hex:
    /// asked for one at a time, as the phone's are, and back to the
    /// newest alone when another thread is gone to.
    earlier: Mutex<HashMap<String, usize>>,
}

/// **One identity this desktop holds**: its kernel and its conversations.
#[derive(Clone)]
struct Ident {
    p: Arc<Participant>,
    threads: Arc<Threads>,
}

impl Up {
    /// Every identity held.
    fn idents(&self) -> Vec<Ident> {
        self.held.lock().unwrap().clone()
    }

    /// The identity in focus.
    fn focused(&self) -> Option<Ident> {
        let p = self.running.lock().unwrap().clone()?;
        self.idents().into_iter().find(|i| Arc::ptr_eq(&i.p, &p))
    }

    /// The identity whose keyhash is `by`.
    fn by(&self, by: &[u8]) -> Option<Ident> {
        self.idents().into_iter().find(|i| i.p.me() == by)
    }

    /// **The identity a conversation with `peer` is held as**: the one
    /// whose threads hold it, since a conversation continues in the
    /// identity it started in; else the one that met them; else the one in
    /// focus, which is where a new one starts (`light-client-requirements.md`
    /// §2).
    fn for_peer(&self, peer: &str) -> Option<Ident> {
        let all = self.idents();
        all.iter()
            .find(|i| i.threads.index().iter().any(|e| e.peer == peer))
            .or_else(|| {
                all.iter()
                    .find(|i| i.p.contacts().iter().any(|c| hex(&c.keyhash) == peer))
            })
            .cloned()
            .or_else(|| self.focused())
    }

    /// **The identity holding subnet `id`**, which acts there.
    fn for_subnet(&self, id: &str) -> Option<Ident> {
        self.idents()
            .into_iter()
            .find(|i| i.p.subnets().iter().any(|s| hex(&s.id) == id))
    }
}

/// **The place the window is at, drawn from the kernel as it stands**:
/// whole where it was just gone to, its rail and body alone otherwise.
/// Off the drawing thread, since every question here waits on the kernel.
fn draw(up: &Up, back: &EventLoopProxy<Said>, whole: bool) {
    let focus = up.running.lock().unwrap().clone();
    let d = up.device.lock().unwrap().clone();
    let (Some(focus), Some(d)) = (focus, d) else {
        return;
    };
    let place = up.place.lock().unwrap().here().clone();
    let idents = up.idents();
    let snap = snapshot(&idents, &focus, d, &up.dir);
    let body = match &place {
        // **a conversation as the identity it is held as**
        Place::Thread(peer) => {
            // **on screen, what arrived is seen**
            let pages = {
                let mut e = up.earlier.lock().unwrap();
                e.retain(|p, _| p == peer);
                e.get(peer).copied().unwrap_or(0)
            };
            let page = up
                .for_peer(peer)
                .map(|i| {
                    let _ = i.threads.choose(peer, |c| c.unread = 0);
                    i.threads.newest(peer, pages)
                })
                .unwrap_or_default();
            Body::Thread(page.messages, page.before.is_some())
        }
        // **what the subnet's node offers**, one launcher each: the
        // resources swept from the node serving its holder there
        Place::Subnet(id) => {
            let node = snap
                .subnets
                .iter()
                .find(|s| &s.id == id)
                .map(|s| s.node.clone());
            Body::Launchers(
                up.for_subnet(id)
                    .map(|i| i.p.resources())
                    .unwrap_or_default()
                    .into_iter()
                    .filter(|r| node.as_deref() == Some(hex(&r.node).as_str()))
                    .map(|r| ResourceRow {
                        instance: r.instance,
                        node: hex(&r.node),
                        resource: hex(&r.resource),
                        unseen: r.waiting,
                        icon: r.icon_format.zip(r.icon),
                    })
                    .collect(),
                // **and its board**, from this key's own pool
                BoardList {
                    threads: participant::unhex(id)
                        .zip(up.for_subnet(id))
                        .map(|(s, i)| i.p.board_threads(s))
                        .unwrap_or_default(),
                    now: now_s(),
                },
            )
        }
        // **one thread of the board**, as the identity holding the subnet
        // reads it; on screen, what it holds of it is read
        Place::Board(subnet, thread) => {
            let held = participant::unhex(subnet)
                .zip(participant::unhex(thread))
                .zip(up.for_subnet(subnet));
            let (title, posts) = held
                .map(|((s, t), i)| {
                    let _ = i.p.board_read(s.clone(), t.clone());
                    let title =
                        i.p.board_threads(s.clone())
                            .into_iter()
                            .find(|x| x.id[..] == t[..])
                            .and_then(|x| x.title);
                    (title, i.p.board_thread(s, t))
                })
                .unwrap_or_default();
            Body::Board {
                title,
                posts,
                now: now_s(),
            }
        }
        // **every line every identity holds** [author, 2026-11-07], each
        // patron by the alias held, each left by the identity holding it
        Place::Authority => Body::Authority(
            idents
                .iter()
                .flat_map(|i| {
                    let names = aliases(&i.p);
                    let by = hex(&i.p.me());
                    i.p.lines().into_iter().map(move |line| LineRow {
                        alias: names.get(&hex(&line.patron)).cloned(),
                        by: by.clone(),
                        line,
                    })
                })
                .collect(),
        ),
        _ => Body::Plain,
    };
    let _ = back.send_event(if whole {
        Said::Show(screens::page(&snap, &place, &body))
    } else {
        let script = screens::refresh(&snap, &place, &body);
        Said::Redraw(place, script)
    });
}

/// **The names this key holds for the parties it knows**, by keyhash in
/// hex: what the authority screen names a patron by.
fn aliases(p: &Participant) -> HashMap<String, String> {
    p.contacts()
        .into_iter()
        .filter_map(|c| c.alias.map(|a| (hex(&c.keyhash), a)))
        .collect()
}

/// **What leaving `patron` costs, put on the authority screen** where it
/// still stands: worked out off the drawing thread, since it walks the
/// topology this key holds.
fn cost(up: &Up, back: &EventLoopProxy<Said>, by: Vec<u8>, patron: Vec<u8>) {
    let i = up.by(&by);
    let d = up.device.lock().unwrap().clone();
    let (Some(i), Some(d)) = (i, d) else {
        return;
    };
    let names = aliases(&i.p);
    let who = hex(&patron);
    let c = i.p.cost_of_leaving(patron).map_err(|e| e.to_string());
    let script = screens::cost_script(
        &d,
        &hex(&by),
        &who,
        names.get(&who).map(String::as_str),
        c.as_ref().map_err(String::as_str),
        &names,
    );
    let _ = back.send_event(Said::Redraw(Place::Authority, script));
}

/// **The kernel's answers as the screens' rows**: where it is connected,
/// its subnets, the people met, the threads kept.
fn snapshot(idents: &[Ident], focus: &Participant, device: Device, dir: &Path) -> Snapshot {
    // **a subnet's own name for this person, then the default**, as the
    // phone's foot picks it (`Gateway.ownAlias`)
    let named = |p: &Participant| {
        p.subnets()
            .iter()
            .find_map(|s| s.own_alias.clone().filter(|a| !a.trim().is_empty()))
            .or_else(|| p.default_alias().filter(|a| !a.trim().is_empty()))
    };
    let agreed: Vec<(Vec<u8>, Vec<String>)> = focus
        .agreed()
        .into_iter()
        .map(|a| (a.serving, a.addresses))
        .collect();
    let now = now_s();
    let palette = participant::palette_of(dir);
    let mut snap = Snapshot {
        colour: participant::colour_of(dir, &focus.me()),
        palette,
        default_alias: focus.default_alias().filter(|a| !a.trim().is_empty()),
        backup_at: participant::backup_at(dir, &focus.me()),
        now,
        feed: Vec::new(),
        operated_nodes: Vec::new(),
        pool: focus.board_pool(),
        me: focus.me(),
        name: named(focus),
        held: idents
            .iter()
            .map(|i| Holder {
                by: hex(&i.p.me()),
                name: named(&i.p),
                colour: participant::colour_of(dir, &i.p.me()),
            })
            .collect(),
        device,
        connection: participant::connection(&focus.attachments(), &agreed),
        subnets: Vec::new(),
        people: Vec::new(),
        threads: Vec::new(),
        chosen: Default::default(),
        last: Default::default(),
    };
    let focus_hex = hex(&snap.me);
    // **every identity's rows together** [author, 2026-11-07], each saying
    // whose it is
    for i in idents {
        let p = &i.p;
        let me = p.me();
        let by = hex(&me);
        let colour = participant::colour_of(dir, &me);
        let resources = p.resources();
        let contact_names = aliases(p);
        let lines = p.lines();
        let instances = p.instances();
        let who_label = named(p).unwrap_or_else(|| format!("{}…", &by[..12]));
        for s in p.subnets() {
            // **the node serving this key there** [bench, 2026-11-30]: consult
            // `serving_in(subnet)` first so depth-2+ members served by a
            // grandpatron match resources on that node, falling back to patron
            // or self as root.
            let serving = p.serving_in(s.id.to_vec());
            let node = serving
                .as_ref()
                .map(|a| a.serving.clone())
                .or_else(|| s.patron.map(|k| k.to_vec()))
                .unwrap_or_else(|| me.clone());
            let node_hex = hex(&node);
            let sub_hex = hex(&s.id);
            let sub_label = s
                .alias
                .clone()
                .or_else(|| s.own_alias.clone())
                .unwrap_or_else(|| format!("subnet {}…", &sub_hex[..8]));
            let patron_alias = s.patron.and_then(|pk| {
                let phex = hex(&pk);
                contact_names
                    .get(&phex)
                    .cloned()
                    .or_else(|| Some(format!("{}…", &phex[..8])))
            });
            let adopted_at = s
                .patron
                .and_then(|pk| lines.iter().find(|l| l.patron == pk).map(|l| l.adopted_at));
            let serving_ip = serving
                .as_ref()
                .and_then(|a| a.addresses.first())
                .cloned()
                .unwrap_or_else(|| format!("{}…", &node_hex[..12]));
            let op_name = if node == me {
                format!("you as {who_label}")
            } else {
                contact_names
                    .get(&node_hex)
                    .cloned()
                    .unwrap_or_else(|| format!("{}…", &node_hex[..8]))
            };
            let serving_status = format!("{serving_ip} serving {sub_label} operated by {op_name}");
            if s.rank.operator && by == focus_hex {
                let my_ip = instances
                    .iter()
                    .find(|inst| inst.keyhash[..] == me[..])
                    .and_then(|inst| inst.addresses.first())
                    .cloned()
                    .unwrap_or_else(|| serving_ip.clone());
                snap.operated_nodes.push(screens::OperatedNode {
                    by: by.clone(),
                    status: format!("{my_ip} serving {sub_label} operated by you as {who_label}"),
                });
            }
            // **the orb's count** [author, 2026-11-23]: a move of its node
            // to answer, as the phone marks one, and what waits at its
            // resources, rolled up
            let moved = rhtn_ffi::shell::relocate::blocks(s.relocation.as_ref());
            if moved {
                snap.feed.push(screens::FeedItem {
                    by: by.clone(),
                    colour: colour.clone(),
                    title: format!("{sub_label} — node moved"),
                    subtitle: "Action required: review and confirm the node's new address.".into(),
                    go: format!("subnet:{sub_hex}"),
                    unseen: 1,
                    at: now,
                });
            }
            let asked: u32 = resources
                .iter()
                .filter(|r| r.node[..] == node[..])
                .map(|r| r.waiting)
                .sum();
            for r in resources
                .iter()
                .filter(|r| r.node[..] == node[..] && r.waiting > 0)
            {
                snap.feed.push(screens::FeedItem {
                    by: by.clone(),
                    colour: colour.clone(),
                    title: format!("{} ({sub_label})", r.instance),
                    subtitle: r
                        .notice
                        .clone()
                        .unwrap_or_else(|| format!("{} waiting", r.waiting)),
                    go: format!("subnet:{sub_hex}"),
                    unseen: r.waiting,
                    at: now.saturating_sub(1),
                });
            }
            for bt in p.board_threads(s.id.to_vec()).into_iter().take(4) {
                snap.feed.push(screens::FeedItem {
                    by: by.clone(),
                    colour: colour.clone(),
                    title: format!(
                        "{} · {sub_label}",
                        bt.title
                            .unwrap_or_else(|| "Thread started outside your reach".into())
                    ),
                    subtitle: format!("{} post{}", bt.posts, if bt.posts == 1 { "" } else { "s" }),
                    go: format!("board:{sub_hex}:{}", hex(&bt.id)),
                    unseen: bt.unread,
                    at: bt.latest,
                });
            }
            // **and what is unread on its board** [author, 2026-11-23]:
            // this key's own count, rolled in beside them
            let asked = asked.saturating_add(p.board_unread(s.id.to_vec()));
            snap.subnets.push(SubnetRow {
                id: sub_hex,
                name: s.alias.or_else(|| s.own_alias.clone()),
                rank: rank(&s.rank),
                crown: Crown::of(s.rank.root, s.rank.operator, s.rank.subordinates),
                node: node_hex,
                unseen: u32::from(moved) + asked,
                by: by.clone(),
                colour: colour.clone(),
                operates: s.rank.operator,
                patron_alias,
                has_patron: s.patron.is_some(),
                adopted_at,
                own_alias: s.own_alias,
                serving_status,
            });
        }
        // **the people are the ones met**, as the phone's list has them:
        // an introduction, a verifier and a node are held but not listed
        // **and the subnet each shares with this key, by the name it goes
        // by, and where they stand from here in it** [author, 2026-11-23]
        let held = p.subnets();
        let subnet_name = |id: &[u8]| {
            held.iter().find(|s| s.id[..] == id[..]).map(|s| {
                s.alias
                    .clone()
                    .or_else(|| s.own_alias.clone())
                    .unwrap_or_else(|| format!("subnet {}…", &hex(&s.id)[..8]))
            })
        };
        snap.people.extend(
            p.contacts()
                .into_iter()
                .filter(|c| c.sealable)
                .map(|c| Person {
                    key: hex(&c.keyhash),
                    how: match c.how {
                        rhtn_model::How::Counterparty => match c.count {
                            1 => "met once".to_string(),
                            n => format!("met {n} times"),
                        },
                        rhtn_model::How::Horizon => "in horizon".to_string(),
                        rhtn_model::How::Introduced => "introduced".to_string(),
                        _ => "contact".to_string(),
                    },
                    by: by.clone(),
                    picture: c.image_format.zip(c.image),
                    subnet: c.subnet.and_then(|s| subnet_name(&s)),
                    offset: c.offset,
                    in_line: c.in_line,
                    alias: c.alias,
                }),
        );
        let people_choices = i.threads.people();
        let held = i.threads.index();
        for e in &held {
            let ch = people_choices.get(&e.peer).cloned().unwrap_or_default();
            if let Some(m) = i
                .threads
                .page(&e.peer, None, 1, HashMap::new())
                .messages
                .pop()
            {
                if !ch.blocked {
                    let who = contact_names
                        .get(&e.peer)
                        .cloned()
                        .unwrap_or_else(|| e.name.clone());
                    let decoded = rhtn_ffi::shell::rich::decode_rich_body(m.text.clone());
                    let snippet = if let Some(f) = decoded.file_offer {
                        format!("📎 {}", f.name)
                    } else if !decoded.text.trim().is_empty() {
                        decoded.text
                    } else {
                        m.text.clone()
                    };
                    let sub = if m.mine {
                        format!("me: {snippet}")
                    } else {
                        snippet
                    };
                    snap.feed.push(screens::FeedItem {
                        by: by.clone(),
                        colour: colour.clone(),
                        title: who,
                        subtitle: sub.chars().take(120).collect(),
                        go: format!("thread:{}", e.peer),
                        unseen: if ch.muted { 0 } else { ch.unread },
                        at: u64::try_from(m.at).unwrap_or(0),
                    });
                }
                snap.last
                    .insert((by.clone(), e.peer.clone()), (m.mine, m.text));
            }
        }
        snap.threads.extend(held);
        snap.chosen.extend(
            people_choices
                .into_iter()
                .map(|(peer, c)| ((by.clone(), peer), c)),
        );
    }
    snap.feed.sort_by_key(|a| std::cmp::Reverse(a.at));
    snap.feed.truncate(30);
    snap
}

/// What this key is in a subnet, in the phone's words for its downline.
fn rank(r: &rhtn_model::Rank) -> String {
    let what = match (r.root, r.operator) {
        (true, true) => "Its root, and its operator.",
        (true, false) => "Its root.",
        (false, true) => "Its operator.",
        (false, false) => "A member.",
    };
    let lines = match r.subordinates {
        0 => "No line of yours is issued here.".to_string(),
        1 => "Your downline here: 1 direct line.".to_string(),
        n => format!("Your downline here: {n} direct lines."),
    };
    format!("{what} {lines}")
}

/// **A message arrived for `i`, kept in `peer`'s thread under `who`**:
/// dropped as it comes where the party is blocked [author, 2026-11-23],
/// unseen until its thread is on screen, and the thread marked
/// `unverified` or not by this arrival, as the phone's is.
#[allow(clippy::too_many_arguments)]
fn arrived(
    up: &Up,
    back: &EventLoopProxy<Said>,
    i: &Ident,
    peer: &str,
    who: &str,
    bytes: &[u8],
    unverified: bool,
) {
    // **kept as the identity it arrived for**
    let t = &i.threads;
    if t.people().get(peer).is_some_and(|c| c.blocked) {
        tracing::info!(target: "attach", peer = &peer[..8], "message.blocked");
        return;
    }
    let text = String::from_utf8_lossy(bytes).into_owned();
    let kept = t
        .append(
            peer,
            &Record::Said {
                mine: false,
                who: who.to_string(),
                text,
                delivery: Delivery::Sent,
                reason: None,
            },
        )
        .and_then(|_| t.list(peer, who));
    if let Err(why) = kept {
        let _ = back.send_event(Said::ToPage(
            false,
            format!("a message from {who} was not kept: {why}"),
        ));
    }
    // **unseen until its thread is on screen**, and seen as it comes
    // while it is
    let showing = *up.place.lock().unwrap().here() == Place::Thread(peer.to_string());
    if let Err(why) = t.choose(peer, |c| {
        c.unverified = unverified;
        if !showing {
            c.unread += 1;
        }
    }) {
        let _ = back.send_event(Said::ToPage(false, format!("not counted: {why}")));
    }
    draw(up, back, false);
}

/// **Tell this desktop's notification service what a resource counts as
/// newly waiting** (`light-client-requirements.md` §8; the phone's
/// `Notify.notices`): for each resource the person allowed to notify
/// them whose count rose and came with a line, while no window of this
/// desktop has the focus; and every count kept as seen, so the next rise
/// is measured from it and a fall is not news.
fn notices(up: &Up, i: &Ident) {
    let path = up
        .dir
        .join(format!("{}-{}.json", NOTICES_SEEN, hex(&i.p.me())));
    let seen: std::collections::BTreeMap<String, u64> = std::fs::read(&path)
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default();
    let held = i.p.resources();
    if !up.focused.load(Ordering::Relaxed) {
        for r in frame::rising(&seen, &held) {
            if frame::notify_allowed(&up.dir, &hex(&r.resource)) {
                notify(&r.instance, r.notice.as_deref().unwrap_or_default());
            }
        }
    }
    let now: std::collections::BTreeMap<String, u64> = held
        .iter()
        .map(|r| (hex(&r.resource), u64::from(r.waiting)))
        .collect();
    if now != seen
        && let Ok(bytes) = serde_json::to_vec(&now)
        && let Err(why) = platform::write_whole(&path, &bytes)
    {
        tracing::warn!(target: "attach", %why, "notices.unkept");
    }
}

/// Where the count each resource was last seen at is kept, per identity:
/// the phone's `Notify.SEEN_STORE`.
const NOTICES_SEEN: &str = "notices-seen";

/// **One notice, through the freedesktop notification service**: the
/// resource's name and its line, and nothing where there is no service.
#[cfg(target_os = "linux")]
fn notify(name: &str, line: &str) {
    use gtk::gio;
    use gtk::glib::{ToVariant, Variant};
    let Ok(bus) = gio::bus_get_sync(gio::BusType::Session, None::<&gio::Cancellable>) else {
        return;
    };
    let hints: HashMap<String, Variant> = HashMap::new();
    let body = (
        "FuerosNet",
        0u32,
        "",
        name,
        line,
        Vec::<String>::new(),
        hints,
        -1i32,
    )
        .to_variant();
    if let Err(why) = bus.call_sync(
        Some("org.freedesktop.Notifications"),
        "/org/freedesktop/Notifications",
        "org.freedesktop.Notifications",
        "Notify",
        Some(&body),
        None,
        gio::DBusCallFlags::NONE,
        2000,
        None::<&gio::Cancellable>,
    ) {
        tracing::warn!(target: "attach", %why, "notice.untold");
    }
}

#[cfg(not(target_os = "linux"))]
fn notify(_name: &str, _line: &str) {}

/// **The kernel's events, for as long as the window is open**: a message
/// kept in its thread as it arrives, and the place redrawn where what it
/// shows changed.  The phone's loop, less the meeting a desktop never
/// holds.
fn pump(up: &Up, back: &EventLoopProxy<Said>, i: &Ident) {
    let p = &i.p;
    while !up.closing.load(Ordering::Relaxed) {
        let Some(e) = p.next_event(2000) else {
            continue;
        };
        match e {
            Kernel::Payload { from, kind, bytes } if kind == kind_application() => {
                let peer = hex(&from);
                let who = p
                    .contacts()
                    .into_iter()
                    .find(|c| c.keyhash[..] == from[..])
                    .and_then(|c| c.alias)
                    .unwrap_or_else(|| peer.chars().take(16).collect());
                arrived(up, back, i, &peer, &who, &bytes, false);
            }
            // **a sender this identity cannot attribute** [author,
            // 2026-11-19]: shown under the alias it carries, marked
            // unverified, and never answered from here, as the phone has it
            Kernel::Unverified {
                from,
                alias,
                kind,
                bytes,
            } if kind == kind_application() => {
                let who = format!("{alias} (unverified)");
                arrived(up, back, i, &hex(&from), &who, &bytes, true);
            }
            Kernel::Payload { kind, bytes, .. } => {
                let _ = back.send_event(Said::ToPage(
                    true,
                    format!(
                        "a payload of kind {kind}, {} bytes, not one this screen reads",
                        bytes.len()
                    ),
                ));
            }
            Kernel::Changed { nouns } => {
                if nouns.contains(&rhtn_model::Noun::Resources) {
                    notices(up, i);
                }
                draw(up, back, false);
            }
            Kernel::Connection(_) => draw(up, back, false),
            Kernel::Peer { what, .. } | Kernel::Conversed { what, .. } => {
                let _ = back.send_event(Said::ToPage(true, what));
            }
            Kernel::Answered {
                refused: Some(why), ..
            } => {
                let _ = back.send_event(Said::ToPage(
                    false,
                    format!("a response was refused: {why}"),
                ));
            }
            _ => {}
        }
    }
}

/// Now, in seconds: what a post's age is said against.
fn now_s() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// **Open a backup and install its archive** (`light-client-requirements.md`
/// §2): the kernel opens it under this identity, scans it for what is past
/// its retention, and refuses one of another identity or a desktop that
/// holds an archive already.  What came back is said, the discard with it.
fn import(up: &Up, back: &EventLoopProxy<Said>, bytes: Vec<u8>) {
    let Some(p) = up.running.lock().unwrap().clone() else {
        let _ = back.send_event(Said::ToPage(false, "this desktop is not set up yet".into()));
        return;
    };
    match p.restore_backup(bytes) {
        Ok(r) => {
            draw(up, back, false);
            let _ = back.send_event(Said::ToPage(true, imported(r.records, r.discarded)));
        }
        Err(why) => {
            let _ = back.send_event(Said::ToPage(
                false,
                format!("the backup was not taken: {why}"),
            ));
        }
    }
}

/// **What an import came to**, said as the phone says it: how much came
/// back, and what the scan deleted on the way in, which is told rather
/// than swallowed (design §13.7.1).
fn imported(records: u64, discarded: u64) -> String {
    let took = format!(
        "{records} record{} came back.",
        if records == 1 { "" } else { "s" }
    );
    match discarded {
        0 => format!("{took} Nothing in it was past its retention."),
        1 => format!(
            "{took} 1 sealed capture was past the window its subject declared, and was \
             deleted on import rather than kept."
        ),
        n => format!(
            "{took} {n} sealed captures were past the window their subjects declared, and \
             were deleted on import rather than kept."
        ),
    }
}

/// **Say something to a party**, as the phone's conversation does: kept as
/// sending first, so it is on the screen at once, then handed to the
/// kernel, and the answer kept as a change to it.
fn send(up: &Up, back: &EventLoopProxy<Said>, to: Vec<u8>, text: String) {
    let peer = hex(&to);
    // **as the identity the conversation is held as**, else the one in
    // focus, where a new one starts (`light-client-requirements.md` §2)
    let Some(Ident { p, threads: t }) = up.for_peer(&peer) else {
        let _ = back.send_event(Said::ToPage(false, "this desktop is not set up yet".into()));
        return;
    };
    let mine = Record::Said {
        mine: true,
        who: "me".into(),
        text: text.clone(),
        delivery: Delivery::Sending,
        reason: None,
    };
    // **what could not be kept is sent all the same**, as the phone sends
    // it [author, 2026-11-29: "Android wins"]: the person is told it was
    // not kept, and a message they meant to send is not held back by this
    // window's storage
    let kept = t.append(&peer, &mine);
    if let Err(why) = &kept {
        let _ = back.send_event(Said::ToPage(false, format!("not kept: {why}")));
    }
    if !t.index().iter().any(|e| e.peer == peer) {
        let _ = t.list(&peer, &peer);
    }
    draw(up, back, false);
    let (delivery, reason) = match p.send(to, kind_application(), text.into_bytes()) {
        Ok(()) => (Delivery::Sent, None),
        Err(why) => (Delivery::Unsent, Some(why.to_string())),
    };
    if let Ok(id) = kept {
        let _ = t.append(
            &peer,
            &Record::Settled {
                id,
                delivery,
                reason,
            },
        );
    }
    draw(up, back, false);
}

/// **Connect to a node already running**, as the phone's attach screen
/// does: the agreement kept by the kernel first, so the node is attached
/// again at every start, then the attach.  The tap that sent this is the
/// choosing of the node; nothing attaches to one unchosen.
fn serve_from(p: &Participant, node: Vec<u8>, address: String) -> Result<(), String> {
    p.agree_to(node.clone(), vec![address.clone()])
        .map_err(|e| format!("the node could not be remembered: {e}"))?;
    attach_to(p, node, vec![address])
}

/// Attach to `node`, sweeping the people this identity knows rather than
/// the infrastructure.
fn attach_to(p: &Participant, node: Vec<u8>, addresses: Vec<String>) -> Result<(), String> {
    let population = p
        .contacts()
        .into_iter()
        .filter(|c| c.how != rhtn_model::How::Infra)
        .map(|c| c.keyhash.to_vec())
        .collect();
    p.attach(node, addresses, population)
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// **What a connection is for, fetched once one is up**: the profiles
/// that name the people and subnets held — what each device fetches for
/// itself rather than being handed (design §23.3). What each node offers
/// the kernel sweeps at the attach itself, unasked [author, 2026-11-23].
/// The refusal, where there is one.
fn sweep(p: &Participant) -> Option<String> {
    if p.attachments().is_empty() {
        return Some("no node is attached".to_string());
    }
    p.request_profiles()
        .err()
        .map(|e| format!("no profiles were asked for: {e}"))
}

/// **Opening a subnet sweeps the node serving it** [author, 2026-11-23:
/// *"Sweep when the user opens the subnet"*], and its page is drawn again
/// with what that found. What could not be reached goes to the
/// diagnostics and not to the person, whose attention is not drawn to the
/// node.
fn opened(up: &Up, back: &EventLoopProxy<Said>, id: &str) {
    // **as the identity that holds the subnet**
    let Some(Ident { p, .. }) = up.for_subnet(id) else {
        return;
    };
    let me = p.me();
    let Some(node) = p.subnets().into_iter().find(|s| hex(&s.id) == id).map(|s| {
        p.serving_in(s.id.to_vec())
            .map(|a| a.serving)
            .or_else(|| s.patron.map(|k| k.to_vec()))
            .unwrap_or_else(|| me.clone())
    }) else {
        return;
    };
    if let Err(why) = p.browse(node) {
        tracing::info!(target: "attach", subnet = &id[..8], why = %why, "subnet.unswept");
    }
    draw(up, back, false);
}

/// Every agreed node across all subnets attached, logging any node that did
/// not answer.
fn reattach(p: &Participant) {
    for a in p.agreed() {
        let node_id = hex(&a.serving);
        if let Err(why) = attach_to(p, a.serving, a.addresses) {
            tracing::warn!(target: "attach", node = &node_id[..node_id.len().min(8)], %why, "reattach.failed");
        }
    }
}

/// How the command line is used, in this build.
#[cfg(not(feature = "fieldtest"))]
const USAGE: &str = "[--at ADDRESS] [DIRECTORY]";
#[cfg(feature = "fieldtest")]
const USAGE: &str = "[--at ADDRESS] [--phrase-from FILE [--phrase-for NAME]] [DIRECTORY]";

/// What the command line says.
#[derive(Default)]
struct Args {
    /// The local address a pairing offers.
    at: Option<std::net::IpAddr>,
    /// The directory this desktop keeps its state in.
    dir: Option<String>,
    /// **A phrase to restore from, read from a file** — a field-test
    /// build's alone, for the bench's test identities; a releasable build
    /// does not know the flag.
    phrase: Option<Zeroizing<String>>,
}

/// The command line: an address named with `--at`, a directory, and in a
/// field-test build a phrase file with `--phrase-from` and which of its
/// entries with `--phrase-for`.
fn arguments(mut args: impl Iterator<Item = String>) -> Result<Args, String> {
    let mut out = Args::default();
    #[cfg(feature = "fieldtest")]
    let (mut from, mut entry): (Option<String>, Option<String>) = (None, None);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--at" => {
                let v = args.next().ok_or("--at names an address")?;
                out.at = Some(v.parse().map_err(|_| format!("{v} is not an address"))?);
            }
            #[cfg(feature = "fieldtest")]
            "--phrase-from" => from = Some(args.next().ok_or("--phrase-from names a file")?),
            #[cfg(feature = "fieldtest")]
            "--phrase-for" => entry = Some(args.next().ok_or("--phrase-for names an entry")?),
            flag if flag.starts_with("--") => return Err(format!("{flag} is not a flag")),
            _ => {
                if out.dir.replace(a).is_some() {
                    return Err("one directory at most".into());
                }
            }
        }
    }
    #[cfg(feature = "fieldtest")]
    match (from, entry) {
        (Some(file), entry) => {
            let text =
                Zeroizing::new(std::fs::read_to_string(&file).map_err(|e| format!("{file}: {e}"))?);
            out.phrase = Some(phrase::from_file(&text, entry.as_deref())?);
        }
        (None, Some(_)) => return Err("--phrase-for picks from a --phrase-from file".into()),
        (None, None) => {}
    }
    Ok(out)
}

/// The kernel's own state, in a directory of its own beside what the
/// window keeps.
fn state(dir: &Path) -> PathBuf {
    dir.join("state")
}

/// A refusal, with the keyring's reason where custody was what failed.
fn custody_said(keyring: &Keyring, why: String) -> String {
    match keyring.why() {
        Some(k) => format!("{why}\n{k}"),
        None => why,
    }
}

/// **A web view in `window`.**  On Linux it goes into the GTK box tao
/// gives every window, as wry's own example does: built as a bare X11 child
/// it drew nothing on this bench (a Quadro under nouveau, WebKitGTK 2.52),
/// and the box serves Wayland as well.
fn web_view(builder: WebViewBuilder, window: &tao::window::Window) -> wry::Result<wry::WebView> {
    #[cfg(target_os = "linux")]
    {
        use tao::platform::unix::WindowExtUnix;
        use wry::WebViewBuilderExtUnix;
        let vbox = window.default_vbox().expect("tao gives every window a box");
        builder.build_gtk(vbox)
    }
    #[cfg(not(target_os = "linux"))]
    builder.build(window)
}

/// A provider's own console, in a window of its own.
fn open_console(
    target: &tao::event_loop::EventLoopWindowTarget<Said>,
    provider: &str,
) -> Result<(tao::window::Window, wry::WebView), Box<dyn std::error::Error>> {
    let url = rhtn_desktop::console_of(provider)
        .ok_or_else(|| format!("{provider} is not a provider this build drives"))?;
    let w = WindowBuilder::new()
        .with_title(format!("{provider} — the provider's own console"))
        .with_inner_size(LogicalSize::new(1100.0, 900.0))
        .build(target)?;
    let v = web_view(WebViewBuilder::new().with_url(url), &w)?;
    Ok((w, v))
}

/// **Open a resource** (`light-client-requirements.md` §8): its `GET /`
/// carried first, off the drawing thread, so what is not delivered or not
/// a page is said in the main window and no window opens for it; then the
/// question about its code where its page declares code and the person has
/// not answered; then the window.
fn open(
    p: &Arc<Participant>,
    back: &EventLoopProxy<Said>,
    root: &Path,
    node: Vec<u8>,
    resource: Vec<u8>,
    name: String,
    path: &str,
) {
    let first = frame::compose("GET", path, None, b"");
    let answer = match carry(p, root, &node, &resource, first, &name, back) {
        Ok(a) => a,
        Err(why) => {
            let _ = back.send_event(Said::ToPage(false, format!("{name}: {why}")));
            return;
        }
    };
    let shown = frame::served(&answer, false);
    let page = match &answer.page {
        Some(page) if answer.status == 0 && answer.unreadable.is_none() => page,
        _ => {
            let why = shown
                .headers
                .iter()
                .find(|(n, _)| n == frame::CARRIED)
                .map(|_| String::from_utf8_lossy(&shown.body).trim().to_string())
                .unwrap_or_default();
            let _ = back.send_event(Said::ToPage(false, format!("{name}: {why}")));
            return;
        }
    };
    if page.shape == PageShape::Other {
        offer(back, &name, page);
        return;
    }
    let key = hex(&resource);
    let kept = frame::script_allowed(root, &key);
    let allowed = match kept {
        Some(a) => a,
        None if page.runs_script => {
            let (tx, rx) = channel();
            let yes = back
                .send_event(Said::Ask(format!("{name}: {}", frame::script_asks()), tx))
                .is_ok()
                && rx.recv().unwrap_or(false);
            if let Err(why) = frame::keep_script(root, &key, yes) {
                let _ = back.send_event(Said::ToPage(false, format!("not remembered: {why}")));
            }
            yes
        }
        None => false,
    };
    let _ = back.send_event(Said::Frame(Framed {
        by: p.me(),
        node,
        resource,
        name,
        first: frame::served(&answer, allowed),
        allowed,
    }));
}

/// **Whether this desktop signs** [author, 2026-11-24]: restored from the
/// phrase it does, paired from the phone it declines. Set once, when the
/// start decides which it is.
static SIGNS: AtomicBool = AtomicBool::new(false);

/// **One request carried to a resource**, and every ask it answers with
/// answered (§8.1) as D-01 has the desktop answer them [author,
/// 2026-11-24]: `import` a file picked [2026-11-26], `export` a file
/// saved, `notify` a standing permission, `sign` on a restored desktop,
/// `scan` from a connected scanner or an image picked. Every other device
/// utility is declined with this desktop's not having it as the reason —
/// an answer the resource sees, never a silence — and the person is told
/// what was asked.
fn carry(
    p: &Participant,
    root: &Path,
    node: &[u8],
    resource: &[u8],
    message: Vec<u8>,
    name: &str,
    back: &EventLoopProxy<Said>,
) -> Result<ResourceAnswer, String> {
    let mut a = p
        .request_resource(node.to_vec(), resource.to_vec(), message)
        .map_err(|e| e.to_string())?;
    // **a bound on a resource asking in a loop**, and only that: each ask
    // here is answered before the next, so §8.1's eight unanswered is not
    // it. The test resource asks eleven in a row; this client's own
    // number, not the protocol's
    for _ in 0..ASKS_RUNNING {
        let Some(ask) = a.ask.take() else {
            return Ok(a);
        };
        let outcome = match ask.utility.as_str() {
            "import" => importing(back, name, &ask),
            "export" => exporting(back, name, &ask),
            "notify" => allowing(back, root, name, &ask),
            "sign" => signing(back, name, &ask),
            "scan" => scanning(back, name, &ask),
            "capture" => capturing(back, root, name, &ask),
            _ => declining(back, name, &ask),
        };
        a = p
            .answer_utility(ask.id, outcome)
            .map_err(|e| e.to_string())?;
    }
    Err(format!(
        "it asked {ASKS_RUNNING} times running, and nothing was shown"
    ))
}

/// **A fresh photograph captured on this desktop** (§8.1's `capture`, `D-01`,
/// `B-03`/`B-51`): verifies the resource accepts `image/jpeg` before prompting
/// or opening `/dev/video0`, asks the person with the resource's declared
/// purpose and retention, then captures one JPEG into a private `0700`
/// scratch directory. Per D-01, `capture` is the webcam or declined — never a
/// file upload.
fn capturing(
    back: &EventLoopProxy<Said>,
    root: &Path,
    name: &str,
    ask: &rhtn_ffi::client::UtilityAsk,
) -> UtilityOutcome {
    let declined = |why: String| UtilityOutcome::Declined { reason: why };
    if !Path::new("/dev/video0").exists() {
        return declined(frame::NO_UTILITY.into());
    }
    if !frame::takes(&ask.media, "image/jpeg") {
        return declined("the resource does not take image/jpeg".into());
    }
    let question = format!(
        "{name} wants a fresh capture (purpose: {}; retention: {}). Allow?",
        ask.purpose, ask.retention
    );
    let (tx, rx) = channel();
    if back.send_event(Said::Ask(question, tx)).is_err() || !rx.recv().unwrap_or(false) {
        return declined("declined".into());
    }
    let (media, bytes) = match capture_webcam(&state(root).join("capture-tmp")) {
        Ok(got) => got,
        Err(why) => return declined(format!("camera capture failed: {why}")),
    };
    if bytes.len() > rhtn_ffi::native::RESULT_BYTES {
        return declined("the capture is larger than this desktop can send".into());
    }
    UtilityOutcome::Bytes { media, bytes }
}

/// Capture one JPEG still frame from `/dev/video0` via `fswebcam` or `ffmpeg`
/// into a private (`0700`) scratch directory when a V4L2 camera device and
/// tool are present on Linux.
fn capture_webcam(scratch_dir: &Path) -> Result<(String, Vec<u8>), String> {
    if !Path::new("/dev/video0").exists() {
        return Err("no /dev/video0".into());
    }
    crate::platform::create_private(scratch_dir)?;
    let tmp = scratch_dir.join(format!(
        "capture-{}-{}.jpg",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos())
    ));
    let out_path = tmp.to_string_lossy().into_owned();
    let tried = std::process::Command::new("fswebcam")
        .args(["-q", "--no-banner", "-d", "/dev/video0", &out_path])
        .status()
        .ok()
        .filter(|s| s.success())
        .or_else(|| {
            std::process::Command::new("ffmpeg")
                .args([
                    "-y",
                    "-loglevel",
                    "error",
                    "-f",
                    "video4linux2",
                    "-i",
                    "/dev/video0",
                    "-frames:v",
                    "1",
                    &out_path,
                ])
                .status()
                .ok()
                .filter(|s| s.success())
        });
    if tried.is_none() {
        let _ = std::fs::remove_file(&tmp);
        return Err("no webcam capture tool".into());
    }
    let bytes = std::fs::read(&tmp).map_err(|e| e.to_string());
    let _ = std::fs::remove_file(&tmp);
    Ok(("image/jpeg".into(), bytes?))
}

/// **What this desktop has not got**, declined with that as the reason and
/// the person told what was asked: a resource wanting it of the phone
/// says so on its own page [author, 2026-11-24].
fn declining(
    back: &EventLoopProxy<Said>,
    name: &str,
    ask: &rhtn_ffi::client::UtilityAsk,
) -> UtilityOutcome {
    let _ = back.send_event(Said::ToPage(
        false,
        format!(
            "{name} asked for `{}`, which this desktop has not got; it was told so",
            ask.utility
        ),
    ));
    UtilityOutcome::Declined {
        reason: frame::NO_UTILITY.into(),
    }
}

/// **The question put, and its yes**: a refusal of the asking is a no.
fn asked_yes(back: &EventLoopProxy<Said>, question: String) -> bool {
    let (tx, rx) = channel();
    back.send_event(Said::Ask(question, tx)).is_ok() && rx.recv().unwrap_or(false)
}

/// **A copy of what the resource holds, handed over as a file** (§8.1's
/// `export`): the person's yes is the answer, and the file the resource
/// then answers with is offered for saving as any file it answers with is
/// ([`offer`]).
fn exporting(
    back: &EventLoopProxy<Said>,
    name: &str,
    ask: &rhtn_ffi::client::UtilityAsk,
) -> UtilityOutcome {
    let q = frame::question(
        name,
        "to hand you a copy of what it holds, as a file you then choose where to keep",
        &ask.purpose,
        &ask.retention,
        "Take the file",
    );
    if asked_yes(back, q) {
        UtilityOutcome::Approved
    } else {
        UtilityOutcome::Declined {
            reason: "declined".into(),
        }
    }
}

/// **Standing permission to show this resource's notifications** (§8.1's
/// `notify`), given where this desktop has a notification service and
/// kept per resource as the phone keeps it.
fn allowing(
    back: &EventLoopProxy<Said>,
    root: &Path,
    name: &str,
    ask: &rhtn_ffi::client::UtilityAsk,
) -> UtilityOutcome {
    let declined = |why: &str| UtilityOutcome::Declined { reason: why.into() };
    if !notifications_shown() {
        return declined("this desktop has no notification service running");
    }
    let q = frame::question(
        name,
        "for standing permission to show you its notifications",
        &ask.purpose,
        &ask.retention,
        "Allow it",
    );
    if !asked_yes(back, q) {
        return declined("declined");
    }
    if let Err(why) = frame::keep_notify(root, &hex(&ask.resource)) {
        let _ = back.send_event(Said::ToPage(false, format!("not kept: {why}")));
        return declined("this desktop could not keep the permission");
    }
    UtilityOutcome::Approved
}

/// **A signature over the resource's exact bytes** (§8.1's `sign`), under
/// the key this device holds for that resource alone, **on a restored
/// desktop only** [author, 2026-11-24]: a paired one declines, the phone
/// being the signing device. The person reads what they sign.
fn signing(
    back: &EventLoopProxy<Said>,
    name: &str,
    ask: &rhtn_ffi::client::UtilityAsk,
) -> UtilityOutcome {
    let declined = |why: &str| UtilityOutcome::Declined { reason: why.into() };
    if !SIGNS.load(Ordering::Relaxed) {
        let _ = back.send_event(Said::ToPage(
            false,
            format!(
                "{name} asked for a signature, which a paired desktop does not give; it was told so"
            ),
        ));
        return declined(frame::PAIRED_SIGNS_NOT);
    }
    let Some(payload) = ask.payload.as_deref() else {
        return declined("it named nothing to sign");
    };
    let q = frame::question(
        name,
        &format!(
            "you to sign {}, under this desktop's key for it and not your network identity",
            frame::payload_shown(payload)
        ),
        &ask.purpose,
        &ask.retention,
        "Sign it",
    );
    if asked_yes(back, q) {
        UtilityOutcome::Approved
    } else {
        declined("declined")
    }
}

/// **A document scanned** (§8.1's `scan`) [author, 2026-11-24]: from the
/// scanner this computer has connected where it has one, and an image the
/// person picks where it has none. Handed over as an image either way,
/// since this desktop reads no text out of it and makes no PDF.
fn scanning(
    back: &EventLoopProxy<Said>,
    name: &str,
    ask: &rhtn_ffi::client::UtilityAsk,
) -> UtilityOutcome {
    let declined = |why: String| UtilityOutcome::Declined { reason: why };
    let images = frame::scan_media(&ask.media);
    if images.is_empty() {
        return declined(format!(
            "it asks for {} and this desktop hands a scan over as an image",
            ask.media.join(" or ")
        ));
    }
    let scanner = scanner();
    let what = match &scanner {
        Some((_, model)) => format!("for a document scanned on {model}"),
        None => "for a document scanned. This computer has no scanner connected, so it is an \
                 image of the document you pick"
            .to_string(),
    };
    let act = if scanner.is_some() {
        "Put the document in and scan it"
    } else {
        "Pick an image"
    };
    if !asked_yes(
        back,
        frame::question(name, &what, &ask.purpose, &ask.retention, act),
    ) {
        return declined("declined".into());
    }
    let (media, bytes) = match scanner {
        Some((device, _)) => {
            let format = if frame::takes(&images, "image/png") {
                "png"
            } else {
                "jpeg"
            };
            match scan(&device, format) {
                Ok(b) => (format!("image/{format}"), b),
                Err(why) => return declined(format!("the scanner did not scan: {why}")),
            }
        }
        None => {
            let (tx, rx) = channel();
            if back.send_event(Said::Pick(images.clone(), tx)).is_err() {
                return declined("this desktop offers no file picker".into());
            }
            let Some(path) = rx.recv().ok().flatten() else {
                return declined("no image was picked".into());
            };
            let Ok(bytes) = std::fs::read(&path) else {
                return declined("this desktop would not open that file".into());
            };
            (media_of(&path, &bytes), bytes)
        }
    };
    if bytes.len() > rhtn_ffi::native::RESULT_BYTES {
        return declined("the scan is larger than this desktop can send".into());
    }
    if !frame::takes(&images, &media) || !frame::takes(&ask.media, &media) {
        return declined(format!("the image is {media}, which it did not ask for"));
    }
    let _ = back.send_event(Said::ToPage(true, format!("{name} was handed a scan")));
    UtilityOutcome::Bytes { media, bytes }
}

/// **The scanner this computer has connected**, as SANE lists it, or
/// none: the first device `scanimage -L` names, and what it says the
/// device is, which is what a person recognises.
fn scanner() -> Option<(String, String)> {
    let out = std::process::Command::new("scanimage")
        .arg("-L")
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .output()
        .ok()?;
    String::from_utf8_lossy(&out.stdout).lines().find_map(|l| {
        let rest = l.strip_prefix("device `")?;
        let (device, said) = rest.split_once('\'')?;
        let model = said.trim().strip_prefix("is a ").unwrap_or(said.trim());
        Some((device.to_string(), model.to_string()))
    })
}

/// One page scanned on `device`, as `format`.
fn scan(device: &str, format: &str) -> Result<Vec<u8>, String> {
    let out = std::process::Command::new("scanimage")
        .args(["-d", device, &format!("--format={format}")])
        .stdin(std::process::Stdio::null())
        .output()
        .map_err(|e| e.to_string())?;
    if !out.status.success() || out.stdout.is_empty() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    Ok(out.stdout)
}

/// **Whether this desktop has a notification service**, by asking the
/// freedesktop one on the session bus to name itself.
#[cfg(target_os = "linux")]
fn notifications_shown() -> bool {
    use gtk::gio;
    let Ok(bus) = gio::bus_get_sync(gio::BusType::Session, None::<&gio::Cancellable>) else {
        return false;
    };
    bus.call_sync(
        Some("org.freedesktop.Notifications"),
        "/org/freedesktop/Notifications",
        "org.freedesktop.Notifications",
        "GetServerInformation",
        None,
        None,
        gio::DBusCallFlags::NONE,
        2000,
        None::<&gio::Cancellable>,
    )
    .is_ok()
}

#[cfg(not(target_os = "linux"))]
fn notifications_shown() -> bool {
    false
}

/// **Offer what a resource answered with for saving** (the phone's "Save
/// to a file"): named in the main window with its declared type and size,
/// and kept only on the person's yes, through a save dialog. Asked off
/// the thread that carried the answer, which does not wait for it.
fn offer(back: &EventLoopProxy<Said>, name: &str, page: &rhtn_ffi::client::ResourcePage) {
    if page.body.is_empty() {
        let _ = back.send_event(Said::ToPage(
            true,
            format!("{name} answered with {}", frame::named(page)),
        ));
        return;
    }
    let back = back.clone();
    let question = format!(
        "{name} answered with {}. Save it to a file?",
        frame::named(page)
    );
    let offered = Offered {
        suggested: frame::suggested(name, page.media.as_deref()),
        body: page.body.clone(),
    };
    std::thread::spawn(move || {
        let (tx, rx) = channel();
        if back.send_event(Said::Ask(question, tx)).is_ok() && rx.recv().unwrap_or(false) {
            let _ = back.send_event(Said::Save(offered));
        }
    });
}

/// **The save dialog**, on the drawing thread where the toolkit lives:
/// the place is the person's to choose, a file already there is replaced
/// only on their word, and what came of it is said.
#[cfg(target_os = "linux")]
fn save(offered: Offered) -> Result<Option<PathBuf>, String> {
    use gtk::prelude::*;
    let dialog = gtk::FileChooserNative::new(
        Some("Save what the resource answered with"),
        None::<&gtk::Window>,
        gtk::FileChooserAction::Save,
        Some("Save"),
        Some("Cancel"),
    );
    dialog.set_current_name(&offered.suggested);
    dialog.set_do_overwrite_confirmation(true);
    let chosen = (dialog.run() == gtk::ResponseType::Accept)
        .then(|| dialog.filename())
        .flatten();
    dialog.destroy();
    let Some(path) = chosen else {
        return Ok(None);
    };
    std::fs::write(&path, &offered.body).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(Some(path))
}

/// Elsewhere there is no dialog yet, and nothing is written.
#[cfg(not(target_os = "linux"))]
fn save(_: Offered) -> Result<Option<PathBuf>, String> {
    Err("this desktop has no save dialog on this platform yet".into())
}

/// **A file the person picks, handed to the resource that asked**
/// (§8.1's `import`), as the phone hands one: the ask put whole, then the
/// picker, then the file under the type this computer reads it as. A no,
/// a cancel, a file too large or of a type the ask does not take is a
/// refusal saying which.
fn importing(
    back: &EventLoopProxy<Said>,
    name: &str,
    ask: &rhtn_ffi::client::UtilityAsk,
) -> UtilityOutcome {
    let declined = |why: String| UtilityOutcome::Declined { reason: why };
    // the picker is the toolkit's, and only Linux's is built
    if cfg!(not(target_os = "linux")) {
        return declined(frame::NO_UTILITY.into());
    }
    let question = frame::import_question(name, &ask.purpose, &ask.retention, &ask.media);
    let (tx, rx) = channel();
    if back.send_event(Said::Ask(question, tx)).is_err() || !rx.recv().unwrap_or(false) {
        return declined("declined".into());
    }
    let (tx, rx) = channel();
    if back.send_event(Said::Pick(ask.media.clone(), tx)).is_err() {
        return declined("this desktop offers no file picker".into());
    }
    let Some(path) = rx.recv().ok().flatten() else {
        return declined("no file was picked".into());
    };
    let size = std::fs::metadata(&path)
        .map(|m| m.len())
        .unwrap_or(u64::MAX);
    if size > rhtn_ffi::native::RESULT_BYTES as u64 {
        return declined("that file is larger than this desktop can send".into());
    }
    let Ok(bytes) = std::fs::read(&path) else {
        return declined("this desktop would not open that file".into());
    };
    let media = media_of(&path, &bytes);
    if !frame::takes(&ask.media, &media) {
        return declined(format!(
            "the file picked is {media}, which it did not ask for"
        ));
    }
    let _ = back.send_event(Said::ToPage(
        true,
        format!("{name} was handed {}", path.display()),
    ));
    UtilityOutcome::Bytes { media, bytes }
}

/// **The file picker**, on the drawing thread where the toolkit lives,
/// offering the types the ask takes.
#[cfg(target_os = "linux")]
fn pick(media: &[String]) -> Option<PathBuf> {
    use gtk::prelude::*;
    let dialog = gtk::FileChooserNative::new(
        Some("Pick the file to hand over"),
        None::<&gtk::Window>,
        gtk::FileChooserAction::Open,
        Some("Hand it over"),
        Some("Cancel"),
    );
    if !media.is_empty() {
        let filter = gtk::FileFilter::new();
        filter.set_name(Some(&media.join(", ")));
        for m in media {
            filter.add_mime_type(m);
        }
        dialog.add_filter(filter);
    }
    let chosen = (dialog.run() == gtk::ResponseType::Accept)
        .then(|| dialog.filename())
        .flatten();
    dialog.destroy();
    chosen
}

/// Elsewhere there is no picker yet, and nothing is picked.
#[cfg(not(target_os = "linux"))]
fn pick(_: &[String]) -> Option<PathBuf> {
    None
}

/// **The type a picked file is handed over as**: what the platform reads
/// it as from its name and its first bytes, as the phone hands over its
/// content resolver's type.
#[cfg(target_os = "linux")]
fn media_of(path: &Path, bytes: &[u8]) -> String {
    let (kind, _) = gtk::gio::content_type_guess(Some(path), bytes);
    gtk::gio::content_type_get_mime_type(&kind)
        .map(|m| m.to_string())
        .unwrap_or_else(|| "application/octet-stream".into())
}

#[cfg(not(target_os = "linux"))]
fn media_of(_: &Path, _: &[u8]) -> String {
    "application/octet-stream".into()
}

/// How many asks in a row one request may meet before the desktop stops
/// answering them ([`carry`]).
const ASKS_RUNNING: usize = 32;

/// **Reach the instance `by` runs** [author, 2026-11-26]: on a restored
/// desktop alone, at the machine its own endpoint record names, through a
/// tunnel opened with the host control key it derives, and with what the
/// instance declares read first.
fn reach(up: &Up, by: &[u8]) -> Result<Operating, String> {
    if !SIGNS.load(Ordering::Relaxed) {
        return Err(
            "this desktop was paired and derives no key for the machine; the phone \
                    administers it"
                .into(),
        );
    }
    let p = up.by(by).map(|i| i.p).ok_or("no such identity here")?;
    let me = hex(&p.me());
    let addresses = p
        .instances()
        .into_iter()
        .find(|i| hex(&i.keyhash) == me)
        .map(|i| i.addresses)
        .unwrap_or_default();
    let machine = operate::machine(&addresses)
        .ok_or("this identity's endpoint record names no address this desktop holds")?;
    let surface = operate::Surface::open(machine.clone(), p.clone())?;
    let (code, body) = surface.exchange(
        "GET",
        "/node/acts",
        None,
        b"",
        std::time::Duration::from_secs(15),
    )?;
    let text = String::from_utf8_lossy(&body).to_string();
    if code != 200 {
        return Err(format!("it answered {code}: {}", text.trim()));
    }
    let packages = surface
        .exchange(
            "GET",
            "/node/packages",
            None,
            b"",
            std::time::Duration::from_secs(10),
        )
        .ok()
        .filter(|(c, _)| *c == 200)
        .map(|(_, b)| operate::parse_packages(&String::from_utf8_lossy(&b)))
        .unwrap_or_default();
    Ok(Operating {
        by: by.to_vec(),
        label: format!("The node at {machine}"),
        surface: Arc::new(surface),
        declared: operate::read(&text)?,
        packages,
        people: people(&p),
    })
}

/// **Who a member field offers** [author, 2026-11-28]: this identity
/// first, then everyone it holds as a contact, each by the name they go
/// by or the start of their key where none has been received.
fn people(p: &Participant) -> Vec<operate::Person> {
    let me = operate::Person {
        hex: hex(&p.me()),
        name: p.default_alias().unwrap_or_default(),
    };
    let held: Vec<operate::Person> = p
        .contacts()
        .into_iter()
        .map(|c| operate::Person {
            hex: hex(&c.keyhash),
            name: c.alias.unwrap_or_default(),
        })
        .collect();
    rhtn_ffi::shell::acts::people(Some(&me), &held, "")
}

/// **The operator window**: every act the instance declares, drawn as a
/// form, what it sends coming back here by the window's id.
fn open_operator(
    target: &tao::event_loop::EventLoopWindowTarget<Said>,
    o: Operating,
    back: EventLoopProxy<Said>,
) -> Result<OperatorWindow, Box<dyn std::error::Error>> {
    let w = WindowBuilder::new()
        .with_title(format!("{} — administered from this desktop", o.label))
        .with_inner_size(LogicalSize::new(900.0, 900.0))
        .build(target)?;
    let id = w.id();
    let view = web_view(
        WebViewBuilder::new()
            .with_html(operate::page(&o.label, &o.declared, &o.people))
            .with_ipc_handler(move |request| {
                let _ = back.send_event(Said::Operator(id, request.into_body()));
            })
            .with_new_window_req_handler(|_, _| wry::NewWindowResponse::Deny)
            .with_download_started_handler(|_, _| false),
        &w,
    )?;
    Ok(OperatorWindow {
        by: o.by,
        window: w,
        view,
        surface: o.surface,
        declared: Arc::new(Mutex::new(o.declared)),
        packages: Arc::new(Mutex::new(o.packages)),
        own: None,
    })
}

/// **The instance's own page, framed** (`infra-client-requirements.md`
/// §8.3), as the phone's `NodePageActivity` frames it: carried over
/// `rhtn-reach`, script refused by policy whatever the markup says, a
/// navigation off its one origin not followed, and a control bouncing
/// to the operator window as the act it names.
fn open_own_page(
    target: &tao::event_loop::EventLoopWindowTarget<Said>,
    surface: &Arc<operate::Surface>,
    operator: tao::window::WindowId,
    back: EventLoopProxy<Said>,
    initial_path: &str,
) -> Result<(tao::window::Window, wry::WebView), Box<dyn std::error::Error>> {
    let w = WindowBuilder::new()
        .with_title("The node's own page")
        .with_inner_size(LogicalSize::new(900.0, 820.0))
        .build(target)?;
    let surface = surface.clone();
    let view = web_view(
        WebViewBuilder::new()
            .with_asynchronous_custom_protocol(operate::PAGE_SCHEME.into(), move |_, request, responder| {
                let path = request
                    .uri()
                    .path_and_query()
                    .map_or("/".to_string(), |p| p.as_str().to_string());
                let method = request.method().as_str().to_string();
                let media = request
                    .headers()
                    .get("content-type")
                    .and_then(|v| v.to_str().ok())
                    .map(String::from);
                let body = request.body().clone();
                let surface = surface.clone();
                std::thread::spawn(move || {
                    let answered = surface.exchange(
                        &method,
                        &path,
                        media.as_deref(),
                        &body,
                        std::time::Duration::from_secs(30),
                    );
                    let (status, body) = answered.unwrap_or_else(|e| (502, format!("{e}\n").into_bytes()));
                    let r = Response::builder()
                        .status(status)
                        .header("content-type", "text/html; charset=utf-8")
                        // **no script, whatever the page carries**: the
                        // instance is the party this frame is against
                        .header(
                            "content-security-policy",
                            "default-src 'self'; script-src 'none'; style-src 'self' 'unsafe-inline'",
                        )
                        .body(body)
                        .unwrap_or_else(|_| Response::builder().status(StatusCode::BAD_GATEWAY).body(Vec::new()).unwrap());
                    responder.respond(r);
                });
            })
            .with_navigation_handler(move |url| {
                if let Some((name, query)) = operate::bounced(&url) {
                    let _ = back.send_event(Said::Bounced(operator, name, query));
                    return false;
                }
                url == operate::PAGE_ORIGIN || url.starts_with(&format!("{}/", operate::PAGE_ORIGIN))
            })
            .with_proxy_config(wry::ProxyConfig::Http(wry::ProxyEndpoint {
                host: rhtn_desktop::window::NOWHERE.0.into(),
                port: rhtn_desktop::window::NOWHERE.1.into(),
            }))
            .with_new_window_req_handler(|_, _| wry::NewWindowResponse::Deny)
            .with_download_started_handler(|_, _| false)
            .with_url(format!("{}{initial_path}", operate::PAGE_ORIGIN)),
        &w,
    )?;
    // Apply the same WebKitGTK engine-level hardening (WebRTC, media streams,
    // and JavaScript disabled) as framed resources and Android's NodePageActivity.
    rhtn_desktop::window::harden(&view, false);
    Ok((w, view))
}

/// **An offering, read into the install's form** (`rhtn_ffi::native::offering`):
/// either upgrading an existing installed package in place (preserving its
/// resource identity, port, grants, and storage) or minting a fresh resource
/// identity. Fills the form for confirmation; nothing is installed until sent.
fn offered(
    by: &[u8],
    text: &str,
    declared: &operate::Declared,
    packages: &std::collections::HashMap<String, operate::InstalledPackage>,
    upgrade_resource: Option<&str>,
    fresh: bool,
) -> String {
    use rhtn_ffi::shell::offering;
    match rhtn_ffi::native::offering::parse(text) {
        Err(r) => operate::said_script("offering", None, false, &offering::unread(r.say())),
        Ok(o) => {
            let o = offering::Offered {
                name: o.name,
                image: o.image,
                authority: o.authority,
                port: o.port,
                manifest: o.manifest,
            };
            let summary = rhtn_ffi::shell::store::manifest_summary(o.manifest.clone());
            let raw_manifest = o.manifest.clone();
            let shown = offering::shown(o.clone());

            let matching_hosted = declared.resources.iter().find(|h| {
                h.installed && h.authority.trim().eq_ignore_ascii_case(o.authority.trim())
            });
            let chosen_upgrade = if fresh {
                None
            } else if let Some(res) = upgrade_resource {
                declared
                    .resources
                    .iter()
                    .find(|h| h.installed && h.resource.eq_ignore_ascii_case(res))
                    .map(|h| (h.resource.clone(), h.authority.clone()))
                    .or_else(|| {
                        packages
                            .get(&res.to_ascii_lowercase())
                            .map(|p| (p.resource.clone(), p.authority.clone()))
                    })
            } else {
                matching_hosted.map(|h| (h.resource.clone(), h.authority.clone()))
            };

            let (resource_id, authority_val, port_val, review_mode, note) =
                if let Some((ref res, ref existing_auth)) = chosen_upgrade {
                    let pkg = packages.get(&res.to_ascii_lowercase());
                    let existing_port = pkg.map(|p| p.port.clone()).unwrap_or_default();
                    let same_image = pkg.is_some_and(|p| !p.image.is_empty() && p.image == o.image);
                    let auth = if existing_auth.is_empty() {
                        shown.authority.clone()
                    } else {
                        existing_auth.clone()
                    };
                    let short = &res[..res.len().min(12)];
                    let note = format!(
                        "Upgrading existing {auth} ({short}…) in place — resource identity, \
                         permissions, and storage will be preserved."
                    );
                    (
                        res.clone(),
                        auth,
                        existing_port,
                        operate::ReviewMode::Upgrade {
                            resource: res.as_str(),
                            authority: existing_auth.as_str(),
                            same_image,
                            offering_text: text,
                        },
                        note,
                    )
                } else {
                    let matched =
                        matching_hosted.map(|h| (h.resource.as_str(), h.authority.as_str()));
                    (
                        rhtn_ffi::client::fresh_resource_keyhash(),
                        shown.authority.clone(),
                        shown.port.clone(),
                        operate::ReviewMode::Fresh {
                            matching: matched,
                            offering_text: text,
                        },
                        shown.minted.clone(),
                    )
                };

            let values: Vec<(String, String)> =
                offering::fields(&o, &resource_id, &hex(by), &authority_val, &port_val)
                    .into_iter()
                    .map(|g| (g.name, g.value))
                    .collect();
            format!(
                "{}{}{}",
                operate::review_script(&summary, &raw_manifest, &review_mode),
                operate::fill_script("install", None, &values),
                operate::said_script(
                    "offering",
                    None,
                    true,
                    &format!("{}\n\n{note}", shown.narration),
                )
            )
        }
    }
}

/// **Send one act** over the tunnel, with what it brings derived for this
/// act alone, and the operator window told what the instance said and
/// drawn again from what it declares now.
#[allow(clippy::too_many_arguments)]
fn invoke(
    p: &Participant,
    surface: &operate::Surface,
    declared: &Mutex<operate::Declared>,
    packages: &Mutex<std::collections::HashMap<String, operate::InstalledPackage>>,
    id: tao::window::WindowId,
    name: &str,
    resource: Option<&str>,
    fields: &[(String, String)],
    back: &EventLoopProxy<Said>,
) {
    let say = |ok: bool, text: &str| {
        let _ = back.send_event(Said::OperatorSay(
            id,
            operate::said_script(name, resource, ok, text),
        ));
    };
    let act = declared.lock().unwrap().act(name, resource).cloned();
    let Some(act) = act else {
        return say(false, "this node no longer declares that act");
    };
    if let Some(why) = operate::undrawable(&act) {
        return say(false, &why);
    }
    let mut body = match operate::body(&act, fields) {
        Ok(b) => b,
        Err(why) => return say(false, &why),
    };
    // **the credential, derived for this act and held no longer**
    if matches!(
        act.brings,
        operate::Brings::HostKey | operate::Brings::SignedRunner
    ) {
        match p.host_runner_private_key() {
            Ok(k) => body.push(("key".into(), k)),
            Err(e) => {
                return say(
                    false,
                    &format!("this desktop could not derive the machine's key: {e}"),
                );
            }
        }
    }
    if act.brings == operate::Brings::SignedRunner {
        match p.host_runner_refresh() {
            Ok(r) => {
                body.push(("runner".into(), r.runner));
                body.push(("signature".into(), r.signature));
            }
            Err(e) => {
                return say(
                    false,
                    &format!("this desktop could not sign its runner: {e}"),
                );
            }
        }
    }
    let sent = operate::form(&body);
    for (_, v) in &mut body {
        zeroize::Zeroize::zeroize(v);
    }
    let answered = surface.exchange(
        "POST",
        &format!("/node/act/{name}"),
        Some("application/x-www-form-urlencoded"),
        &sent,
        std::time::Duration::from_secs(300),
    );
    drop(sent);
    let (code, text) = match answered {
        Ok((c, b)) => (c, String::from_utf8_lossy(&b).trim().to_string()),
        Err(e) => return say(false, &format!("not carried: {e}")),
    };
    let ok = code == 200;
    let shown = if ok { text } else { format!("{code}\n{text}") };
    // **what it declares now**, since an install, a grant or a removal
    // changes what may be asked next
    let again = surface
        .exchange(
            "GET",
            "/node/acts",
            None,
            b"",
            std::time::Duration::from_secs(15),
        )
        .ok()
        .filter(|(c, _)| *c == 200)
        .and_then(|(_, b)| operate::read(&String::from_utf8_lossy(&b)).ok());
    match again {
        Some(d) if ok => {
            let html = operate::page(&format!("The node at {}", surface.machine), &d, &people(p));
            // **nobody may reach a package just installed, and the grant
            // is the next step** (`light-client-requirements.md` §10): the
            // node says so in a line of its own, and the form for it, on
            // the resource this act named, is brought into view. Sent by
            // nobody.
            let next = fields
                .iter()
                .find(|(k, _)| k == "resource")
                .filter(|_| operate::ungranted(&shown))
                .filter(|(_, r)| d.act("grant", Some(r.as_str())).is_some())
                .map(|(_, r)| operate::fill_script("grant", Some(r.as_str()), &[]))
                .unwrap_or_default();
            *declared.lock().unwrap() = d;
            if let Ok((200, pb)) = surface.exchange(
                "GET",
                "/node/packages",
                None,
                b"",
                std::time::Duration::from_secs(10),
            ) {
                *packages.lock().unwrap() = operate::parse_packages(&String::from_utf8_lossy(&pb));
            }
            let _ = back.send_event(Said::OperatorRedraw(
                id,
                html,
                format!("{}{next}", operate::said_script(name, resource, ok, &shown)),
            ));
        }
        _ => say(ok, &shown),
    }
}

/// **A resource's window** (`frame`): a web context of its own under the
/// desktop's directory, so its storage is its own and kept; its origin's
/// scheme carried through the kernel; a navigation anywhere else not
/// followed and said; no window it could open, no download it could
/// start; and `rhtn.request` only where the person allowed its code.
fn open_frame(
    target: &tao::event_loop::EventLoopWindowTarget<Said>,
    root: &Path,
    framed: Framed,
    p: Arc<Participant>,
    back: EventLoopProxy<Said>,
) -> Result<FrameWindow, Box<dyn std::error::Error>> {
    let Framed {
        by,
        node,
        resource,
        name,
        first,
        allowed,
    } = framed;
    let key = hex(&resource);
    let held = resource.clone();
    let who = hex(&by);
    let origin = frame::origin(&who, &key)?;
    let storage = frame::storage(root, &who, &key);
    platform::create_private(&storage)?;
    let mut context = wry::WebContext::new(Some(storage));
    let w = WindowBuilder::new()
        .with_title(format!("{name} — a resource, in a frame of its own"))
        .with_inner_size(LogicalSize::new(1000.0, 820.0))
        .build(target)?;

    let carry: rhtn_desktop::window::Carrier = {
        let back = Mutex::new(back.clone());
        let root = root.to_path_buf();
        // **the last page this frame showed**, which its own pages lead
        // back to, the window having no controls [found 2026-11-27]
        let shown = Mutex::new("/".to_string());
        Arc::new(move |method, path, media, body, document| {
            let message = frame::compose(method, path, media, body);
            let back = back.lock().unwrap().clone();
            let came_from = shown.lock().unwrap().clone();
            match carry(&p, &root, &node, &resource, message, &name, &back) {
                // **the page moving to something it cannot show** is
                // named there, and the bytes offered for keeping here,
                // as the phone's save does; a script's own request gets
                // the bytes, which are its to read
                Ok(a) => match &a.page {
                    Some(page)
                        if document
                            && a.status == 0
                            && a.unreadable.is_none()
                            && page.shape == PageShape::Other =>
                    {
                        offer(&back, &name, page);
                        frame::not_shown(page, &came_from)
                    }
                    _ => match frame::undelivered(&a) {
                        Some(why) if document => frame::not_reached(&why, &came_from),
                        _ => {
                            let s = frame::served(&a, allowed);
                            if document && method == "GET" && frame::shows(&s) {
                                *shown.lock().unwrap() = path.to_string();
                            }
                            s
                        }
                    },
                },
                Err(why) if document => frame::not_reached(&why, &came_from),
                Err(why) => frame::not_carried(&why),
            }
        })
    };
    let builder = rhtn_desktop::window::builder(
        &mut context,
        &origin,
        Some(first),
        allowed,
        carry,
        move || {
            let _ = back.send_event(Said::ToPage(
                false,
                "a resource's page reaches its own resource and nothing else: its window did \
                 not follow that"
                    .into(),
            ));
        },
    );
    let view = web_view(builder, &w)?;
    rhtn_desktop::window::harden(&view, allowed);
    Ok(FrameWindow {
        by,
        resource: held,
        window: w,
        _view: view,
        _context: context,
    })
}
