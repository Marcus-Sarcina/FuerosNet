//! **What the operator window would reach, without the window**: the
//! `operate::Surface` (`rhtn-reach`) handle, the declaration it reads, and the
//! instance's own page, against a live instance.
//!
//! ```text
//! cargo run -p rhtn-desktop --example operate_check -- <machine> <phrase file> [<entry>]
//! ```
//!
//! Run by hand against a bench instance, not by the gate, which reaches no machine.

use rhtn_desktop::{operate, phrase, platform};
use rhtn_ffi::client::Participant;
use rhtn_ffi::device::Custody;
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[derive(Default)]
struct Held(Mutex<Option<Vec<u8>>>);
impl Custody for Held {
    fn key(&self) -> Option<Vec<u8>> {
        self.0.lock().unwrap().clone()
    }
    fn keep(&self, key: Vec<u8>) -> bool {
        *self.0.lock().unwrap() = Some(key);
        true
    }
    fn unsealed(&self) -> bool {
        false
    }
}

fn main() -> Result<(), String> {
    let mut args = std::env::args().skip(1);
    let (Some(machine), Some(phrase_file)) = (args.next(), args.next()) else {
        return Err("operate_check <machine> <phrase file> [<entry>]".into());
    };
    let entry = args.next();
    let text = std::fs::read_to_string(&phrase_file).map_err(|e| format!("{phrase_file}: {e}"))?;
    let words = phrase::from_file(&text, entry.as_deref())?;
    let seeds = phrase::seeds(&words)?;
    let private = std::env::temp_dir().join(format!("rhtn-operate-check-{}", std::process::id()));
    let desk = platform::Desk::new(&private, Arc::new(|_| true), Arc::new(|_| {}))?;
    let p = Arc::new(
        Participant::start(
            seeds.to_vec(),
            vec![],
            desk.platform(Arc::new(Held::default())),
        )
        .map_err(|e| e.to_string())?,
    );
    let surface = operate::Surface::open(machine.clone(), p.clone(), &private)?;
    println!(
        "surface {machine}:{} (via rhtn-reach)",
        operate::SURFACE_SOCKET
    );
    let (code, body) = surface.exchange("GET", "/node/acts", None, b"", Duration::from_secs(15))?;
    println!("acts    {code}, {} bytes", body.len());
    let d = operate::read(&String::from_utf8_lossy(&body))?;
    println!("surface {} (understood: {})", d.surface, d.understood());
    let names = |acts: &[operate::Act]| {
        acts.iter()
            .map(|a| a.name.as_str())
            .collect::<Vec<_>>()
            .join(" ")
    };
    println!("node    {}", names(&d.node));
    for h in &d.resources {
        println!(
            "res     {} {} installed={} :: {}",
            &h.resource[..16],
            h.authority,
            h.installed,
            names(&h.acts)
        );
    }
    let undrawn: Vec<String> = d
        .node
        .iter()
        .chain(d.resources.iter().flat_map(|h| h.acts.iter()))
        .filter_map(|a| operate::undrawable(a).map(|w| format!("{}: {w}", a.name)))
        .collect();
    println!(
        "undrawn {}",
        if undrawn.is_empty() {
            "none".into()
        } else {
            undrawn.join("; ")
        }
    );
    let page = operate::page("check", &d, &[]);
    println!(
        "drawn   {} forms, {} bytes",
        page.matches("<form class=\"act\"").count(),
        page.len()
    );
    let (code, own) = surface.exchange("GET", "/", None, b"", Duration::from_secs(15))?;
    let own = String::from_utf8_lossy(&own);
    let bounces = own.matches("href=\"rhtn-act:").count();
    println!("own     {code}, {} bytes, {bounces} act links", own.len());
    if let Some(at) = own.find("href=\"rhtn-act:") {
        let link: String = own[at + 6..].chars().take_while(|c| *c != '"').collect();
        let link = link.replace("&amp;", "&");
        match operate::bounced(&link) {
            Some((name, query)) => {
                let act = d.act(&name, None);
                println!(
                    "bounce  {name}: declared={} hints={:?}",
                    act.is_some(),
                    act.map(|a| operate::hints(a, &query)
                        .into_iter()
                        .map(|(k, _)| k)
                        .collect::<Vec<_>>())
                );
            }
            None => println!("bounce  {link} not read"),
        }
    }
    // **one act sent as the window sends it**: `running`, which changes
    // nothing and brings the runner key derived by the participant
    if let Some(act) = d.act("running", None) {
        let mut fields = operate::body(act, &[])?;
        fields.push((
            "key".into(),
            p.host_runner_private_key().map_err(|e| e.to_string())?,
        ));
        let sent = operate::form(&fields);
        let (code, said) = surface.exchange(
            "POST",
            "/node/act/running",
            Some("application/x-www-form-urlencoded"),
            &sent,
            Duration::from_secs(60),
        )?;
        let said = String::from_utf8_lossy(&said);
        println!(
            "running {code}, first line: {}",
            said.lines().next().unwrap_or("")
        );
    }
    let _ = std::fs::remove_dir_all(&private);
    Ok(())
}
