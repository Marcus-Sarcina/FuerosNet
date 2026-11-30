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
use std::path::{Path, PathBuf};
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
            // **a person is chosen, never typed** [author, 2026-11-28]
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
        Brings::HostKey => " It brings this desktop's key for the machine, derived for this act.",
        Brings::SignedRunner => " It brings that key and this desktop's runner, signed as you.",
        _ => "",
    };
    out.push_str(&format!(
        "<p><button type=\"submit\">{}</button><span class=\"sub\">{brings}</span></p>\n<pre class=\"said\"></pre>\n</form>\n",
        escape_html(&a.label)
    ));
    out
}

/// **The operator window**: every act the instance declares, the node's
/// own first and then each resource's under its authority, an offering
/// to install from, and the door to the instance's own page.
///
/// `people` is who a member field offers. **Maintenance is folded
/// beneath what an operator comes for** [author, 2026-11-28].
pub fn page(label: &str, d: &Declared, people: &[Person]) -> String {
    let mut body = format!(
        "<h1>{}</h1>\n<p class=\"sub\">What this instance declares it can be asked, drawn by this \
         desktop and sent to its machine over ssh. <button id=\"own\" type=\"button\">Its \
         own page</button></p>\n",
        escape_html(label)
    );
    if !d.understood() {
        body.push_str(&format!(
            "<p class=\"bad\">It declares its acts in `{}`, and this desktop reads `{SURFACE}`: a \
             newer desktop will draw them.</p>\n",
            escape_html(&d.surface)
        ));
    } else {
        body.push_str(
            "<section><h2>Install from an offering</h2>\n<p class=\"sub\">A link a package's \
             distributor published. It fills the install below, with what the package declares \
             shown, and installs nothing until you send it.</p>\n\
             <textarea id=\"offering\" rows=\"3\" spellcheck=\"false\" \
             placeholder=\"fueros://install?v=1&amp;…\"></textarea>\n\
             <p><button id=\"offered\" type=\"button\">Fill the install</button></p>\n\
             <pre class=\"said\" id=\"offering-said\"></pre></section>\n",
        );
        body.push_str("<section><h2>This instance</h2>\n");
        for a in d.node.iter().filter(|a| !a.advanced) {
            body.push_str(&act_form(a, None, people));
        }
        if d.node.iter().any(|a| a.advanced) {
            body.push_str("<details><summary>Maintenance</summary>\n");
            for a in d.node.iter().filter(|a| a.advanced) {
                body.push_str(&act_form(a, None, people));
            }
            body.push_str("</details>\n");
        }
        body.push_str("</section>\n");
        for h in &d.resources {
            body.push_str(&format!(
                "<section><h2>{}</h2>\n<p class=\"sub hex\">{}{}</p>\n",
                escape_html(&h.authority),
                escape_html(&h.resource),
                if h.installed {
                    ""
                } else {
                    " — written into the hosting file by hand"
                }
            ));
            for a in &h.acts {
                body.push_str(&act_form(a, Some(&h.resource), people));
            }
            body.push_str("</section>\n");
        }
    }
    format!(
        "<!doctype html>\n<html lang=\"en\"><head><meta charset=\"utf-8\">\n<title>{}</title>\n\
         <style>\n{STYLE}\n</style></head><body>\n{body}<script>\n{SCRIPT}\n</script></body></html>\n",
        escape_html(label)
    )
}

/// What the window says back to one form, or to the offering's.
pub fn said_script(act: &str, resource: Option<&str>, ok: bool, text: &str) -> String {
    let j = |s: &str| serde_json::Value::String(s.to_string()).to_string();
    format!(
        "said({}, {}, {}, {});",
        j(act),
        resource.map_or("null".into(), j),
        ok,
        j(text)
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

const STYLE: &str = ":root { color-scheme: light dark }\n\
     body { font: 15px/1.55 system-ui, sans-serif; margin: 0 auto; padding: 1.5rem; max-width: 52rem }\n\
     h1 { font-size: 1.25rem; margin: 0 0 .25rem } h2 { font-size: 1.05rem; margin: 0 0 .25rem }\n\
     h3 { font-size: .95rem; margin: .5rem 0 .1rem }\n\
     .sub { opacity: .75; margin: 0 0 .5rem } .hex { font: 12px ui-monospace, monospace }\n\
     section { border: 1px solid rgba(127,127,127,.35); border-radius: 6px; padding: 1rem; margin: 1rem 0 }\n\
     form.act { border-top: 1px solid rgba(127,127,127,.2); padding-top: .5rem; margin-top: .5rem }\n\
     form.act.lit { outline: 2px solid rgba(80,140,220,.6); outline-offset: 4px }\n\
     label { display: block; margin: .3rem 0 } label.flag { display: inline-block; margin-right: 1rem }\n\
     input:not([type=checkbox]), select, textarea { display: block; width: 100%; box-sizing: border-box;\n\
       padding: .4rem; margin: .2rem 0; font: 13px ui-monospace, monospace }\n\
     button { padding: .4rem .8rem; margin-right: .4rem }\n\
     pre.said { white-space: pre-wrap; font: 13px/1.5 ui-monospace, monospace; margin: .3rem 0 }\n\
     pre.said:empty { display: none } pre.said.ok { background: rgba(80,160,80,.15) }\n\
     pre.said.bad, p.bad { background: rgba(200,80,80,.18); padding: .3rem .5rem }";

const SCRIPT: &str = r#"const post = m => window.ipc.postMessage(JSON.stringify(m));
const formOf = (act, resource) => [...document.querySelectorAll('form.act')].find(f =>
  f.dataset.act === act && (resource === null ? !f.dataset.resource : f.dataset.resource === resource));
function said(act, resource, ok, text) {
  const out = act === 'offering' ? document.getElementById('offering-said')
    : (formOf(act, resource) || document.body).querySelector('pre.said');
  if (!out) return;
  out.textContent = text;
  out.className = 'said ' + (ok ? 'ok' : 'bad');
  const f = formOf(act, resource);
  if (f) f.querySelector('button[type=submit]').disabled = false;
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
  const out = f.querySelector('pre.said');
  out.textContent = 'asking…'; out.className = 'said';
  post({ act: f.dataset.act, resource: f.dataset.resource || null, fields });
});
document.getElementById('own').addEventListener('click', () => post({ act: 'own-page' }));
const offered = document.getElementById('offered');
if (offered) offered.addEventListener('click', () => {
  const text = document.getElementById('offering').value.trim();
  if (!text) return said('offering', null, false, 'paste the offering first');
  post({ act: 'offering', text });
});"#;

/// **What the operator window sent**: an act with its fields, the
/// offering pasted, or the door to the instance's own page.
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
    /// Fill the install from this offering.
    Offering(String),
    /// Open the instance's own page.
    OwnPage,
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
        "offering" => Ok(Asked::Offering(
            v.get("text")
                .and_then(|x| x.as_str())
                .ok_or("`text` is missing")?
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
/// unauthenticated loopback TCP port, and TOFU host-key pinning per machine
/// under `private/host-keys/`.
pub struct Surface {
    /// The machine's address (host/IP).
    pub machine: String,
    p: Arc<Participant>,
    pinned: Mutex<Option<String>>,
    pin_file: PathBuf,
}

impl Surface {
    /// Open a handle to `machine`'s administration surface through `p`,
    /// loading any previously pinned SSH host key from `private/host-keys/`.
    pub fn open(machine: String, p: Arc<Participant>, private: &Path) -> Result<Surface, String> {
        let dir = private.join("host-keys");
        crate::platform::create_private(&dir)?;
        let pin_file = dir.join(format!("{}.pin", pin_filename(&machine)));
        let pinned = std::fs::read_to_string(&pin_file)
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        Ok(Surface {
            machine,
            p,
            pinned: Mutex::new(pinned),
            pin_file,
        })
    }

    /// Persist a newly seen host-key fingerprint on first contact (TOFU).
    fn note_host_key(&self, shown: String) {
        if shown.is_empty() {
            return;
        }
        let mut guard = self.pinned.lock().unwrap();
        if guard.is_none() {
            let _ = write_private_file(&self.pin_file, shown.as_bytes());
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
/// have passed since the last visit, check and renew its run in the
/// background.
pub fn upkeep_if_due(p: Arc<Participant>, private: &Path) {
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
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let stamp = private
        .join("upkeep")
        .join(format!("{}.ts", pin_filename(&machine)));
    if let Ok(prev) = std::fs::read_to_string(&stamp)
        && let Ok(last) = prev.trim().parse::<u64>()
        && now >= last
        && now - last < REVISIT_SECONDS
    {
        return;
    }
    let private = private.to_path_buf();
    std::thread::spawn(move || {
        let Ok(surface) = Surface::open(machine, p, &private) else {
            return;
        };
        if surface.upkeep(now).is_ok() {
            let _ = crate::platform::create_private(&private.join("upkeep"));
            let _ = write_private_file(&stamp, now.to_string().as_bytes());
        }
    });
}

fn pin_filename(machine: &str) -> String {
    machine
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') {
                c
            } else {
                '_'
            }
        })
        .collect()
}

fn write_private_file(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let mut o = std::fs::OpenOptions::new();
    o.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        o.mode(0o600);
    }
    let mut f = o.open(path)?;
    f.write_all(bytes)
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
        // maintenance sits in a fold after what an operator comes for
        let fold = p
            .find("<details><summary>Maintenance</summary>")
            .expect("a fold");
        let stop = p.find("data-act=\"stop\"").expect("the act");
        let install = p.find("data-act=\"install\"").expect("the act");
        assert!(install < fold && fold < stop && stop < p.find("</details>").unwrap());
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
            asked(r#"{"act":"offering","text":"fueros://x"}"#).unwrap(),
            Asked::Offering("fueros://x".into())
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
        // **an install that leaves nothing granted says so in a line of
        // its own**, which is what the grant is offered on
        assert!(ungranted(
            "installed ab\ngrants none\nnext nobody may reach it until a role is granted on it"
        ));
        assert!(!ungranted("installed ab\ngrants 2, kept from before"));
        assert!(!ungranted("the manifest grants none of them"));
        assert!(
            fill_script("install", None, &[("name".into(), "Ledger".into())])
                .starts_with("fill(\"install\", null")
        );
    }
}
