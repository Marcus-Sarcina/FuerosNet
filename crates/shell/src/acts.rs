//! **What an instance declares it can be asked for, as a client reads it,
//! and the form a person fills to ask** (`infra-client-requirements.md`
//! §8.3; `rhtn_daemon::acts`).
//!
//! §8.3 divides the surface and gives a client the frame: *"a node
//! develops and serves its own administration pages"*, and *"a client ships
//! the provisioning pages and no others"*. So there is no screen in any
//! shell for any particular act — a native screen per node version, and per
//! third-party package, is exactly what that rule prevents. **The acts
//! arrive as a declaration and are drawn from it**, the way a node already
//! draws a package's declared operations.
//!
//! **Nothing in a declaration is trusted beyond its shape.** It comes from
//! a node, and a seized node is a case the design plans for (design §18.1,
//! §23.3): a label is text to show, a bound is a bound to draw, and an act
//! happens when the person says so and not before.
//!
//! **What is here is everything but the widgets and the asking**: reading
//! the declaration, finding the act, the fields it has and what each
//! starts as, the words beside them, the check of each answer and the
//! fields that are sent. A shell draws [`Form`] with its platform's
//! controls, keeps the answers a person gives, and carries what
//! [`checked`] returns over the session the kernel holds.

use std::collections::BTreeMap;

/// The vocabulary a client reads.
pub const SURFACE: &str = "rhtn/administration@2";

/// **The scheme the node's page bounces an act back through.**
pub const SCHEME: &str = "rhtn-act";

/// What a parameter holds: the closed set, as the declaration names it.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", derive(uniffi::Enum))]
pub enum Kind {
    /// On or off.
    Flag,
    /// A whole number between two bounds, both included.
    Number {
        /// The least it may be.
        low: i64,
        /// The most it may be.
        high: i64,
    },
    /// Text of at most so many characters.
    Text {
        /// The most characters it may hold.
        max: i64,
    },
    /// One of a list.
    Choice {
        /// What may be chosen.
        of: Vec<String>,
    },
    /// Any number of a list.
    Several {
        /// What may be chosen.
        of: Vec<String>,
    },
    /// A keyhash, as sixty-four lower-case hex digits.
    Keyhash,
    /// **A member, by keyhash** [author, 2026-11-28]: drawn as the people
    /// this identity knows, to choose from, and never as a field for
    /// sixty-four hex digits.
    Member,
    /// **When something lapses** [author, 2026-11-28]: seconds since the
    /// epoch or empty for never, drawn as never, a common span or a date.
    Expiry,
    /// **A kind this client does not draw**, named so it can say so rather
    /// than draw a field whose meaning it is guessing at.
    Unknown {
        /// What the declaration called it.
        named: String,
    },
}

/// One of an act's parameters.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct Parameter {
    /// The field's name, as it is sent.
    pub name: String,
    /// What the declaration calls it for a person.
    pub label: String,
    /// What it holds.
    pub kind: Kind,
}

/// What the client must supply that the person cannot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", derive(uniffi::Enum))]
pub enum Brings {
    /// Nothing.
    Nothing,
    /// The restricted ssh key for the instance's host, for one act.
    HostKey,
    /// **That key, and this client's own runner signed by the operator's
    /// host key**, which the instance carries and cannot forge
    /// (`infra-client-requirements.md` §9.4).
    SignedRunner,
    /// **Something this client does not know how to bring**, which is a
    /// refusal and not a field left empty: an act is not sent without what
    /// it says it needs.
    Unknown,
}

/// One act, as declared.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct Act {
    /// Its name, as it is asked for.
    pub name: String,
    /// What the declaration calls it for a person.
    pub label: String,
    /// What the declaration says of it.
    pub help: String,
    /// What the client must bring to make it.
    pub brings: Brings,
    /// Its fields, in the order declared.
    pub parameters: Vec<Parameter>,
    /// **Maintenance rather than what an operator comes for** [author,
    /// 2026-11-28] (`rhtn_daemon::acts::Tier`): drawn folded away where
    /// acts are listed. An act that names no tier is not.
    pub advanced: bool,
}

/// One resource's acts, with the resource they are about.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct Hosted {
    /// The resource, as hex.
    pub resource: String,
    /// The authority it answers under.
    pub authority: String,
    /// Whether it is installed.
    pub installed: bool,
    /// Its acts.
    pub acts: Vec<Act>,
}

/// A whole declaration.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct Declared {
    /// The vocabulary it is written in.
    pub surface: String,
    /// The acts about the instance.
    pub node: Vec<Act>,
    /// Each resource's.
    pub resources: Vec<Hosted>,
}

impl Declared {
    /// Whether this client reads the vocabulary it is written in.
    pub fn understood(&self) -> bool {
        self.surface == SURFACE
    }

    /// **One act by name, looked for under the resource it was opened
    /// for** [author, 2026-11-29: "Look under the named app"]. Two
    /// resources may each declare an act of one name with fields of their
    /// own, a grant over different roles being the case that arises, and
    /// the first one found is the wrong one for the second. Where the
    /// resource named has no act of that name, or is not hosted here, the
    /// instance's own acts are read and no other resource's; only where no
    /// resource was named at all is any resource's read after those.
    pub fn act(&self, name: &str, resource: Option<&str>) -> Option<&Act> {
        let named = |acts: &'_ [Act]| acts.iter().position(|a| a.name == name);
        let under = resource.and_then(|r| self.resources.iter().find(|h| h.resource == r));
        if let Some(h) = under
            && let Some(i) = named(&h.acts)
        {
            return Some(&h.acts[i]);
        }
        if let Some(i) = named(&self.node) {
            return Some(&self.node[i]);
        }
        if resource.is_some() {
            return None;
        }
        self.resources
            .iter()
            .find_map(|h| named(&h.acts).map(|i| &h.acts[i]))
    }
}

/// A field's name and what it holds.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct Given {
    /// The field.
    pub name: String,
    /// What it holds.
    pub value: String,
}

impl Given {
    /// A field and what it holds.
    pub fn of(name: &str, value: &str) -> Given {
        Given {
            name: name.into(),
            value: value.into(),
        }
    }
}

// ------------------------------------------------------------- reading

fn string(v: Option<&serde_json::Value>) -> Option<String> {
    v.and_then(|v| v.as_str()).map(str::to_owned)
}

/// A number as a whole one: a fraction is cut off and nothing is rounded.
fn whole(v: Option<&serde_json::Value>) -> Option<i64> {
    let v = v?;
    v.as_i64().or_else(|| v.as_f64().map(|f| f as i64))
}

fn list(v: Option<&serde_json::Value>) -> &[serde_json::Value] {
    v.and_then(|v| v.as_array()).map_or(&[], |a| a.as_slice())
}

fn parameter(v: &serde_json::Value) -> Parameter {
    let of = || -> Vec<String> {
        list(v.get("of"))
            .iter()
            .filter_map(|x| x.as_str().map(str::to_owned))
            .collect()
    };
    let named = string(v.get("kind")).unwrap_or_default();
    Parameter {
        name: string(v.get("name")).unwrap_or_default(),
        label: string(v.get("label")).unwrap_or_default(),
        kind: match named.as_str() {
            "flag" => Kind::Flag,
            "number" => Kind::Number {
                low: whole(v.get("low")).unwrap_or(0),
                high: whole(v.get("high")).unwrap_or(0),
            },
            "text" => Kind::Text {
                max: whole(v.get("max")).unwrap_or(0),
            },
            "choice" => Kind::Choice { of: of() },
            "several" => Kind::Several { of: of() },
            "keyhash" => Kind::Keyhash,
            "member" => Kind::Member,
            "expiry" => Kind::Expiry,
            _ => Kind::Unknown { named },
        },
    }
}

fn act(v: &serde_json::Value) -> Act {
    Act {
        name: string(v.get("name")).unwrap_or_default(),
        label: string(v.get("label")).unwrap_or_default(),
        help: string(v.get("help")).unwrap_or_default(),
        brings: match v.get("brings").and_then(|b| b.as_str()) {
            Some("nothing") => Brings::Nothing,
            Some("host-key") => Brings::HostKey,
            Some("signed-runner") => Brings::SignedRunner,
            _ => Brings::Unknown,
        },
        parameters: list(v.get("parameters")).iter().map(parameter).collect(),
        advanced: v.get("tier").and_then(|t| t.as_str()) == Some("advanced"),
    }
}

/// **Read a declaration out of what the surface sent.** Text that is not
/// JSON is refused with the reader's own words; a field of the wrong shape
/// reads as an empty one, since what is drawn is checked again as it is
/// drawn.
pub fn read(text: &str) -> Result<Declared, String> {
    let top: serde_json::Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
    Ok(Declared {
        surface: string(top.get("surface")).unwrap_or_default(),
        node: list(top.get("node")).iter().map(act).collect(),
        resources: list(top.get("resources"))
            .iter()
            .map(|r| Hosted {
                resource: string(r.get("resource")).unwrap_or_default(),
                authority: string(r.get("authority")).unwrap_or_default(),
                installed: r
                    .get("installed")
                    .and_then(|b| b.as_bool())
                    .unwrap_or(false),
                acts: list(r.get("acts")).iter().map(act).collect(),
            })
            .collect(),
    })
}

/// **Why an act cannot be drawn here**, or nothing where it can: something
/// to bring that this client does not know, or a field of a kind it does
/// not draw. Refused whole, since a form missing a field is a different
/// act from the one declared.
pub fn undrawable(a: &Act) -> Option<String> {
    if a.brings == Brings::Unknown {
        return Some(
            "this act needs something this client does not know how to bring; a newer \
             client will make it"
                .into(),
        );
    }
    a.parameters.iter().find_map(|p| match &p.kind {
        Kind::Unknown { named } => Some(format!(
            "`{}` is a `{named}`, which this client does not draw; a newer client will make \
             this act",
            p.name
        )),
        _ => None,
    })
}

// -------------------------------------------------------- bounce and hints

/// An act named in a `rhtn-act:` link, and its query.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct Bounced {
    /// The act.
    pub name: String,
    /// What the link carried after it, where it carried anything.
    pub query: Option<String>,
}

/// The act named in a `rhtn-act:` link, and its query.
///
/// **The shape a declared name has** is checked here, so a page cannot put
/// a path, a scheme or anything else where an act's name goes: lower-case
/// ASCII, digits, dash and underscore, as a role name is
/// (`rhtn_node::resources::namelike`).
#[cfg_attr(feature = "ffi", uniffi::export(name = "act_bounced"))]
pub fn bounced(url: String) -> Option<Bounced> {
    let rest = url.strip_prefix(SCHEME)?.strip_prefix(':')?;
    let (name, query) = match rest.split_once('?') {
        Some((name, query)) => (name, Some(query)),
        None => (rest, None),
    };
    let namelike = name
        .bytes()
        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_');
    if name.is_empty() || name.len() > 32 || !namelike {
        return None;
    }
    Some(Bounced {
        name: name.into(),
        query: query.map(str::to_owned),
    })
}

/// Percent-decoding, and `+` for a space. A `%` that two hex digits do not
/// follow stands for itself.
pub fn unescape(s: &str) -> String {
    let digit = |b: u8| (b as char).to_digit(16).map(|d| d as u8);
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b'%' if i + 2 < b.len() => match (digit(b[i + 1]), digit(b[i + 2])) {
                (Some(high), Some(low)) => {
                    out.push(high << 4 | low);
                    i += 3;
                }
                _ => {
                    out.push(b'%');
                    i += 1;
                }
            },
            other => {
                out.push(other);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// **What a link's query offers for an act's fields, and nothing else**: a
/// name the act does not declare is dropped, so a page cannot put a value
/// where this client was not going to ask. A name given twice keeps the
/// last, where the first stood.
pub fn hints(a: &Act, query: Option<&str>) -> Vec<Given> {
    let mut out: Vec<Given> = Vec::new();
    let Some(query) = query else { return out };
    for one in query.split('&').filter(|p| !p.is_empty()) {
        let (k, v) = one.split_once('=').unwrap_or((one, ""));
        if !a.parameters.iter().any(|p| p.name == k) {
            continue;
        }
        let (k, v) = (unescape(k), unescape(v));
        match out.iter_mut().find(|p| p.name == k) {
            Some(p) => p.value = v,
            None => out.push(Given { name: k, value: v }),
        }
    }
    out
}

// ------------------------------------------------------------- checking

fn hex64(given: &str) -> bool {
    given.len() == 64
        && given
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// **Why an answer is not one the field takes**, or nothing where it is:
/// the declared bounds, checked where the person is standing, so a refusal
/// reaches them on the screen they are looking at.
pub fn refused(p: &Parameter, given: &str) -> Option<String> {
    let one_of = |of: &[String]| of.join(", ");
    match &p.kind {
        Kind::Flag => (given != "on" && given != "off").then(|| "it is on or off".into()),
        Kind::Number { low, high } => match given.parse::<i64>() {
            Err(_) => Some("it is a number".into()),
            Ok(n) if n < *low || n > *high => Some(format!("it is between {low} and {high}")),
            Ok(_) => None,
        },
        Kind::Text { max } => {
            // as the declaration's own reader counts them
            let units = given.encode_utf16().count() as i64;
            (units > *max).then(|| format!("at most {max} characters"))
        }
        Kind::Choice { of } => {
            (!of.iter().any(|o| o == given)).then(|| format!("it is one of {}", one_of(of)))
        }
        Kind::Several { of } => given
            .split(',')
            .filter(|s| !s.is_empty())
            .find(|s| !of.iter().any(|o| o == s))
            .map(|stray| format!("`{stray}` is not one of {}", one_of(of))),
        Kind::Keyhash => (!hex64(given)).then(|| "it is 64 lower-case hex digits".into()),
        Kind::Member => (!hex64(given)).then(|| "choose who".into()),
        Kind::Expiry => (given.is_empty() || !given.bytes().all(|b| b.is_ascii_digit()))
            .then(|| "it is a time, or never".into()),
        Kind::Unknown { named } => Some(format!("this client does not draw a `{named}`")),
    }
}

/// **The fields an act is sent with**, in the order declared: a set as one
/// field per value, an empty answer left out rather than sent empty, and a
/// field the act does not declare never among them, whatever put it in the
/// answers.
pub fn body(a: &Act, answers: &BTreeMap<String, String>) -> Vec<Given> {
    let mut out = Vec::new();
    for p in &a.parameters {
        let Some(given) = answers.get(&p.name) else {
            continue;
        };
        if matches!(p.kind, Kind::Several { .. }) {
            out.extend(
                given
                    .split(',')
                    .filter(|s| !s.is_empty())
                    .map(|one| Given::of(&p.name, one)),
            );
        } else if !given.is_empty() {
            out.push(Given::of(&p.name, given));
        }
    }
    out
}

/// What checking a form's answers came to.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", derive(uniffi::Enum))]
pub enum Checked {
    /// An answer the act does not take, and why, as the person is told.
    Refused {
        /// The field and the reason.
        words: String,
    },
    /// The fields to send.
    Fields {
        /// In the order declared.
        fields: Vec<Given>,
    },
}

/// **Check every answer given and return the fields to send**, or the first
/// refusal. An answer left empty is not checked: what an act needs, the
/// instance names.
#[cfg_attr(feature = "ffi", uniffi::export(name = "act_checked"))]
pub fn checked(a: Act, answers: std::collections::HashMap<String, String>) -> Checked {
    let answers: BTreeMap<String, String> = answers.into_iter().collect();
    for p in &a.parameters {
        let given = answers.get(&p.name).map_or("", String::as_str);
        if given.is_empty() {
            continue;
        }
        if let Some(why) = refused(p, given) {
            return Checked::Refused {
                words: format!("`{}`: {why}", p.name),
            };
        }
    }
    Checked::Fields {
        fields: body(&a, &answers),
    }
}

// ------------------------------------------------------------- the form

/// Somebody a member field offers: their keyhash, and what they are shown as.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct Person {
    /// Their keyhash, as hex.
    pub hex: String,
    /// The name they go by here, or empty.
    pub name: String,
}

fn first8(hex: &str) -> String {
    hex.chars().take(8).collect()
}

/// **Who a member field offers**: this identity first, then its contacts
/// by the name they go by or the start of their key, and a suggestion that
/// is nobody held is kept rather than dropped.
pub fn people(me: Option<&Person>, contacts: &[Person], hinted: &str) -> Vec<Person> {
    let mut out: Vec<Person> = Vec::new();
    if let Some(me) = me {
        out.push(Person {
            hex: me.hex.clone(),
            name: if me.name.is_empty() {
                "You".into()
            } else {
                format!("You ({})", me.name)
            },
        });
    }
    for c in contacts {
        if out.iter().all(|p| p.hex != c.hex) {
            out.push(Person {
                hex: c.hex.clone(),
                name: if c.name.is_empty() {
                    format!("{}…", first8(&c.hex))
                } else {
                    c.name.clone()
                },
            });
        }
    }
    if hinted.len() == 64 && out.iter().all(|p| p.hex != hinted) {
        out.push(Person {
            hex: hinted.into(),
            name: format!("{}… (suggested)", first8(hinted)),
        });
    }
    out
}

/// A list to choose one of: what each line says, what choosing it answers,
/// and the line it opens on.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct Listed {
    /// The lines, in order.
    pub names: Vec<String>,
    /// What each line answers with, line for line.
    pub answers: Vec<String>,
    /// The line it opens on.
    pub start: u32,
}

/// What a member field reads before anybody is chosen.
pub const NOBODY: &str = "nobody chosen";

/// **A member field's list**: nobody, then [`people`], opened on whoever
/// the answer already names.
#[cfg_attr(feature = "ffi", uniffi::export(name = "act_members"))]
pub fn members(me: Option<Person>, contacts: Vec<Person>, held: String) -> Listed {
    let offered = people(me.as_ref(), &contacts, &held);
    let start = offered
        .iter()
        .position(|p| p.hex == held)
        .map_or(0, |i| i + 1);
    let mut names = vec![NOBODY.to_string()];
    let mut answers = vec![String::new()];
    for p in offered {
        names.push(p.name);
        answers.push(p.hex);
    }
    Listed {
        names,
        answers,
        start: start as u32,
    }
}

/// The spans an expiry field offers beside never and a date, in days.
pub const SPANS: [i64; 3] = [7, 30, 90];

/// `days` from `now`, as an expiry is sent: seconds since the epoch.
pub fn lapses_in(days: i64, now: i64) -> String {
    (now + days * 24 * 3600).to_string()
}

/// What choosing a line of an expiry field comes to.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", derive(uniffi::Enum))]
pub enum Lapsing {
    /// The answer, as it is sent; empty for never.
    At {
        /// Seconds since the epoch, or empty.
        seconds: String,
    },
    /// The person is asked for a day.
    AskForADay,
}

/// **An expiry field's lines**: never, each span, a date, and what a link
/// suggested where it suggested a time, on which the list then opens.
/// `held_day` is that time as the platform writes a day.
#[cfg_attr(feature = "ffi", uniffi::export(name = "act_expiry"))]
pub fn expiry(held: String, held_day: Option<String>) -> Listed {
    let mut names = vec!["never".to_string()];
    names.extend(SPANS.iter().map(|d| format!("in {d} days")));
    names.push("on a date…".into());
    let suggested = held.parse::<i64>().is_ok();
    if suggested {
        names.push(format!("as suggested: {}", held_day.unwrap_or_default()));
    }
    let start = if suggested { names.len() - 1 } else { 0 };
    Listed {
        answers: vec![String::new(); names.len()],
        names,
        start: start as u32,
    }
}

/// **What the line chosen answers with**, the spans counted from `now`.
#[cfg_attr(feature = "ffi", uniffi::export(name = "act_expiry_chosen"))]
pub fn expiry_chosen(line: u32, now: i64, held: String) -> Lapsing {
    let line = line as usize;
    if line == 0 {
        Lapsing::At {
            seconds: String::new(),
        }
    } else if line <= SPANS.len() {
        Lapsing::At {
            seconds: lapses_in(SPANS[line - 1], now),
        }
    } else if line == SPANS.len() + 1 {
        Lapsing::AskForADay
    } else {
        Lapsing::At { seconds: held }
    }
}

/// What the date line reads once a day is chosen.
#[cfg_attr(feature = "ffi", uniffi::export(name = "act_expiry_on"))]
pub fn expiry_on(day: String) -> String {
    format!("on {day}")
}

/// How one field is drawn, and what it starts as.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", derive(uniffi::Enum))]
pub enum Drawn {
    /// A box to tick.
    Flag {
        /// What stands beside it.
        text: String,
        /// Whether it starts ticked.
        on: bool,
    },
    /// One of a list, none chosen unless a link suggested one.
    Choice {
        /// What may be chosen.
        of: Vec<String>,
        /// Which starts chosen.
        chosen: Option<u32>,
    },
    /// Any number of a list.
    Several {
        /// What may be chosen.
        of: Vec<String>,
        /// Which start chosen.
        picked: Vec<String>,
    },
    /// Somebody this identity knows: [`members`] gives the list.
    Member,
    /// When it lapses: [`expiry`] gives the list.
    Expiry,
    /// Something typed.
    Entry {
        /// What stands in the empty field.
        hint: String,
    },
}

/// One field of the form.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct Field {
    /// Its name, which the answers are kept under.
    pub name: String,
    /// What stands above it.
    pub label: String,
    /// What it starts holding.
    pub held: String,
    /// How it is drawn.
    pub drawn: Drawn,
}

/// One act, as a person fills it in.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct Form {
    /// The act.
    pub act: Act,
    /// What stands at the head: its label, what the declaration says of
    /// it, and where it is asked.
    pub heading: String,
    /// Its fields, in the order declared.
    pub fields: Vec<Field>,
    /// The answers the form starts with.
    pub answers: Vec<Given>,
    /// What is said beneath the fields of what the client brings.
    pub notes: Vec<String>,
    /// The words on the control that makes it.
    pub make: String,
}

/// What opening an act came to.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", derive(uniffi::Enum))]
pub enum Opened {
    /// It cannot be drawn, and why, as the person is told.
    Said {
        /// The words.
        words: String,
    },
    /// The form.
    Form {
        /// It.
        form: Form,
    },
}

fn field(p: &Parameter, held: &str) -> Field {
    let drawn = match &p.kind {
        Kind::Flag => Drawn::Flag {
            text: p.name.clone(),
            on: held == "on",
        },
        Kind::Choice { of } => Drawn::Choice {
            of: of.clone(),
            chosen: of.iter().position(|o| o == held).map(|i| i as u32),
        },
        Kind::Several { of } => Drawn::Several {
            of: of.clone(),
            picked: picked(held),
        },
        Kind::Member => Drawn::Member,
        Kind::Expiry => Drawn::Expiry,
        Kind::Number { low, high } => Drawn::Entry {
            hint: format!("a number, {low} to {high}"),
        },
        Kind::Text { max } => Drawn::Entry {
            hint: format!("text, at most {max} characters"),
        },
        Kind::Keyhash => Drawn::Entry {
            hint: "64 hex digits".into(),
        },
        Kind::Unknown { .. } => Drawn::Entry {
            hint: p.name.clone(),
        },
    };
    Field {
        name: p.name.clone(),
        label: if p.label.is_empty() {
            p.name.clone()
        } else {
            p.label.clone()
        },
        held: held.into(),
        drawn,
    }
}

/// What a set's answer names, each once and in the order first named.
fn picked(held: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for one in held.split(',').filter(|s| !s.is_empty()) {
        if !out.iter().any(|o| o == one) {
            out.push(one.into());
        }
    }
    out
}

/// **A set's answer after one of its boxes changed**: ticked, it joins the
/// end; cleared, it leaves.
#[cfg_attr(feature = "ffi", uniffi::export(name = "act_several_changed"))]
pub fn several_changed(held: String, one: String, on: bool) -> String {
    let mut all = picked(&held);
    all.retain(|o| *o != one);
    if on {
        all.push(one);
    }
    all.join(",")
}

/// **Open an act**: read what the instance declared, find the act under the
/// resource the link names, and return its form with the link's hints in
/// it — or the words for why there is none.
#[cfg_attr(feature = "ffi", uniffi::export(name = "act_opened"))]
pub fn opened(declaration: String, name: String, query: Option<String>, at: String) -> Opened {
    let said = |words: String| Opened::Said { words };
    let declared = match read(&declaration) {
        Ok(d) => d,
        Err(why) => return said(format!("what {at} declares does not read: {why}")),
    };
    if !declared.understood() {
        return said(format!(
            "that node declares its acts in `{}` and this client reads `{SURFACE}`. A newer \
             client will draw them.",
            declared.surface
        ));
    }
    // the resource a link names is read from it whatever the act declares,
    // since it is what says which resource's act is meant
    let resource = query.as_deref().and_then(|q| {
        q.split('&')
            .filter_map(|one| one.split_once('='))
            .find(|(k, _)| *k == "resource")
            .map(|(_, v)| unescape(v))
    });
    let Some(a) = declared.act(&name, resource.as_deref()) else {
        return said(format!(
            "`{name}` is not an act {at} declares. It may have been removed, or this client may \
             be older than the node."
        ));
    };
    if let Some(why) = undrawable(a) {
        return said(why);
    }
    let mut answers = hints(a, query.as_deref());
    let held = |answers: &[Given], name: &str| -> String {
        answers
            .iter()
            .find(|p| p.name == name)
            .map(|p| p.value.clone())
            .unwrap_or_default()
    };
    let mut fields = Vec::new();
    for p in &a.parameters {
        let f = field(p, &held(&answers, &p.name));
        // a box and a set answer as soon as they are drawn
        let starts = match &f.drawn {
            Drawn::Flag { on, .. } => Some(if *on { "on" } else { "off" }.to_string()),
            Drawn::Several { picked, .. } => Some(picked.join(",")),
            _ => None,
        };
        if let Some(v) = starts {
            match answers.iter_mut().find(|x| x.name == p.name) {
                Some(x) => x.value = v,
                None => answers.push(Given::of(&p.name, &v)),
            }
        }
        fields.push(f);
    }
    let mut heading = a.label.clone();
    if !a.help.is_empty() {
        heading.push_str("\n\n");
        heading.push_str(&a.help);
    }
    heading.push_str(&format!("\n\non {at}"));
    let notes = match a.brings {
        Brings::SignedRunner => vec![
            "This updates the host helper script signed with your identity key, which the node \
             never holds. Your client handles this automatically before any host action."
                .to_string(),
        ],
        Brings::HostKey => vec![
            "This action runs on the server machine itself. Confirming derives your restricted \
             host key for this single request."
                .to_string(),
        ],
        Brings::Nothing | Brings::Unknown => vec![],
    };
    let make = match a.name.as_str() {
        "install" => "Install package",
        "remove" => "Remove package",
        "logs" => "Fetch logs",
        "relate" => "Add relationship",
        "unrelate" => "Remove relationship",
        "move" => "Move node",
        "upgrade" => "Upgrade node",
        "grant" => "Grant access",
        "grant-drop" => "Withdraw grant",
        "grant-narrow" => "Narrow grant",
        "grant-template" => "Apply grant",
        "acknowledge" => "Save policy",
        "reload" => "Reload hosting",
        "stop" => "Stop node",
        "running" => "Check running packages",
        "emoji-add" => "Add emoji",
        "emoji-remove" => "Remove emoji",
        _ => "Confirm",
    };
    Opened::Form {
        form: Form {
            act: a.clone(),
            heading,
            fields,
            answers,
            notes,
            make: make.into(),
        },
    }
}

// ------------------------------------------------------------ after asking

/// **Whether an answer says nobody else is granted on what was installed**: a
/// line of its own reading `grants owner` (installing operator holds all
/// declared roles; nobody else yet) or `grants none` (older nodes), and no
/// other mention of it.
pub fn ungranted(answer: Option<&str>) -> bool {
    answer.is_some_and(|a| {
        a.split(['\n', '\r'])
            .any(|l| matches!(l.trim(), "grants none" | "grants owner"))
    })
}

/// **What is offered next after an act was answered**
/// (`light-client-requirements.md` §10): the grant, on the resource just
/// installed, where the instance said nobody else may reach it yet.
#[cfg_attr(feature = "ffi", uniffi::export(name = "act_next"))]
pub fn next(answer: Option<String>, resource: String) -> Option<Bounced> {
    (ungranted(answer.as_deref()) && !resource.is_empty()).then(|| Bounced {
        name: "grant".into(),
        query: Some(format!("resource={resource}")),
    })
}

/// The words the act screen says of itself, whichever act it is on.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct Words {
    /// While the declaration is fetched.
    pub reading: String,
    /// Where no act was named.
    pub unnamed: String,
    /// While the act is carried.
    pub asking: String,
    /// On the control that offers the grant.
    pub choose_who: String,
    /// Where the machine's key could not be derived.
    pub no_key: String,
    /// Where the runner could not be signed.
    pub no_runner: String,
}

/// The act screen's own words, for the instance at `at`.
#[cfg_attr(feature = "ffi", uniffi::export(name = "act_words"))]
pub fn words(at: String) -> Words {
    Words {
        reading: format!("Loading options from {at}…"),
        unnamed: "No action was specified.".into(),
        asking: format!("Sending request to {at}…"),
        choose_who: "Choose who may reach it".into(),
        no_key: "This device could not derive the host key for that machine. Make sure the \
                 identity that launched it is active."
            .into(),
        no_runner: "This device could not sign the host runner. Make sure the identity that \
                    launched the machine is active."
            .into(),
    }
}

/// What is said where the declaration could not be fetched.
#[cfg_attr(feature = "ffi", uniffi::export(name = "act_unreached"))]
pub fn unreached(at: String, why: String) -> String {
    format!("could not read what {at} declares: {why}")
}

// ------------------------------------------------------------- the request

/// One value as a form body carries it: unreserved characters as they are
/// and every other byte as `%XX`.
pub fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// A request's body: each field as `name=value`, the value escaped, joined
/// by `&`.
pub fn form(fields: &[Given]) -> String {
    fields
        .iter()
        .map(|p| format!("{}={}", p.name, escape(&p.value)))
        .collect::<Vec<_>>()
        .join("&")
}

/// [`hints`], across the boundary.
#[cfg(feature = "ffi")]
#[uniffi::export(name = "act_hints")]
fn hints_ffi(a: Act, query: Option<String>) -> Vec<Given> {
    hints(&a, query.as_deref())
}

/// [`escape`], across the boundary.
#[cfg(feature = "ffi")]
#[uniffi::export(name = "form_escape")]
fn escape_ffi(s: String) -> String {
    escape(&s)
}

/// [`form`], across the boundary.
#[cfg(feature = "ffi")]
#[uniffi::export(name = "form_body")]
fn form_ffi(fields: Vec<Given>) -> String {
    form(&fields)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What `rhtn_daemon::acts` sends, abbreviated, with a second resource
    /// that grants over roles of its own.
    const DECLARATION: &str = r#"
        {"surface":"rhtn/administration@2",
         "node":[
           {"name":"reload","label":"Re-read the hosting file","help":"","about":"node",
            "brings":"nothing","tier":"advanced","parameters":[]},
           {"name":"install","label":"Install a package","help":"the image first","about":"node",
            "brings":"host-key","parameters":[
              {"name":"resource","label":"the resource","kind":"keyhash"},
              {"name":"port","label":"where it listens","kind":"number","low":1,"high":65535},
              {"name":"manifest","label":"its manifest","kind":"text","max":4096}]}],
         "resources":[
           {"resource":"aa","authority":"shop.internal","installed":true,"acts":[
             {"name":"grant","label":"Grant a role","help":"","about":"resource",
              "brings":"nothing","parameters":[
                {"name":"resource","label":"the resource","kind":"keyhash"},
                {"name":"roles","label":"the roles","kind":"several","of":["reader","writer"]},
                {"name":"of","label":"who","kind":"choice","of":["everyone","clients"]},
                {"name":"member","label":"who, where it names one","kind":"member"},
                {"name":"until","label":"when it lapses","kind":"expiry"}]}]},
           {"resource":"bb","authority":"desk.internal","installed":true,"acts":[
             {"name":"grant","label":"Grant a role","help":"","about":"resource",
              "brings":"nothing","parameters":[
                {"name":"resource","label":"the resource","kind":"keyhash"},
                {"name":"roles","label":"the roles","kind":"several","of":["clerk","auditor"]}]}]}]}
    "#;

    fn declared() -> Declared {
        read(DECLARATION).expect("reads")
    }

    fn answers(given: &[(&str, &str)]) -> BTreeMap<String, String> {
        given
            .iter()
            .map(|(k, v)| ((*k).into(), (*v).into()))
            .collect()
    }

    fn pairs(given: &[(&str, &str)]) -> Vec<Given> {
        given.iter().map(|(k, v)| Given::of(k, v)).collect()
    }

    // acceptance: PRD-22
    #[test]
    fn a_declaration_is_read_as_it_was_sent() {
        let d = declared();
        assert!(d.understood(), "the vocabulary is one this client reads");
        assert_eq!(d.node.len(), 2);
        assert_eq!(d.resources.len(), 2);
        assert_eq!(d.resources[0].authority, "shop.internal");
        assert!(d.resources[0].installed);
        // an act is found wherever it was declared
        assert!(d.act("reload", None).is_some());
        assert!(d.act("grant", None).is_some());
        assert!(d.act("fly", None).is_none());
        // **what the client must bring**, which is why the acts are here
        assert_eq!(d.act("reload", None).unwrap().brings, Brings::Nothing);
        let install = d.act("install", None).unwrap();
        assert_eq!(install.brings, Brings::HostKey);
        // the kinds, each with its own bounds
        assert_eq!(install.parameters[0].kind, Kind::Keyhash);
        assert_eq!(
            install.parameters[1].kind,
            Kind::Number {
                low: 1,
                high: 65535
            }
        );
        assert_eq!(install.parameters[2].kind, Kind::Text { max: 4096 });
        let grant = d.act("grant", None).unwrap();
        assert_eq!(
            grant.parameters[1].kind,
            Kind::Several {
                of: vec!["reader".into(), "writer".into()]
            }
        );
        assert_eq!(
            grant.parameters[2].kind,
            Kind::Choice {
                of: vec!["everyone".into(), "clients".into()]
            }
        );
        // what is not JSON is refused, and a wrong shape reads as empty
        assert!(read("not this").is_err());
        assert_eq!(read(r#"{"node":7}"#).unwrap().node.len(), 0);
    }

    // acceptance: PRD-22
    #[test]
    fn an_act_is_looked_for_under_the_resource_it_was_opened_for() {
        let d = declared();
        let roles = |a: &Act| a.parameters[1].kind.clone();
        // **two resources, one act name, fields of their own** [author,
        // 2026-11-29]: the second's grant is the second's
        assert_eq!(
            roles(d.act("grant", Some("bb")).unwrap()),
            Kind::Several {
                of: vec!["clerk".into(), "auditor".into()]
            }
        );
        assert_eq!(
            roles(d.act("grant", Some("aa")).unwrap()),
            Kind::Several {
                of: vec!["reader".into(), "writer".into()]
            }
        );
        // an act of the instance's own is found though a resource is named
        // beside it, hosted or not yet: an install names the resource it
        // is about to make
        assert_eq!(d.act("install", Some("aa")).unwrap().name, "install");
        assert_eq!(d.act("install", Some("cc")).unwrap().name, "install");
        // a resource nobody hosts here has no grant, whoever else has one
        assert!(d.act("grant", Some("cc")).is_none());
        // and a resource that is hosted is not answered for by another
        let mut one = d.clone();
        one.resources[1].acts.clear();
        assert!(one.act("grant", Some("bb")).is_none());
        // the form opened from a link is the named resource's, and a role
        // of its own is taken
        let Opened::Form { form } = opened(
            DECLARATION.into(),
            "grant".into(),
            Some("resource=bb&roles=clerk".into()),
            "10.0.0.1".into(),
        ) else {
            panic!("the grant opens");
        };
        assert_eq!(
            form.answers,
            pairs(&[("resource", "bb"), ("roles", "clerk")])
        );
        assert!(
            refused(&form.act.parameters[1], "clerk").is_none(),
            "a role of the second resource's is refused on its own grant"
        );
        // which is what the first found used to do
        assert_eq!(
            refused(&d.act("grant", Some("aa")).unwrap().parameters[1], "clerk").as_deref(),
            Some("`clerk` is not one of reader, writer")
        );
    }

    // acceptance: PRD-22
    #[test]
    fn a_vocabulary_or_a_kind_this_client_does_not_know_is_named_rather_than_guessed_at() {
        // **a version this client does not read**: the fields may mean
        // something else in it, so nothing of it is drawn
        let other = DECLARATION.replace("rhtn/administration@2", "rhtn/administration@7");
        assert!(!read(&other).unwrap().understood());
        let Opened::Said { words } = opened(other, "reload".into(), None, "10.0.0.1".into()) else {
            panic!("nothing of another vocabulary is drawn");
        };
        assert_eq!(
            words,
            "that node declares its acts in `rhtn/administration@7` and this client reads \
             `rhtn/administration@2`. A newer client will draw them."
        );
        // a kind it does not draw: named, and the act refused as a whole
        let odd = DECLARATION.replace(r#""kind":"keyhash""#, r#""kind":"colour""#);
        let d = read(&odd).unwrap();
        let a = d.act("install", None).unwrap();
        assert_eq!(
            a.parameters[0].kind,
            Kind::Unknown {
                named: "colour".into()
            }
        );
        let why = undrawable(a).expect("an act with a field it cannot draw is refused whole");
        assert!(why.contains("newer client"), "{why}");
        // and a credential it does not know how to bring is a refusal and
        // not a field left empty
        let needs = DECLARATION.replace(r#""brings":"host-key""#, r#""brings":"a-badge""#);
        let d = read(&needs).unwrap();
        let b = d.act("install", None).unwrap();
        assert_eq!(b.brings, Brings::Unknown);
        assert!(undrawable(b).is_some());
        // what it does understand is still drawable
        let d = declared();
        assert!(undrawable(d.act("reload", None).unwrap()).is_none());
        assert!(undrawable(d.act("grant", None).unwrap()).is_none());
        // and an act nobody declared says so
        let Opened::Said { words } =
            opened(DECLARATION.into(), "fly".into(), None, "10.0.0.1".into())
        else {
            panic!("an undeclared act draws nothing");
        };
        assert_eq!(
            words,
            "`fly` is not an act 10.0.0.1 declares. It may have been removed, or this client \
             may be older than the node."
        );
    }

    // acceptance: PRD-22
    #[test]
    fn a_bounce_names_an_act_and_carries_hints_and_nothing_else() {
        assert_eq!(
            bounced("rhtn-act:grant?resource=aa&at=0".into()),
            Some(Bounced {
                name: "grant".into(),
                query: Some("resource=aa&at=0".into())
            })
        );
        assert_eq!(
            bounced("rhtn-act:reload".into()),
            Some(Bounced {
                name: "reload".into(),
                query: None
            })
        );
        // not a bounce at all
        assert_eq!(bounced("http://10.0.0.1:7449/".into()), None);
        assert_eq!(bounced("rhtn-act:".into()), None);
        // a name that is not a name: a page cannot put a path or a scheme
        // where an act's name goes
        assert_eq!(bounced("rhtn-act:../../etc".into()), None);
        assert_eq!(bounced("rhtn-act:Grant".into()), None);
        // **a hint fills a field the act declares, and nothing else**: the
        // query came from the node's own page, and a seized node must not
        // be able to put a value where this client was not going to ask
        let d = declared();
        let grant = d.act("grant", None).unwrap();
        let given = hints(grant, Some("resource=aa&roles=reader&key=secret&unknown=1"));
        assert_eq!(given, pairs(&[("resource", "aa"), ("roles", "reader")]));
        // and it is decoded as a query is
        let install = d.act("install", None).unwrap();
        assert_eq!(
            hints(install, Some("manifest=shop%20internal")),
            pairs(&[("manifest", "shop internal")])
        );
        assert!(hints(grant, None).is_empty());
        // a name given twice keeps the last, where the first stood
        assert_eq!(
            hints(grant, Some("resource=aa&roles=reader&resource=bb")),
            pairs(&[("resource", "bb"), ("roles", "reader")])
        );
        assert_eq!(unescape("a+b%2Cc%"), "a b,c%");
        assert_eq!(unescape("%-1%zz"), "%-1%zz");
        assert_eq!(unescape("caf%C3%A9 \u{1F600}"), "café \u{1F600}");
    }

    // acceptance: PRD-22
    #[test]
    fn the_declared_bounds_are_checked_where_the_person_is_standing() {
        let d = declared();
        let install = d.act("install", None).unwrap();
        let (keyhash, port, manifest) = (
            &install.parameters[0],
            &install.parameters[1],
            &install.parameters[2],
        );
        assert!(refused(keyhash, &"ab".repeat(32)).is_none());
        assert!(refused(keyhash, &"AB".repeat(32)).is_some());
        assert!(refused(keyhash, "ab").is_some());
        assert!(refused(port, "7460").is_none());
        assert!(refused(port, "0").is_some());
        assert!(refused(port, "70000").is_some());
        assert_eq!(refused(port, "seven").as_deref(), Some("it is a number"));
        assert_eq!(
            refused(port, "70000").as_deref(),
            Some("it is between 1 and 65535")
        );
        assert!(refused(manifest, "roles = [\"reader\"]").is_none());
        assert_eq!(
            refused(manifest, &"x".repeat(4097)).as_deref(),
            Some("at most 4096 characters")
        );
        let grant = d.act("grant", None).unwrap();
        assert!(refused(&grant.parameters[1], "reader,writer").is_none());
        assert_eq!(
            refused(&grant.parameters[1], "reader,admin").as_deref(),
            Some("`admin` is not one of reader, writer")
        );
        assert!(refused(&grant.parameters[2], "everyone").is_none());
        assert_eq!(
            refused(&grant.parameters[2], "anybody").as_deref(),
            Some("it is one of everyone, clients")
        );
        // and the first refusal is what the person is told, by its field
        assert_eq!(
            checked(
                install.clone(),
                [("port".to_string(), "0".to_string())]
                    .into_iter()
                    .collect()
            ),
            Checked::Refused {
                words: "`port`: it is between 1 and 65535".into()
            }
        );
    }

    // acceptance: PRD-22
    #[test]
    fn a_set_of_roles_reaches_the_instance_as_one_field_per_value() {
        let d = declared();
        let grant = d.act("grant", None).unwrap();
        assert_eq!(
            body(
                grant,
                &answers(&[
                    ("resource", "aa"),
                    ("roles", "reader,writer"),
                    ("of", "everyone")
                ])
            ),
            pairs(&[
                ("resource", "aa"),
                ("roles", "reader"),
                ("roles", "writer"),
                ("of", "everyone")
            ])
        );
        // an empty field is left out rather than sent empty: what an act
        // needs, the instance names
        assert_eq!(
            body(
                grant,
                &answers(&[("resource", "aa"), ("roles", ""), ("of", "")])
            ),
            pairs(&[("resource", "aa")])
        );
        // and a field the act does not declare never reaches the body,
        // whatever put it in the answers
        assert_eq!(
            body(grant, &answers(&[("resource", "aa"), ("key", "secret")])),
            pairs(&[("resource", "aa")])
        );
        // as a request carries them
        assert_eq!(
            form(&pairs(&[
                ("resource", "aa"),
                ("manifest", "roles = [\"r\"]\n")
            ])),
            "resource=aa&manifest=roles%20%3D%20%5B%22r%22%5D%0A"
        );
    }

    /// **An install that leaves nothing granted says so in a line of its
    /// own**, which is what the grant is offered on as the next step
    /// (`light-client-requirements.md` §10).
    // functional: OPS-025
    #[test]
    fn an_install_that_grants_nobody_is_read_as_that_and_nothing_else_is() {
        assert!(ungranted(Some(
            "installed ab\ngrants none\nnext nobody may reach it until a role is granted on it"
        )));
        assert!(ungranted(Some(
            "installed ab\ngrants owner\nnext you hold all declared roles; nobody else may reach it until a role is granted on it"
        )));
        assert!(!ungranted(Some("installed ab\ngrants 2, kept from before")));
        assert!(!ungranted(Some("the manifest grants none of them")));
        assert!(!ungranted(None));
        // and the grant is what is offered next, on that resource
        assert_eq!(
            next(Some("installed ab\ngrants owner".into()), "ab".into()),
            Some(Bounced {
                name: "grant".into(),
                query: Some("resource=ab".into())
            })
        );
        assert_eq!(
            next(Some("installed ab\ngrants none".into()), "ab".into()),
            Some(Bounced {
                name: "grant".into(),
                query: Some("resource=ab".into())
            })
        );
        assert_eq!(
            next(Some("installed ab\ngrants none".into()), String::new()),
            None
        );
        assert_eq!(
            next(Some("installed ab\ngrants 2".into()), "ab".into()),
            None
        );
    }

    /// **A person is a member and a time is an expiry, as declared**
    /// [author, 2026-11-28]: read as their own kinds, checked as what the
    /// instance reads, and offered as people and as spans, never as hex to
    /// type or seconds to count; and maintenance is read as that.
    // functional: OPS-039
    #[test]
    fn a_member_and_an_expiry_are_read_as_what_they_are_and_maintenance_as_maintenance() {
        let d = declared();
        let grant = d.act("grant", None).unwrap();
        let member = grant
            .parameters
            .iter()
            .find(|p| p.name == "member")
            .unwrap();
        let until = grant.parameters.iter().find(|p| p.name == "until").unwrap();
        assert_eq!(member.kind, Kind::Member);
        assert_eq!(until.kind, Kind::Expiry);
        assert!(
            undrawable(grant).is_none(),
            "both are kinds this client draws"
        );
        assert!(
            d.act("reload", None).unwrap().advanced,
            "reload is maintenance"
        );
        assert!(
            !d.act("install", None).unwrap().advanced,
            "an act naming no tier is not"
        );
        // what reaches the instance is what its route already read
        let who = "ab".repeat(32);
        assert!(refused(member, &who).is_none());
        assert_eq!(refused(member, "Dana").as_deref(), Some("choose who"));
        assert!(refused(until, "1800000000").is_none());
        assert_eq!(
            refused(until, "next week").as_deref(),
            Some("it is a time, or never")
        );
        assert_eq!(lapses_in(7, 1_800_000_000), "1800604800");
        // never is the field left out
        assert_eq!(
            body(grant, &answers(&[("member", &who), ("until", "")])),
            pairs(&[("member", &who)])
        );
        // **who is offered**: this identity first, then its contacts by
        // the name they go by or the start of their key, and a suggestion
        // that is nobody held is kept rather than dropped
        let person = |hex: &str, name: &str| Person {
            hex: hex.repeat(32),
            name: name.into(),
        };
        let me = person("11", "Dana");
        let known = vec![person("22", "Sam"), person("33", ""), person("11", "Dana")];
        let hinted = "44".repeat(32);
        let offered = people(Some(&me), &known, &hinted);
        let names: Vec<&str> = offered.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(
            names,
            ["You (Dana)", "Sam", "33333333…", "44444444… (suggested)"]
        );
        // as the field's list: nobody first, opened on whoever is named
        let list = members(Some(me.clone()), known.clone(), "22".repeat(32));
        assert_eq!(
            list.names,
            ["nobody chosen", "You (Dana)", "Sam", "33333333…"]
        );
        assert_eq!(list.answers[0], "");
        assert_eq!(list.answers[2], "22".repeat(32));
        assert_eq!(list.start, 2);
        assert_eq!(members(Some(me), known, String::new()).start, 0);
        // **when it lapses**: never, each span, a date; and what a link
        // suggested, on which the list opens
        let plain = expiry(String::new(), None);
        assert_eq!(
            plain.names,
            [
                "never",
                "in 7 days",
                "in 30 days",
                "in 90 days",
                "on a date…"
            ]
        );
        assert_eq!(plain.start, 0);
        let hinted = expiry("1800000000".into(), Some("Jan 15, 2027".into()));
        assert_eq!(hinted.names[5], "as suggested: Jan 15, 2027");
        assert_eq!(hinted.start, 5);
        let at = |seconds: &str| Lapsing::At {
            seconds: seconds.into(),
        };
        assert_eq!(expiry_chosen(0, 1_800_000_000, "9".into()), at(""));
        assert_eq!(
            expiry_chosen(1, 1_800_000_000, "9".into()),
            at("1800604800")
        );
        assert_eq!(
            expiry_chosen(3, 1_800_000_000, "9".into()),
            at("1807776000")
        );
        assert_eq!(
            expiry_chosen(4, 1_800_000_000, "9".into()),
            Lapsing::AskForADay
        );
        assert_eq!(expiry_chosen(5, 1_800_000_000, "9".into()), at("9"));
        assert_eq!(expiry_on("Jan 15, 2027".into()), "on Jan 15, 2027");
    }

    // functional: OPS-039
    #[test]
    fn an_act_opens_as_a_form_with_its_hints_in_it() {
        let Opened::Form { form } = opened(
            DECLARATION.into(),
            "grant".into(),
            Some("resource=aa&roles=writer,reader&of=clients&key=secret".into()),
            "10.0.0.1".into(),
        ) else {
            panic!("the grant opens");
        };
        assert_eq!(form.heading, "Grant a role\n\non 10.0.0.1");
        assert_eq!(form.make, "Grant access");
        assert!(form.notes.is_empty());
        let labels: Vec<&str> = form.fields.iter().map(|f| f.label.as_str()).collect();
        assert_eq!(
            labels,
            [
                "the resource",
                "the roles",
                "who",
                "who, where it names one",
                "when it lapses"
            ]
        );
        assert_eq!(
            form.fields[0].drawn,
            Drawn::Entry {
                hint: "64 hex digits".into()
            }
        );
        assert_eq!(form.fields[0].held, "aa");
        assert_eq!(
            form.fields[1].drawn,
            Drawn::Several {
                of: vec!["reader".into(), "writer".into()],
                picked: vec!["writer".into(), "reader".into()]
            }
        );
        assert_eq!(
            form.fields[2].drawn,
            Drawn::Choice {
                of: vec!["everyone".into(), "clients".into()],
                chosen: Some(1)
            }
        );
        assert_eq!(form.fields[3].drawn, Drawn::Member);
        assert_eq!(form.fields[4].drawn, Drawn::Expiry);
        // the answers it starts with are the hints, and no field the act
        // does not declare
        assert_eq!(
            form.answers,
            pairs(&[
                ("resource", "aa"),
                ("roles", "writer,reader"),
                ("of", "clients")
            ])
        );
        // a set's answer follows its boxes
        assert_eq!(
            several_changed("writer,reader".into(), "writer".into(), false),
            "reader"
        );
        assert_eq!(
            several_changed("reader".into(), "writer".into(), true),
            "reader,writer"
        );
        // an act with help and something to bring says both
        let Opened::Form { form } = opened(
            DECLARATION.into(),
            "install".into(),
            None,
            "10.0.0.1".into(),
        ) else {
            panic!("the install opens");
        };
        assert_eq!(
            form.heading,
            "Install a package\n\nthe image first\n\non 10.0.0.1"
        );
        assert_eq!(form.notes.len(), 1);
        assert!(form.notes[0].starts_with("This action runs on the server machine itself."));
        assert_eq!(
            form.fields[1].drawn,
            Drawn::Entry {
                hint: "a number, 1 to 65535".into()
            }
        );
        assert_eq!(
            form.fields[2].drawn,
            Drawn::Entry {
                hint: "text, at most 4096 characters".into()
            }
        );
        // what does not read says so
        assert!(matches!(
            opened("{".into(), "install".into(), None, "10.0.0.1".into()),
            Opened::Said { words } if words.starts_with("what 10.0.0.1 declares does not read: ")
        ));
        let w = words("10.0.0.1".into());
        assert_eq!(w.reading, "Loading options from 10.0.0.1…");
        assert_eq!(w.asking, "Sending request to 10.0.0.1…");
        assert_eq!(w.unnamed, "No action was specified.");
        assert_eq!(w.choose_who, "Choose who may reach it");
        assert_eq!(
            unreached("10.0.0.1".into(), "no route".into()),
            "could not read what 10.0.0.1 declares: no route"
        );
    }
}
