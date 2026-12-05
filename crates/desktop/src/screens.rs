//! **The participant's screens, once the desktop is up**: a rail of orbs
//! — direct messages, every subnet this key is in — a foot with the
//! options and the nameplate, and the place itself beside them, as the
//! phone's shell lays them out (its `ShellActivity` and `Chrome`) [author,
//! 2026-11-23].  There is no meeting here: a desktop has no camera, and
//! somebody is met on a phone.
//!
//! **Everything is drawn from what the kernel says, handed in as plain
//! rows**, so this module is the mapping from the model to the page and
//! nothing else: `main.rs` asks the kernel, builds a [`Snapshot`], and
//! carries the HTML to the window.  A place is drawn whole when it is
//! gone to, and its rail and body alone when something it shows changed,
//! so what is being typed beside them survives a message arriving.

use crate::participant::{Device, escape, hex, shell_with};
use crate::threads::{Chosen, Delivery, Entry, Message};

/// **Where the window is.**
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Place {
    /// The landing place, which the nameplate returns to.
    Home,
    /// Direct messages, which is also the people this key knows.
    Direct,
    /// One thread, with the other party's keyhash in hex.
    Thread(String),
    /// One subnet, by its id in hex: its launchers.
    Subnet(String),
    /// One subnet's options, reached from its name.
    SubnetOptions(String),
    /// This person's own options, reached from the foot.
    Options,
    /// The node serving this desktop: where it is connected, and a node
    /// to connect to, reached from the options as the phone's is.
    Node,
    /// **The nodes this identity runs** [author, 2026-11-26], reached from
    /// the options: each administered from here on a restored desktop, and
    /// another launched at a provider.
    Instances,
    /// **Who this key is under, and what leaving costs**, reached from a
    /// subnet's options: every line the key holds, not that subnet's alone.
    Authority,
    /// The colour of the identity in focus, chosen from the palette.
    Colour,
    /// **How much each subnet's board keeps here**, chosen from the
    /// bounds offered (`light-client-requirements.md` §4.5).
    Pool,
    /// **Which identity is in focus** [author, 2026-11-23], opened by a
    /// double click on the nameplate: the one a direct message starts as.
    Identities,
    /// **One party's options** [author, 2026-11-23], by their keyhash in
    /// hex, opened by a double click on their orb: their colour, mute,
    /// notifications, block.
    Person(String),
    /// **One thread of a subnet's board** [author, 2026-10-27: a thread
    /// takes the whole screen], by the subnet's id and the thread's, both
    /// in hex.
    Board(String, String),
    /// A thread being begun on a subnet's board, by the subnet's id in hex.
    BoardNew(String),
}

impl Place {
    /// A place as the page names it: `home`, `direct`, `options`, `node`,
    /// `thread:<hex>`, `subnet:<hex>`, `subnet-options:<hex>`.
    pub fn parse(s: &str) -> Option<Place> {
        let hex64 = |h: &str| {
            (h.len() == 64 && h.chars().all(|c| c.is_ascii_hexdigit())).then(|| h.to_lowercase())
        };
        match s.split_once(':') {
            None => match s {
                "home" => Some(Place::Home),
                "direct" => Some(Place::Direct),
                "options" => Some(Place::Options),
                "node" => Some(Place::Node),
                "instances" => Some(Place::Instances),
                "authority" => Some(Place::Authority),
                "colour" => Some(Place::Colour),
                "pool" => Some(Place::Pool),
                "identities" => Some(Place::Identities),
                _ => None,
            },
            Some(("thread", h)) => hex64(h).map(Place::Thread),
            Some(("subnet", h)) => hex64(h).map(Place::Subnet),
            Some(("subnet-options", h)) => hex64(h).map(Place::SubnetOptions),
            Some(("person", h)) => hex64(h).map(Place::Person),
            Some(("board-new", h)) => hex64(h).map(Place::BoardNew),
            Some(("board", both)) => {
                let (subnet, thread) = both.split_once(':')?;
                Some(Place::Board(hex64(subnet)?, hex64(thread)?))
            }
            Some(_) => None,
        }
    }

    /// The name [`Place::parse`] reads back.
    pub fn token(&self) -> String {
        match self {
            Place::Home => "home".into(),
            Place::Direct => "direct".into(),
            Place::Options => "options".into(),
            Place::Node => "node".into(),
            Place::Instances => "instances".into(),
            Place::Authority => "authority".into(),
            Place::Colour => "colour".into(),
            Place::Pool => "pool".into(),
            Place::Identities => "identities".into(),
            Place::Thread(h) => format!("thread:{h}"),
            Place::Subnet(h) => format!("subnet:{h}"),
            Place::SubnetOptions(h) => format!("subnet-options:{h}"),
            Place::Person(h) => format!("person:{h}"),
            Place::Board(s, t) => format!("board:{s}:{t}"),
            Place::BoardNew(s) => format!("board-new:{s}"),
        }
    }

    /// **Whether the rail and the foot are drawn**, as the phone's shell
    /// decides it (its `Chrome.chrome`) [author, 2026-11-23: *"same
    /// navigation of options and subnet content"*]: home, a subnet and
    /// direct messages keep them; a thread takes the window, and the
    /// options, reached from the foot, cover it.
    pub fn chrome(&self) -> bool {
        matches!(self, Place::Home | Place::Direct | Place::Subnet(_))
    }

    /// **Where `‹` goes when nothing is behind**: the place this one is
    /// reached from.
    fn parent(&self) -> Place {
        match self {
            Place::Node | Place::Instances | Place::Colour | Place::Pool => Place::Options,
            Place::SubnetOptions(h) | Place::Board(h, _) | Place::BoardNew(h) => {
                Place::Subnet(h.clone())
            }
            Place::Thread(_) | Place::Person(_) => Place::Direct,
            _ => Place::Home,
        }
    }
}

/// **Where the person has been, and where back goes**, by the phone's
/// rules (its `History`) [author, 2026-11-20]: a visit to where you are
/// records nothing, a visit home empties it, a visit to a place already
/// held cuts back to it, and anything else is kept, newest last, the
/// oldest dropped beyond [`History::DEPTH`]. Back is the previous place,
/// and with none, the place this one is reached from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct History {
    here: Place,
    before: Vec<Place>,
}

impl Default for History {
    fn default() -> Self {
        History {
            here: Place::Home,
            before: Vec::new(),
        }
    }
}

impl History {
    /// How many places are kept behind the one shown.
    pub const DEPTH: usize = 32;

    /// The place being shown.
    pub fn here(&self) -> &Place {
        &self.here
    }

    /// Go to `to`, recording the visit as the type's comment says.
    pub fn go(&mut self, to: Place) {
        if to == self.here {
            return;
        }
        if to == Place::Home {
            self.before.clear();
        } else if let Some(at) = self.before.iter().position(|p| *p == to) {
            self.before.truncate(at);
        } else {
            self.before
                .push(std::mem::replace(&mut self.here, Place::Home));
            if self.before.len() > Self::DEPTH {
                self.before.remove(0);
            }
        }
        self.here = to;
    }

    /// Go back, and say where to.
    pub fn back(&mut self) -> &Place {
        self.here = self.before.pop().unwrap_or_else(|| self.here.parent());
        &self.here
    }
}

/// **What this person is in a subnet, drawn as the crown its orb sits
/// in** [author, 2026-10-27], the highest that applies: a full pointed
/// crown for its root, a golden circlet for a node run there, a silver
/// one for a subordinate held there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Crown {
    /// None of the three.
    None,
    /// At least one subordinate.
    Silver,
    /// A node run there.
    Gold,
    /// Its root.
    Full,
}

impl Crown {
    /// What a subnet's three facts come to, root before node before
    /// subordinates.
    pub fn of(root: bool, operator: bool, subordinates: u32) -> Crown {
        if root {
            Crown::Full
        } else if operator {
            Crown::Gold
        } else if subordinates > 0 {
            Crown::Silver
        } else {
            Crown::None
        }
    }
}

/// One subnet as the rail and its page name it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SubnetRow {
    /// Its id, in hex.
    pub id: String,
    /// The name its root published, else this key's own for it.
    pub name: Option<String>,
    /// This key's rank there, said in words.
    pub rank: String,
    /// The crown its orb sits in.
    pub crown: Crown,
    /// **The node serving this key there**, in hex: the patron's, else this
    /// key's own where it is the subnet's root. What that node offers is
    /// what the subnet's page launches.
    pub node: String,
    /// **What waits to be seen there**, the orb's count: a move of its
    /// node to answer, and what its resources ask, rolled up.
    pub unseen: u32,
    /// **The identity holding it**, in hex: what acts there acts as this
    /// one [author, 2026-11-07].
    pub by: String,
    /// That identity's colour, which its orb wears [author, 2026-11-12].
    pub colour: String,
    /// **Whether this key runs a node here**: it published an endpoint
    /// record on the line it holds, which is what an operator is.
    pub operates: bool,
    /// The patron's display alias in this subnet, when not the root.
    pub patron_alias: Option<String>,
    /// Whether this membership is under a patron (not a root genesis).
    pub has_patron: bool,
    /// Unix timestamp (seconds) when adopted into this subnet, if known.
    pub adopted_at: Option<u64>,
    /// This identity's own alias in this subnet, if published.
    pub own_alias: Option<String>,
    /// One-line monospace serving-node status for User Options.
    pub serving_status: String,
}

/// One item in the unified Home activity feed, sorted most-recent-first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FeedItem {
    /// Owning identity's keyhash in hex.
    pub by: String,
    /// Owning identity's colour name in the active palette.
    pub colour: String,
    /// Card heading (contact name, board thread title, or resource/relocation label).
    pub title: String,
    /// Card subtitle (last message snippet, board activity, or waiting notice).
    pub subtitle: String,
    /// Target [`Place::token`] navigated to on click.
    pub go: String,
    /// Unseen/unread badge count (0 hides the badge).
    pub unseen: u32,
    /// Unix timestamp (seconds) used for most-recent-first ordering.
    pub at: u64,
}

/// One infrastructure node operated by the active identity, for User Options.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OperatedNode {
    /// Identity keyhash in hex.
    pub by: String,
    /// One-line monospace status (`<ip> serving <subnet> operated by you as <alias>`).
    pub status: String,
}

/// One person this key knows.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Person {
    /// Their keyhash, in hex.
    pub key: String,
    /// The alias they published, where one has been received.
    pub alias: Option<String>,
    /// How they are known, in words.
    pub how: String,
    /// The identity that met them, in hex.
    pub by: String,
    /// **The picture their profile carries**: the format tag (1 PNG, 2
    /// JPEG, 3 WebP) and the bytes, where one has been received.
    pub picture: Option<(u64, Vec<u8>)>,
    /// **The subnet the two share**, by the name it goes by, where there is
    /// one [author, 2026-11-23].
    pub subnet: Option<String>,
    /// Where they stand from here in it, in levels: above positive.
    pub offset: Option<i32>,
    /// Whether they are in this key's direct line there.
    pub in_line: bool,
}

impl Person {
    /// What the screens call them: their alias, else the start of their key.
    pub fn name(&self) -> String {
        self.alias.clone().unwrap_or_else(|| short(&self.key))
    }
}

/// **One resource a subnet's page launches**, as its node offered it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResourceRow {
    /// The name to show it by.
    pub instance: String,
    /// The node holding it, in hex.
    pub node: String,
    /// The resource's own keyhash, in hex, which is what opens it.
    pub resource: String,
    /// What waits for the person there, its card's count: the resource's
    /// own count and its asks unanswered.
    pub unseen: u32,
    /// **Its icon** [author, 2026-11-23]: the format tag (1 PNG, 2 JPEG,
    /// 3 WebP) and the bytes, where it served one.
    pub icon: Option<(u64, Vec<u8>)>,
}

/// **What every screen is drawn from**: the kernel's answers at one
/// moment, as rows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Snapshot {
    /// This identity's keyhash.
    pub me: Vec<u8>,
    /// **What this person is called**, as the phone's foot has it: a
    /// subnet's own name for them first, then the default the kernel
    /// keeps [author, 2026-10-27]; none where they have published neither.
    pub name: Option<String>,
    /// What this desktop is to it.
    pub device: Device,
    /// **The colour of the identity in focus**, by its palette name: what
    /// the foot wears [author, 2026-11-12].
    pub colour: String,
    /// Active global colour palette mode (`"standard"` or `"colourblind"`).
    pub palette: String,
    /// Default display name stored on the focused identity, if set.
    pub default_alias: Option<String>,
    /// Unix timestamp (seconds) of the focused identity's most recent backup on this desktop.
    pub backup_at: Option<u64>,
    /// Current wall-clock time in Unix seconds (used for backup age & date dividers).
    pub now: u64,
    /// Unified most-recent-first Home activity feed across all identities.
    pub feed: Vec<FeedItem>,
    /// Infrastructure nodes operated by the focused identity, for User Options.
    pub operated_nodes: Vec<OperatedNode>,
    /// **The bound each subnet's board is held under here** for the
    /// identity in focus, in bytes (`light-client-requirements.md` §4.5).
    pub pool: u64,
    /// **Every identity this desktop holds** [author, 2026-11-23], the one
    /// in focus among them.
    pub held: Vec<Holder>,
    /// Where it is connected, in one line.
    pub connection: String,
    /// Every subnet this key is in.
    pub subnets: Vec<SubnetRow>,
    /// The people this key knows, nodes left out.
    pub people: Vec<Person>,
    /// The threads the index names.
    pub threads: Vec<Entry>,
    /// **What each identity chose about each party** [author, 2026-11-23],
    /// by the identity and the party, both in hex; a party absent chose
    /// nothing and has nothing unread.
    pub chosen: std::collections::BTreeMap<(String, String), Chosen>,
    /// **The last line said in each thread**, by the identity and the
    /// party, both in hex: whether it was this identity's, and its text.
    pub last: std::collections::BTreeMap<(String, String), (bool, String)>,
}

impl Snapshot {
    /// What `by` chose about `peer`.
    pub fn chosen_of(&self, by: &str, peer: &str) -> Chosen {
        self.chosen
            .get(&(by.to_string(), peer.to_string()))
            .cloned()
            .unwrap_or_default()
    }

    /// **The direct-message orb's count** [author, 2026-11-23]: what
    /// arrived unseen on every thread neither muted nor blocked.
    pub fn direct_unseen(&self) -> u32 {
        self.chosen
            .values()
            .filter(|c| !c.muted && !c.blocked)
            .map(|c| c.unread)
            .sum()
    }

    /// **The identity a conversation with `peer` is held as**: the one
    /// whose thread it is, else the one that met them, else the one in
    /// focus, as the window's own choice of it goes.
    pub fn holder_of(&self, peer: &str) -> String {
        self.threads
            .iter()
            .find(|t| t.peer == peer)
            .map(|t| t.by.clone())
            .or_else(|| {
                self.people
                    .iter()
                    .find(|p| p.key == peer)
                    .map(|p| p.by.clone())
            })
            .unwrap_or_else(|| hex(&self.me))
    }

    /// The person `by` knows as `peer`, where they are one.
    pub fn person(&self, by: &str, peer: &str) -> Option<&Person> {
        self.people.iter().find(|p| p.by == by && p.key == peer)
    }

    /// This person's name, else the start of their key.
    pub fn who(&self) -> String {
        self.name
            .clone()
            .unwrap_or_else(|| format!("{}…", short(&hex(&self.me))))
    }

    /// What the screens call the party with key `peer`: a thread's name,
    /// a contact's alias, else the start of the key.
    pub fn name_of(&self, peer: &str) -> String {
        self.people
            .iter()
            .find(|p| p.key == peer)
            .and_then(|p| p.alias.clone())
            .or_else(|| {
                self.threads
                    .iter()
                    .find(|t| t.peer == peer && t.name != peer)
                    .map(|t| t.name.clone())
            })
            .unwrap_or_else(|| short(peer))
    }
}

/// **What a place shows beyond the snapshot**: a thread's newest page, a
/// subnet's launchers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Body {
    /// The place needs nothing more.
    Plain,
    /// A thread's messages, oldest first, and whether earlier ones exist.
    Thread(Vec<Message>, bool),
    /// **What a subnet's node offers this key**, one launcher each
    /// [author, 2026-11-23]: swept at every connection and whenever the
    /// subnet is opened, never browsed. **And its board beside them**
    /// [author, 2026-10-27]: the threads this key's pool holds.
    Launchers(Vec<ResourceRow>, BoardList),
    /// **One thread of a subnet's board**: its title where the post that
    /// began it is held, its posts oldest first, and the time they are
    /// read at.
    Board {
        /// The thread's title.
        title: Option<String>,
        /// Its posts, oldest first.
        posts: Vec<rhtn_model::BoardPost>,
        /// Now, in seconds: what a post's age is said against.
        now: u64,
    },
    /// **The lines this key holds**, each with its patron's alias where one
    /// is held.
    Authority(Vec<LineRow>),
}

/// **A subnet's board as its page lists it**: the threads held, the one
/// with the newest post first, and the time they are read at.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BoardList {
    /// The threads.
    pub threads: Vec<rhtn_model::BoardThread>,
    /// Now, in seconds.
    pub now: u64,
}

/// One line of authority this key holds, as the authority screen rolls it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LineRow {
    /// The line, as the kernel holds it.
    pub line: rhtn_model::Line,
    /// The patron's alias, where one has been received.
    pub alias: Option<String>,
    /// The identity holding the line, in hex, which is the one that leaves.
    pub by: String,
}

/// **One identity this desktop holds**, as the picker lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Holder {
    /// Its keyhash, in hex.
    pub by: String,
    /// What it is called, else none and its key stands in.
    pub name: Option<String>,
    /// Its colour.
    pub colour: String,
}

/// **The identity colours (Standard palette)** [author, 2026-12-02], each
/// with the full-chroma CSS token it is drawn in (`ui/tokens.css`).
pub const PALETTE: [(&str, &str); 24] = [
    ("Red", "--identity-red"),
    ("Green", "--identity-green"),
    ("Purple", "--identity-purple"),
    ("Blue", "--identity-blue"),
    ("Orange", "--identity-orange"),
    ("Teal", "--identity-teal"),
    ("Pink", "--identity-pink"),
    ("Slate", "--identity-slate"),
    ("Crimson", "--identity-crimson"),
    ("Coral", "--identity-coral"),
    ("Amber", "--identity-amber"),
    ("Ochre", "--identity-ochre"),
    ("Olive", "--identity-olive"),
    ("Moss", "--identity-moss"),
    ("Emerald", "--identity-emerald"),
    ("Jade", "--identity-jade"),
    ("Cyan", "--identity-cyan"),
    ("Cerulean", "--identity-cerulean"),
    ("Cobalt", "--identity-cobalt"),
    ("Indigo", "--identity-indigo"),
    ("Violet", "--identity-violet"),
    ("Orchid", "--identity-orchid"),
    ("Magenta", "--identity-magenta"),
    ("Rose", "--identity-rose"),
];

/// **The identity colours (Colorblind-friendly palette)** [author, 2026-12-02],
/// matching `:root[data-palette="colourblind"]` in `ui/tokens.css`.
pub const COLOURBLIND_PALETTE: [(&str, &str); 24] = [
    ("Cobalt", "--identity-cobalt"),
    ("Ochre", "--identity-ochre"),
    ("Teal", "--identity-teal"),
    ("Vermilion", "--identity-vermilion"),
    ("Plum", "--identity-plum"),
    ("Cerulean", "--identity-cerulean"),
    ("Bronze", "--identity-bronze"),
    ("Slate", "--identity-slate"),
    ("Navy", "--identity-navy"),
    ("Royal", "--identity-royal"),
    ("Sky", "--identity-sky"),
    ("Petrol", "--identity-petrol"),
    ("Pine", "--identity-pine"),
    ("Spruce", "--identity-spruce"),
    ("Gold", "--identity-gold"),
    ("Olive", "--identity-olive"),
    ("Amber", "--identity-amber"),
    ("Rust", "--identity-rust"),
    ("Wine", "--identity-wine"),
    ("Berry", "--identity-berry"),
    ("Orchid", "--identity-orchid"),
    ("Violet", "--identity-violet"),
    ("Umber", "--identity-umber"),
    ("Graphite", "--identity-graphite"),
];

/// Return the 24-hue palette for `mode` (`"colourblind"` or `"standard"`).
#[must_use]
pub fn palette_for(mode: &str) -> &'static [(&'static str, &'static str); 24] {
    if mode == "colourblind" {
        &COLOURBLIND_PALETTE
    } else {
        &PALETTE
    }
}

/// Whether `name` belongs to either supported 24-hue palette.
#[must_use]
pub fn is_palette_colour(name: &str) -> bool {
    PALETTE.iter().any(|(n, _)| *n == name) || COLOURBLIND_PALETTE.iter().any(|(n, _)| *n == name)
}

/// **A person's colour** [author, 2026-11-23: *"in a characteristic
/// color"*], by the palette's name: the one chosen for them, else the one
/// their key gives them — its first byte, over the palette, as the phone's
/// `Chrome.personColour` takes it.
pub fn person_colour<'a>(chosen: Option<&'a str>, peer: &str) -> &'a str {
    person_colour_in("standard", chosen, peer)
}

/// **A person's colour** under the active palette `mode`.
pub fn person_colour_in<'a>(mode: &str, chosen: Option<&'a str>, peer: &str) -> &'a str {
    let pal = palette_for(mode);
    if let Some(c) = chosen.filter(|c| pal.iter().any(|(n, _)| n == c)) {
        return c;
    }
    let first = peer
        .get(..2)
        .and_then(|b| u8::from_str_radix(b, 16).ok())
        .unwrap_or(0);
    pal[usize::from(first) % pal.len()].0
}

/// **How much of a person's colour their bubbles wear** over the ground,
/// in percent: a low-saturation version of it, as the phone's
/// `Chrome.BUBBLE_SHARE`.
pub const BUBBLE_SHARE: u32 = 28;

/// The full-chroma identity token a palette name is drawn in; the orb's own
/// where the name is none of the palette's.
pub fn token(name: &str) -> &'static str {
    PALETTE
        .iter()
        .chain(COLOURBLIND_PALETTE.iter())
        .find(|(n, _)| *n == name)
        .map_or("--rail-orb", |(_, t)| t)
}

/// The full-chroma identity token for `name` under palette `mode` (falling back
/// to the first hue of `mode` if a stored colour name belongs to the other palette).
pub fn token_in(mode: &str, name: &str) -> &'static str {
    let pal = palette_for(mode);
    pal.iter()
        .find(|(n, _)| *n == name)
        .map_or(pal[0].1, |(_, t)| t)
}

/// The muted contact CSS variable for `name` (e.g. `"Pink"` -> `"--contact-pink"`),
/// matching G1's full-chroma identity vs muted contact separation.
#[must_use]
pub fn contact_token_in(mode: &str, name: &str) -> String {
    let ident = token_in(mode, name);
    ident.replacen("--identity-", "--contact-", 1)
}

/// Quick Unicode emoji bar offered in DM and Board compose boxes.
const QUICK_EMOJIS: [&str; 16] = [
    "👍", "❤️", "😂", "🎉", "🙏", "🔥", "👀", "✅", "🤔", "👏", "💯", "🙌", "😄", "😮", "😢", "✨",
];

fn emoji_picker() -> String {
    let btns: String = QUICK_EMOJIS
        .iter()
        .map(|e| format!("<button type=\"button\" data-emoji=\"{e}\">{e}</button>"))
        .collect();
    format!("<div id=\"emoji-bar\" class=\"emoji-bar\" hidden>{btns}</div>")
}

/// **A place drawn whole**: the page the window loads when it is gone to.
/// The phone's layout [author, 2026-11-23]: *"narrow side navigation wide
/// enough for orbs only (preserve as much space as possible for the main
/// content)"*, the foot beneath, and a place that hides them carrying its
/// own way back.
pub fn page(snap: &Snapshot, place: &Place, body: &Body) -> String {
    let compose = match place {
        // **not answered once blocked**, nor where the sender could not be
        // attributed: a reply goes only to a contact [author, 2026-11-20]
        Place::Thread(peer) if snap.chosen_of(&snap.holder_of(peer), peer).blocked => String::new(),
        Place::Thread(peer) if snap.chosen_of(&snap.holder_of(peer), peer).unverified => {
            "<p class=\"sub\">Unverified: this sender could not be attributed, so it cannot be \
             answered from here.</p>"
                .to_string()
        }
        Place::Thread(peer) => format!(
            "<div id=\"compose\">{}<textarea id=\"text\" rows=\"3\" data-peer=\"{peer}\" \
             placeholder=\"Say something to {}\"></textarea>\
             <div class=\"compose-tools\"><button id=\"send\">Send</button>\
             <button type=\"button\" id=\"toggle-emoji\" title=\"Insert emoji\">☺</button></div></div>",
            emoji_picker(),
            escape(&snap.name_of(peer))
        ),
        // **a reply states its thread's reach and offers none** [author,
        // 2026-10-27]: read from where this key stands, as each post's is
        Place::Board(subnet, thread) => {
            let reach = match body {
                Body::Board { posts, .. } => posts.first().map(|p| reach(p.up, p.down)),
                _ => None,
            };
            format!(
                "<div id=\"compose\">{}<textarea id=\"board-reply\" rows=\"3\" \
                 data-subnet=\"{subnet}\" data-thread=\"{thread}\" \
                 placeholder=\"Reply to the thread\"></textarea>\
                 <div class=\"compose-tools\"><button id=\"board-send\">Reply</button>\
                 <button type=\"button\" id=\"toggle-emoji\" title=\"Insert emoji\">☺</button>\
                 <small class=\"sub\">{}</small></div></div>",
                emoji_picker(),
                reach.map_or(String::new(), |r| format!(
                    "It travels as the thread does: {r}"
                ))
            )
        }
        // **a new thread says how far it travels**, `+2/-2` until changed
        // [author, 2026-10-27], a level at a time either way
        Place::BoardNew(subnet) => format!(
            "<div id=\"compose\">{}<p><input id=\"board-title\" maxlength=\"128\" placeholder=\"Title\"></p>\
             <textarea id=\"board-text\" rows=\"6\" placeholder=\"What you want to say\"></textarea>\
             <p><label>Levels up <input id=\"board-up\" type=\"number\" min=\"0\" max=\"24\" \
             value=\"2\"></label> <label>Levels down <input id=\"board-down\" type=\"number\" \
             min=\"0\" max=\"24\" value=\"2\"></label></p>\
             <div class=\"compose-tools\"><button id=\"board-post\" data-subnet=\"{subnet}\">Post</button>\
             <button type=\"button\" id=\"toggle-emoji\" title=\"Insert emoji\">☺</button></div></div>",
            emoji_picker(),
        ),
        _ => String::new(),
    };
    let main = format!("<main id=\"main\">{}</main>", main(snap, place, body));
    shell_with(
        "FuerosNet",
        &snap.palette,
        &if place.chrome() {
            format!(
                "<nav id=\"rail\">{}</nav>\n{main}\n<footer id=\"foot\">{}</footer>",
                rail(snap, place),
                foot(snap)
            )
        } else {
            format!("{main}\n{compose}")
        },
    )
}

/// **A place redrawn where it stands**: the rail, the foot and the body
/// replaced, anything typed beside them kept, and a thread scrolled to its
/// newest.
pub fn refresh(snap: &Snapshot, place: &Place, body: &Body) -> String {
    let pal_js = if snap.palette == "colourblind" {
        "document.documentElement.dataset.palette='colourblind';"
    } else {
        "delete document.documentElement.dataset.palette;"
    };
    format!(
        "(() => {{ {pal_js} const put = (id, h) => {{ const e = document.getElementById(id); \
         if (e) e.innerHTML = h; }}; put('rail', {}); put('foot', {}); put('main', {}); }})();\
         newest();",
        js(&rail(snap, place)),
        js(&foot(snap)),
        js(&main(snap, place, body))
    )
}

/// **The rail**: direct messages pinned (`Msg.` outlined in the active
/// identity's colour), a divider, then an orb for every subnet, each in its
/// crown and wearing its count (plus the yellow `!` second-patron indicator
/// orb beneath a single-patron identity's subnet). No meeting orb: a desktop
/// has no camera, and somebody is met on a phone.
pub fn rail(snap: &Snapshot, place: &Place) -> String {
    let active_tok = token_in(&snap.palette, &snap.colour);
    let mut out = format!(
        "<a class=\"orb dm{}\" data-go=\"direct\" title=\"{}\" aria-label=\"{}\">\
         <span class=\"disc\" style=\"border-color: var({active_tok})\">Msg.</span>{}</a>\n",
        if matches!(place, Place::Direct | Place::Thread(_)) {
            " here"
        } else {
            ""
        },
        escape(&format!("Direct messages{}", said(snap.direct_unseen()))),
        escape(&format!("Direct messages{}", said(snap.direct_unseen()))),
        count(snap.direct_unseen()),
    );
    if !snap.subnets.is_empty() {
        out.push_str("<hr>\n");
    }
    let me_hex = hex(&snap.me);
    let single_patron = snap
        .subnets
        .iter()
        .filter(|s| s.by == me_hex && s.has_patron)
        .count()
        == 1;
    let mut shown_alert = false;
    for s in &snap.subnets {
        let p = Place::Subnet(s.id.clone());
        let standing = match s.crown {
            Crown::Full => ", you are its root",
            Crown::Gold => ", you run a node here",
            Crown::Silver => ", you have a subordinate here",
            Crown::None => "",
        };
        out.push_str(&orb(
            &p,
            *place == p,
            &mark(s.name.as_deref(), &s.id),
            &format!("{}{standing}{}", subnet_name(s), said(s.unseen)),
            s.crown,
            s.unseen,
            // **a subnet's orb wears the colour of the identity holding it**
            // [author, 2026-11-12]
            Some(token_in(&snap.palette, &s.colour)),
        ));
        if single_patron && !shown_alert && s.by == me_hex && s.has_patron {
            shown_alert = true;
            out.push_str(
                "<a class=\"orb alert\" data-prd04=\"1\" \
                 title=\"Single patron connection — consider a second adoption\" \
                 aria-label=\"Single patron connection warning\">\
                 <span class=\"disc\">!</span></a>\n",
            );
        }
    }
    out
}

/// One orb: the crown's back, the disc in its colour with its mark, the
/// crown's front sweep, and the count above its corner.
#[allow(clippy::too_many_arguments)]
fn orb(
    to: &Place,
    here: bool,
    mark: &str,
    said: &str,
    crown: Crown,
    unseen: u32,
    colour_token: Option<&str>,
) -> String {
    format!(
        "<a class=\"orb{}\" data-go=\"{}\" title=\"{}\" aria-label=\"{}\">{}\
         <span class=\"disc\"{}>{}</span>{}{}</a>\n",
        if here { " here" } else { "" },
        to.token(),
        escape(said),
        escape(said),
        band(crown, false),
        colour_token
            .map(|t| format!(" style=\"background: var({t})\""))
            .unwrap_or_default(),
        escape(mark),
        band(crown, true),
        count(unseen)
    )
}

/// **Half of a crown**, as the phone draws it (its `Crowns`), in the orb's
/// own box of a hundred: the band's back passes behind the orb, its front
/// sweep crosses the orb's foot, and only the full crown has points.
fn band(crown: Crown, front: bool) -> String {
    let (colour, width) = match crown {
        Crown::None => return String::new(),
        Crown::Silver => ("var(--rail-silver)", 2.3),
        Crown::Gold | Crown::Full => ("var(--rail-gold)", 3.0),
    };
    let bow = if front { 100.0 } else { 57.6 };
    let points = if front && crown == Crown::Full {
        [
            "20.3,79.2 28.6,75.7 37,87.4",
            "40.9,88.5 50,71.2 59.1,88.5",
            "63,87.4 71.4,75.7 79.7,79.2",
        ]
        .iter()
        .map(|p| format!("<polygon points=\"{p}\" fill=\"{colour}\"/>"))
        .collect()
    } else {
        String::new()
    };
    format!(
        "<svg class=\"{}\" viewBox=\"0 0 100 100\" aria-hidden=\"true\">{points}\
         <path d=\"M19.7 78.8 Q50 {bow} 80.3 78.8\" fill=\"none\" stroke=\"{colour}\" \
         stroke-width=\"{width}\" stroke-linecap=\"round\"/></svg>",
        if front { "front" } else { "behind" }
    )
}

/// **The foot**: the options orb, marked as this person, and the
/// nameplate, which is home.
pub fn foot(snap: &Snapshot) -> String {
    // **the options orb and the nameplate wear the colour of the identity
    // in focus** [author, 2026-11-12]
    let wears = format!(
        " style=\"background: var({})\"",
        token_in(&snap.palette, &snap.colour)
    );
    format!(
        "<a class=\"me\" data-go=\"options\"{wears} title=\"You, and this desktop's options\" \
         aria-label=\"You, and this desktop's options\">{}</a>\
         <a class=\"plate\" data-go=\"home\"{wears}><b{}>{}</b><small>home</small></a>",
        escape(&mark(snap.name.as_deref(), &hex(&snap.me))),
        if snap.name.is_some() {
            ""
        } else {
            " class=\"mono\""
        },
        escape(&snap.who()),
    )
}

/// **What an orb says when it has no picture**, as the phone's does: two
/// letters of the name, or four hex characters of the keyhash where no
/// name has reached this device.
pub fn mark(alias: Option<&str>, id: &str) -> String {
    let name = alias.unwrap_or("").trim();
    if name.is_empty() {
        return id.chars().take(4).collect();
    }
    let words: Vec<&str> = name.split_whitespace().collect();
    let initial = |w: &str| {
        w.chars()
            .next()
            .map(|c| c.to_uppercase().collect::<String>())
    };
    match words.as_slice() {
        [a, b, ..] => format!(
            "{}{}",
            initial(a).unwrap_or_default(),
            initial(b).unwrap_or_default()
        ),
        _ => {
            let mut c = name.chars();
            let first = c.next().map(|c| c.to_uppercase().collect::<String>());
            format!(
                "{}{}",
                first.unwrap_or_default(),
                c.next().map(String::from).unwrap_or_default()
            )
        }
    }
}

fn main(snap: &Snapshot, place: &Place, body: &Body) -> String {
    match place {
        Place::Home => home(snap),
        Place::Direct => direct(snap),
        Place::Thread(peer) => match body {
            Body::Thread(messages, more) => thread(snap, peer, messages, *more),
            _ => thread(snap, peer, &[], false),
        },
        Place::Subnet(id) => match body {
            Body::Launchers(rows, board) => subnet(snap, id, rows, board),
            _ => subnet(snap, id, &[], &BoardList::default()),
        },
        Place::Board(subnet, _) => match body {
            Body::Board { title, posts, now } => {
                board_thread(snap, subnet, title.as_deref(), posts, *now)
            }
            _ => board_thread(snap, subnet, None, &[], 0),
        },
        Place::BoardNew(subnet) => board_new(snap, subnet),
        Place::SubnetOptions(id) => subnet_options(snap, id),
        Place::Options => options(snap),
        Place::Node => node(snap),
        Place::Instances => instances(snap),
        Place::Colour => colour(snap),
        Place::Pool => pool(snap),
        Place::Identities => identities(snap),
        Place::Person(peer) => person(snap, peer),
        Place::Authority => match body {
            Body::Authority(lines) => authority(lines),
            _ => authority(&[]),
        },
    }
}

/// **A place's title**: pinned russet header bar with `‹` where the place
/// hides the chrome, and a subtle clickable affordance where the title leads on.
fn bar(title: &str, back: bool, go: Option<&Place>) -> String {
    let title = escape(title);
    format!(
        "<header class=\"bar{}\">{}<h1>{}</h1></header>\n",
        if back { " pinned" } else { "" },
        if back {
            "<button class=\"back\" data-act=\"back\" aria-label=\"Back\">‹</button>"
        } else {
            ""
        },
        match go {
            Some(p) => format!(
                "<a data-go=\"{}\">{title} <span class=\"afford\" aria-hidden=\"true\">⚙ ›</span></a>",
                p.token()
            ),
            None => title,
        }
    )
}

/// **One row that goes somewhere**, as the phone's options list them: a
/// label, and beneath it what that is.
fn row(label: &str, sub: &str, attrs: &str) -> String {
    format!(
        "<button class=\"row\" {attrs}><span>{}</span><small>{}</small></button>\n",
        escape(label),
        escape(sub)
    )
}

/// Seven days in seconds: Home's backup reminder cooldown (`Robot/ui-pass-spec.md` §2B).
const BACKUP_COOLDOWN_SECS: u64 = 7 * 86_400;

/// **Home**: unified most-recent-first activity feed across all DMs, boards,
/// waiting resources, and pending relocations, plus the pinned bottom Backup
/// action (hidden for 7 days after a backup) and restore-import prompt when
/// a restored desktop has no archive yet.
fn home(snap: &Snapshot) -> String {
    let mut out = String::new();
    // **a restore brings back the key and not the archive**, and says both
    // (`light-client-requirements.md` §2): asked here until the archive is
    // in, which an empty one is the sign of
    if snap.device == Device::Restored && snap.subnets.is_empty() {
        out.push_str(BACKUP);
    }
    if !snap.feed.is_empty() {
        out.push_str("<h1>Activity</h1>\n<div class=\"talks\">\n");
        for item in &snap.feed {
            let edge = token_in(&snap.palette, &item.colour);
            out.push_str(&format!(
                "<a class=\"talk\" data-go=\"{}\" style=\"border-color: var({edge})\">\
                 <span class=\"lines\"><span><b>{}</b></span>\
                 <span><small>{}</small></span></span>{}</a>\n",
                escape(&item.go),
                escape(&item.title),
                escape(&item.subtitle),
                count(item.unseen),
            ));
        }
        out.push_str("</div>\n");
    } else if snap.device != Device::Restored || !snap.subnets.is_empty() {
        out.push_str(
            "<h1>Home</h1>\n<p class=\"sub\">Recent messages, board activity, and notices \
             across all your subnets will appear here.</p>\n",
        );
    }
    if snap.device == Device::Restored && !snap.subnets.is_empty() {
        let label = match snap.backup_at {
            None => Some("Make a Backup"),
            Some(ts) if snap.now.saturating_sub(ts) >= BACKUP_COOLDOWN_SECS => {
                Some("Refresh your Backup")
            }
            Some(_) => None,
        };
        if let Some(btn) = label {
            out.push_str(&format!(
                "<div class=\"home-backup\"><button data-export-backup=\"1\">{btn}</button></div>\n"
            ));
        }
    }
    out
}

fn direct(snap: &Snapshot) -> String {
    let mut out = String::from("<h1>Direct messages</h1>\n");
    if snap.threads.is_empty() && snap.people.is_empty() {
        out.push_str(
            "<p class=\"sub\">Nobody yet. Somebody is met on a phone; once met, they are \
             here too, and a message sent from either device is one conversation.</p>",
        );
        return out;
    }
    if !snap.threads.is_empty() {
        out.push_str("<h2>Conversations</h2>\n<div class=\"talks\">\n");
        // **a blocked party's card goes last**, where it is unblocked from
        let (open, blocked): (Vec<&Entry>, Vec<&Entry>) = snap
            .threads
            .iter()
            .partition(|t| !snap.chosen_of(&t.by, &t.peer).blocked);
        for t in open.into_iter().chain(blocked) {
            out.push_str(&card(snap, &t.by, &t.peer, true));
        }
        out.push_str("</div>\n");
    }
    let quiet: Vec<&Person> = snap
        .people
        .iter()
        .filter(|p| !snap.threads.iter().any(|t| t.peer == p.key))
        .collect();
    if !quiet.is_empty() {
        out.push_str("<h2>People</h2>\n<div class=\"talks\">\n");
        for p in quiet {
            out.push_str(&card(snap, &p.by, &p.key, false));
        }
        out.push_str("</div>\n");
    }
    out
}

/// **A person's orb** [author, 2026-11-23]: the picture their profile
/// carries, else their initial on their muted contact colour; a double click
/// opens their options, where the phone presses and holds.
fn person_orb(snap: &Snapshot, by: &str, peer: &str) -> String {
    let name = snap.name_of(peer);
    let colour = contact_token_in(
        &snap.palette,
        person_colour_in(
            &snap.palette,
            snap.chosen_of(by, peer).colour.as_deref(),
            peer,
        ),
    );
    let inner = match snap.person(by, peer).and_then(|p| p.picture.as_ref()) {
        Some((format, bytes)) => format!(
            "<img alt=\"\" src=\"data:{};base64,{}\">",
            match format {
                2 => "image/jpeg",
                3 => "image/webp",
                _ => "image/png",
            },
            base64(bytes)
        ),
        None => escape(
            &name
                .chars()
                .next()
                .map(|c| c.to_uppercase().collect::<String>())
                .unwrap_or_default(),
        ),
    };
    format!(
        "<span class=\"who\" data-person=\"{peer}\" style=\"background: var({colour})\" \
         title=\"{} — double-click for their options\">{inner}</span>",
        escape(&name)
    )
}

/// **One card the width of the page** [author, 2026-11-23]: the person's
/// orb; their name in bold, the subnet the two share and where they stand
/// from here in it, in bold where they are in this key's direct line; what
/// arrived unseen; and what was muted. Edged in the colour of the identity
/// it is held as [author, 2026-11-12].
fn card(snap: &Snapshot, by: &str, peer: &str, thread: bool) -> String {
    let c = snap.chosen_of(by, peer);
    let p = snap.person(by, peer);
    let place = p
        .and_then(|p| p.subnet.as_ref().map(|s| (p, s)))
        .map(|(p, s)| {
            let at = match p.offset {
                Some(n) if n > 0 => format!(" +{n}"),
                Some(n) => format!(" {n}"),
                None => String::new(),
            };
            format!(
                " <span class=\"place\">{}{}</span>",
                escape(s),
                if p.in_line && !at.is_empty() {
                    format!(" <b>{}</b>", at.trim())
                } else {
                    at
                }
            )
        })
        .unwrap_or_default();
    // **the last line said**, then what was muted about them, as the
    // phone's card has it
    let said = snap.last.get(&(by.to_string(), peer.to_string()));
    let line = if c.blocked {
        "blocked".to_string()
    } else if !thread {
        "nothing said yet".to_string()
    } else {
        match said {
            None => "no messages".to_string(),
            Some((true, text)) => format!("me: {}", plain_snippet(text)),
            Some((false, text)) => plain_snippet(text),
        }
    };
    let quiet = if c.blocked {
        ""
    } else if c.muted {
        " · muted"
    } else if c.silent {
        " · notifications muted"
    } else {
        ""
    };
    let note: String = format!("{line}{quiet}").chars().take(160).collect();
    let edge = snap
        .held
        .iter()
        .find(|h| h.by == by)
        .map(|h| token_in(&snap.palette, &h.colour))
        .unwrap_or("--rule");
    format!(
        "<a class=\"talk{}\" data-go=\"thread:{peer}\" style=\"border-color: var({edge})\">{}\
         <span class=\"lines\"><span><b>{}</b>{place}</span><span><small>{}</small></span></span>{}</a>\n",
        if c.blocked { " blocked" } else { "" },
        person_orb(snap, by, peer),
        escape(&snap.name_of(peer)),
        escape(&note),
        if c.unread > 0 {
            format!(
                "<sup{}>{}</sup>",
                if c.muted { " class=\"muted\"" } else { "" },
                c.unread
            )
        } else {
            String::new()
        }
    )
}

/// **One party's options** [author, 2026-11-23]: their colour, chosen from
/// the palette or left to the one their key gives them, and mute, mute
/// notifications and block, each a toggle saying what it will do.
fn person(snap: &Snapshot, peer: &str) -> String {
    let by = snap.holder_of(peer);
    let c = snap.chosen_of(&by, peer);
    let mut out = bar(&snap.name_of(peer), true, None);
    out.push_str(&format!(
        "<p class=\"sub mono\">{peer}</p>\n<h2>Color</h2>\n"
    ));
    let given = person_colour_in(&snap.palette, None, peer);
    out.push_str(&format!(
        "<button class=\"row\" data-person-set=\"colour\" data-peer=\"{peer}\" data-tint=\"\">\
         <span><i class=\"swatch\" style=\"background: var({})\"></i>{}Default ({given})</span></button>\n",
        contact_token_in(&snap.palette, given),
        if c.colour.is_none() { "● " } else { "" }
    ));
    for (name, _) in palette_for(&snap.palette) {
        let ct = contact_token_in(&snap.palette, name);
        out.push_str(&format!(
            "<button class=\"row\" data-person-set=\"colour\" data-peer=\"{peer}\" \
             data-tint=\"{name}\"><span><i class=\"swatch\" style=\"background: var({ct})\"></i>\
             {}{name}</span></button>\n",
            if c.colour.as_deref() == Some(*name) {
                "● "
            } else {
                ""
            }
        ));
    }
    out.push_str("<h2>Options</h2>\n");
    for (set, on, off, now) in [
        ("muted", "Unmute", "Mute", c.muted),
        (
            "silent",
            "Unmute notifications",
            "Mute notifications",
            c.silent,
        ),
        ("blocked", "Unblock", "Block", c.blocked),
    ] {
        out.push_str(&format!(
            "<button class=\"row\" data-person-set=\"{set}\" data-peer=\"{peer}\"><span>{}</span>\
             </button>\n",
            if now { on } else { off }
        ));
    }
    out
}

/// Convert Unix days since 1970-01-01 into `(year, month 1..=12, day 1..=31)`.
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    (y, m as u32, d as u32)
}

const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

fn format_date_label(ts: i64, now_s: u64) -> String {
    let day = ts.div_euclid(86_400);
    let now_day = (now_s as i64).div_euclid(86_400);
    if now_s > 0 {
        if day == now_day {
            return "Today".to_string();
        }
        if day == now_day - 1 {
            return "Yesterday".to_string();
        }
    }
    let (y, m, d) = civil_from_days(day);
    let mon = MONTHS
        .get((m.saturating_sub(1)) as usize)
        .copied()
        .unwrap_or("Jan");
    let (ny, _, _) = civil_from_days(now_day);
    if now_s > 0 && y == ny {
        format!("{mon} {d}")
    } else {
        format!("{mon} {d}, {y}")
    }
}

fn format_adoption_date(ts: u64) -> String {
    let (y, m, d) = civil_from_days((ts as i64).div_euclid(86_400));
    let mon = MONTHS
        .get((m.saturating_sub(1)) as usize)
        .copied()
        .unwrap_or("Jan");
    format!("{mon} {d:02}, {y}")
}

fn format_time_hm(ts: i64) -> String {
    let secs = ts.rem_euclid(86_400);
    let h24 = (secs / 3600) as u32;
    let min = ((secs % 3600) / 60) as u32;
    let (h12, ampm) = match h24 {
        0 => (12, "AM"),
        1..=11 => (h24, "AM"),
        12 => (12, "PM"),
        _ => (h24 - 12, "PM"),
    };
    format!("{h12}:{min:02} {ampm}")
}

/// Short single-line plain summary of a potentially rich-encoded message body
/// for conversation cards and Home feed snippets.
fn plain_snippet(raw: &str) -> String {
    let body = rhtn_ffi::shell::rich::decode_rich_body(raw.to_string());
    if let Some(ref f) = body.file_offer {
        return format!("📎 {}", f.name);
    }
    if let Some(ref st) = body.sticker {
        return format!(":{}:", st.name);
    }
    if !body.text.trim().is_empty() {
        return body.text;
    }
    if let Some(ref p) = body.preview {
        return p.title.clone();
    }
    raw.to_string()
}

/// Render a decoded rich body (`rhtn_ffi::shell::rich::RichBody`) as safe HTML:
/// escaped prose, sender-attached link previews (with optional WebP thumb),
/// interactive `fueros://resource` asset cards, direct file offer cards, and
/// standalone stickers.
fn render_rich_body(raw: &str, by: &str) -> String {
    let body = rhtn_ffi::shell::rich::decode_rich_body(raw.to_string());
    let mut out = String::new();
    if let Some(st) = body.sticker {
        out.push_str(&format!("<p class=\"mono\">:{}:</p>", escape(&st.name)));
    } else if !body.text.is_empty() {
        out.push_str(&format!("<p>{}</p>", escape(&body.text)));
    }
    if let Some(p) = body.preview {
        let thumb = p
            .thumb_b64
            .as_deref()
            .filter(|b| {
                !b.is_empty()
                    && b.len() <= rhtn_ffi::shell::rich::MAX_THUMB_B64_BYTES
                    && b.bytes()
                        .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'+' | b'/' | b'='))
            })
            .map(|b| format!("<img src=\"data:image/webp;base64,{b}\" alt=\"\">"))
            .unwrap_or_default();
        out.push_str(&format!(
            "<div class=\"link-preview\"><b>{}</b><small>{}</small><small class=\"mono\">{}</small>{thumb}</div>",
            escape(&p.title),
            escape(&p.description),
            escape(&p.url),
        ));
    }
    if let Some(f) = body.file_offer {
        out.push_str(&format!(
            "<div class=\"file-card\"><b>📎 {}</b><small>{} · {}</small></div>",
            escape(&f.name),
            rhtn_ffi::shell::store::format_bytes(f.size),
            escape(&f.mime),
        ));
    }
    for link in rhtn_ffi::shell::rich::extract_resource_links(body.text) {
        let label = link
            .label
            .clone()
            .unwrap_or_else(|| format!("Resource {}", short(&link.resource)));
        out.push_str(&format!(
            "<div class=\"resource-card\"><b>{}</b><small class=\"mono\">{}</small>\
             <button type=\"button\" data-open=\"{}\" data-node=\"{}\" data-by=\"{}\" \
             data-name=\"{}\" data-path=\"{}\">Open resource</button></div>",
            escape(&label),
            escape(&link.path),
            escape(&link.resource),
            escape(&link.node),
            escape(by),
            escape(&label),
            escape(&link.path),
        ));
    }
    out
}

fn thread(snap: &Snapshot, peer: &str, messages: &[Message], more: bool) -> String {
    let by = snap.holder_of(peer);
    let c = snap.chosen_of(&by, peer);
    // **as a chat is laid out** [author, 2026-11-23]: this person's
    // bubbles to the right, grey and outlined in the full-chroma colour of the
    // identity they speak as; the other party's to the left, on a low-saturation
    // version of that party's muted contact colour
    let mine = snap
        .held
        .iter()
        .find(|h| h.by == by)
        .map_or("--rule", |h| token_in(&snap.palette, &h.colour));
    let theirs = contact_token_in(
        &snap.palette,
        person_colour_in(&snap.palette, c.colour.as_deref(), peer),
    );
    let mut out = format!(
        "<header class=\"bar pinned\"><button class=\"back\" data-act=\"back\" aria-label=\"Back\">‹\
         </button>{}<h1>{}</h1></header>\n",
        person_orb(snap, &by, peer),
        escape(&snap.name_of(peer))
    );
    out.push_str(&format!("<p class=\"sub mono\">{peer}</p>\n"));
    if c.blocked {
        out.push_str(
            "<p class=\"sub\">Blocked: what they send is dropped as it comes. Double-click their \
             orb to unblock.</p>\n",
        );
    }
    if more {
        out.push_str(&format!(
            "<p><button class=\"row\" data-earlier=\"{}\"><span>Earlier messages</span></button></p>\n",
            escape(peer)
        ));
    }
    out.push_str("<div id=\"messages\">\n");
    if messages.is_empty() {
        out.push_str("<p class=\"sub\">Nothing said yet.</p>\n");
    }
    let mut last_day: Option<i64> = None;
    for m in messages {
        if m.at > 0 {
            let day = m.at.div_euclid(86_400);
            if last_day != Some(day) {
                last_day = Some(day);
                out.push_str(&format!(
                    "<div class=\"date-sep\">{}</div>\n",
                    escape(&format_date_label(m.at, snap.now))
                ));
            }
        }
        let time_prefix = if m.at > 0 {
            format_time_hm(m.at)
        } else {
            String::new()
        };
        let state = match (m.delivery, &m.reason) {
            (Delivery::Sending, _) => {
                if time_prefix.is_empty() {
                    " <small>sending…</small>".to_string()
                } else {
                    format!(" <small>{time_prefix} · sending…</small>")
                }
            }
            (Delivery::Unsent, why) => {
                let prefix = if time_prefix.is_empty() {
                    String::new()
                } else {
                    format!("{time_prefix} · ")
                };
                format!(
                    " <small class=\"bad\">{prefix}not sent{}</small>",
                    why.as_ref()
                        .map(|w| format!(": {}", escape(w)))
                        .unwrap_or_default()
                )
            }
            (Delivery::Sent, _) if m.mine => {
                if time_prefix.is_empty() {
                    " <small>sent</small>".to_string()
                } else {
                    format!(" <small>{time_prefix} · sent</small>")
                }
            }
            (Delivery::Sent, _) => {
                if time_prefix.is_empty() {
                    String::new()
                } else {
                    format!(" <small>{time_prefix}</small>")
                }
            }
        };
        let style = if m.mine {
            format!("border-color: var({mine})")
        } else {
            format!("background: color-mix(in srgb, var({theirs}) {BUBBLE_SHARE}%, var(--ground))")
        };
        out.push_str(&format!(
            "<div class=\"said{}\" style=\"{style}\">{}{state}</div>\n",
            if m.mine { " mine" } else { "" },
            render_rich_body(&m.text, &by),
        ));
    }
    out.push_str("</div>");
    out
}

/// **A subnet's page**: `<patron>'s <subnet>` header leading to its options,
/// scrollable resource launchers, a centred 80% crown-gold divider, and the
/// board with its compact colour-carated `New thread` card (no "Board" heading).
fn subnet(snap: &Snapshot, id: &str, rows: &[ResourceRow], board: &BoardList) -> String {
    let s = snap.subnets.iter().find(|s| s.id == id);
    let title = match s {
        Some(row) => match (&row.patron_alias, row.crown) {
            (Some(patron), c) if c != Crown::Full => format!("{patron}'s {}", subnet_name(row)),
            _ => subnet_name(row),
        },
        None => short(id),
    };
    let owner_colour = s.map_or("--accent", |s| token_in(&snap.palette, &s.colour));
    let launch_html = launchers(rows, s.map_or("", |s| s.by.as_str()));
    let divider = if launch_html.is_empty() {
        String::new()
    } else {
        "<hr class=\"crown-divider\">\n".to_string()
    };
    format!(
        "{}{launch_html}{divider}{}",
        bar(&title, false, Some(&Place::SubnetOptions(id.to_string()))),
        board_list(snap, id, owner_colour, board)
    )
}

/// A reach as a post says it: `+2/-2`.
fn reach(up: u32, down: u32) -> String {
    format!("+{up}/-{down}")
}

/// How long ago `then` was, said shortly.
fn ago(now: u64, then: u64) -> String {
    match now.saturating_sub(then) {
        s if s < 90 => "just now".into(),
        s if s < 5400 => format!("{} min ago", s.div_ceil(60)),
        s if s < 129_600 => format!("{} h ago", s / 3600),
        s => format!("{} d ago", s / 86_400),
    }
}

/// **A subnet's board on its page** [author, 2026-12-03]: no `"Board"`
/// heading; compact launcher-styled `New thread` card with bold colour-coded
/// `>` carat; threads below sorted newest first.
fn board_list(snap: &Snapshot, subnet: &str, owner_colour: &str, board: &BoardList) -> String {
    let mut out = format!(
        "<a class=\"new-thread\" data-go=\"{}\"><span class=\"carat\" style=\"color: var({owner_colour})\">&gt;</span>\
         <span>New thread</span></a>\n",
        Place::BoardNew(subnet.to_string()).token()
    );
    if board.threads.is_empty() {
        out.push_str("<p class=\"sub\">Nothing posted yet that reaches you here.</p>\n");
        return out;
    }
    out.push_str("<div class=\"talks\">\n");
    for t in &board.threads {
        let by = t
            .began_by
            .map(|k| format!("started by {}, ", escape(&snap.name_of(&hex(&k)))))
            .unwrap_or_default();
        out.push_str(&format!(
            "<a class=\"talk\" data-go=\"{}\"><span class=\"lines\"><span><b>{}</b>{}</span>\
             <small>{by}{} post{}, {}</small></span></a>\n",
            Place::Board(subnet.to_string(), hex(&t.id)).token(),
            escape(
                t.title
                    .as_deref()
                    .unwrap_or("Thread started outside your reach")
            ),
            count(t.unread),
            t.posts,
            if t.posts == 1 { "" } else { "s" },
            ago(board.now, t.latest)
        ));
    }
    out.push_str("</div>");
    out
}

/// **One thread of the board, taking the window**: pinned russet header,
/// rich body decoding, folded reaction pills with toggleable quick-react
/// buttons, and posts styled in owning identity vs muted contact colours.
fn board_thread(
    snap: &Snapshot,
    subnet: &str,
    title: Option<&str>,
    posts: &[rhtn_model::BoardPost],
    now: u64,
) -> String {
    let s = snap.subnets.iter().find(|s| s.id == subnet);
    let mine = s.map_or("--rule", |s| token_in(&snap.palette, &s.colour));
    let by = s.map_or_else(|| hex(&snap.me), |s| s.by.clone());
    // First pass: fold reaction posts out of the visible bubble stream into per-target counts.
    let mut react_state: std::collections::BTreeMap<(String, String, String), bool> =
        std::collections::BTreeMap::new();
    let mut visible: Vec<&rhtn_model::BoardPost> = Vec::new();
    for p in posts {
        let decoded = rhtn_ffi::shell::rich::decode_rich_body(p.text.clone());
        if let Some(r) = decoded.react {
            react_state.insert((r.target, r.emoji, hex(&p.writer)), r.on);
        } else {
            visible.push(p);
        }
    }
    let mut out = format!(
        "<header class=\"bar pinned\"><button class=\"back\" data-act=\"back\" aria-label=\"Back\">‹\
         </button><h1>{}</h1></header>\n<p class=\"sub\">{}</p>\n<div id=\"messages\">\n",
        escape(title.unwrap_or("Thread started outside your reach")),
        escape(&s.map(subnet_name).unwrap_or_else(|| short(subnet)))
    );
    if visible.is_empty() {
        out.push_str("<p class=\"sub\">Nothing of this thread is held.</p>\n");
    }
    for p in visible {
        let writer = hex(&p.writer);
        let post_id = hex(&p.hash);
        let thread_id = hex(&p.thread);
        // the name this key holds for them, else the one the post carried
        let known = snap.name_of(&writer);
        let name = match &p.alias {
            Some(a) if known == short(&writer) => a.clone(),
            _ => known,
        };
        let style = if p.mine {
            format!("border-color: var({mine})")
        } else {
            let ct = contact_token_in(
                &snap.palette,
                person_colour_in(&snap.palette, None, &writer),
            );
            format!("background: color-mix(in srgb, var({ct}) {BUBBLE_SHARE}%, var(--ground))")
        };
        // Aggregate active reactions for this post
        let mut counts: std::collections::BTreeMap<String, (usize, bool)> =
            std::collections::BTreeMap::new();
        for ((target, emoji, who), on) in &react_state {
            if *on && *target == post_id {
                let entry = counts.entry(emoji.clone()).or_insert((0, false));
                entry.0 += 1;
                if *who == by {
                    entry.1 = true;
                }
            }
        }
        let mut pills = String::from("<div class=\"reactions\">");
        for (emoji, (cnt, mine_react)) in &counts {
            pills.push_str(&format!(
                "<button type=\"button\" class=\"react-pill{}\" data-subnet=\"{subnet}\" \
                 data-thread=\"{thread_id}\" data-react-target=\"{post_id}\" \
                 data-react-emoji=\"{}\" data-react-on=\"{}\">{} {cnt}</button>",
                if *mine_react { " mine" } else { "" },
                escape(emoji),
                if *mine_react { "0" } else { "1" },
                escape(emoji),
            ));
        }
        for quick in ["👍", "❤️", "😂"] {
            if !counts.contains_key(quick) {
                pills.push_str(&format!(
                    "<button type=\"button\" class=\"quick-react\" data-subnet=\"{subnet}\" \
                     data-thread=\"{thread_id}\" data-react-target=\"{post_id}\" \
                     data-react-emoji=\"{quick}\" data-react-on=\"1\" title=\"React {quick}\">{quick}</button>"
                ));
            }
        }
        pills.push_str("</div>");
        out.push_str(&format!(
            "<div class=\"said{}\" style=\"{style}\"><small><b>{}</b> · {} · {}</small>\
             {}{pills}</div>\n",
            if p.mine { " mine" } else { "" },
            escape(&name),
            reach(p.up, p.down),
            ago(now, p.written_at),
            render_rich_body(&p.text, &by),
        ));
    }
    out.push_str("</div>");
    out
}

/// A thread being begun: where, and what the window's box is for.
fn board_new(snap: &Snapshot, subnet: &str) -> String {
    let s = snap.subnets.iter().find(|s| s.id == subnet);
    format!(
        "<header class=\"bar pinned\"><button class=\"back\" data-act=\"back\" aria-label=\"Back\">‹\
         </button><h1>New thread</h1></header>\n<p class=\"sub\">On the board of {}. It reaches \
         the levels you set above you, with each one's direct subordinates, and the levels you \
         set below you.</p>",
        escape(&s.map(subnet_name).unwrap_or_else(|| short(subnet)))
    )
}

/// **A subnet's options**: pinned russet header, per-subnet alias, Authority
/// section (patronage date + Leave this subnet), Members & downline list,
/// operator node door, and root subnet renaming.
fn subnet_options(snap: &Snapshot, id: &str) -> String {
    let s = snap.subnets.iter().find(|s| s.id == id);
    let sub_label = s.map(subnet_name).unwrap_or_else(|| short(id));
    let mut out = bar(&sub_label, true, None);
    // 2D: Your alias in <subnet>
    let current_alias = s
        .and_then(|s| s.own_alias.as_deref())
        .or(snap.default_alias.as_deref())
        .unwrap_or("");
    out.push_str(&format!("<h2>Your alias in {}</h2>\n", escape(&sub_label)));
    match snap.device {
        Device::Restored => {
            out.push_str(&format!(
                "<div class=\"inline-form\">\
                 <input id=\"subnet-own-alias\" data-subnet=\"{id}\" value=\"{}\" \
                 placeholder=\"your alias in this subnet\" autocomplete=\"off\">\
                 <button id=\"save-subnet-alias\" type=\"button\">Save</button></div>\n",
                escape(current_alias),
            ));
        }
        Device::Paired { .. } => {
            out.push_str(&format!(
                "<p class=\"sub\">{} (update on your phone to publish a signed profile change)</p>\n",
                if current_alias.is_empty() {
                    "Not set".to_string()
                } else {
                    escape(current_alias)
                }
            ));
        }
    }
    // 2D: Authority section
    out.push_str("<h2>Authority</h2>\n");
    if let Some(row_s) = s.filter(|s| s.has_patron) {
        let patron = row_s.patron_alias.as_deref().unwrap_or("your patron");
        let since = row_s
            .adopted_at
            .filter(|t| *t > 0)
            .map(|t| format!(" since {}", format_adoption_date(t)))
            .unwrap_or_default();
        out.push_str(&format!(
            "<p>You are a client of <b>{}</b> in <b>{}</b>{since}.</p>\n",
            escape(patron),
            escape(&sub_label),
        ));
    }
    out.push_str(&row(
        "Leave this subnet — authority & cost of leaving",
        "review every patronage line this key holds and what ending one costs",
        "data-go=\"authority\"",
    ));
    // 2D: Members & downline
    out.push_str("<h2>Members &amp; downline</h2>\n");
    out.push_str(&format!(
        "<p>{}</p>\n",
        escape(
            &s.map(|s| s.rank.clone())
                .unwrap_or_else(|| "Your standing here has not been read yet.".into())
        )
    ));
    let mut members: Vec<&Person> = snap
        .people
        .iter()
        .filter(|p| p.subnet.as_deref() == Some(sub_label.as_str()))
        .collect();
    members.sort_by_key(|p| match p.offset {
        Some(o) if o < 0 => (0, o.abs()), // downline first
        Some(o) if o > 0 => (1, o),       // upline second
        _ => (2, 0),                      // horizon members
    });
    if !members.is_empty() {
        out.push_str("<div class=\"talks\">\n");
        for p in members {
            out.push_str(&card(snap, &p.by, &p.key, false));
        }
        out.push_str("</div>\n");
    }
    // **the instance it runs, administered here on a restored desktop**
    // [author, 2026-11-26]; a paired one derives no key for the machine
    if let Some(s) = s.filter(|s| s.operates) {
        out.push_str("<h2>Its node</h2>\n");
        out.push_str(&administer(snap, s));
    }
    if s.is_some_and(|s| s.crown == Crown::Full) {
        out.push_str(&match snap.device {
            Device::Restored => format!(
                "<h2>The subnet's name</h2>\n<p class=\"sub\">You are its root, so you can set \
                 its name by convention (this is not enforced).</p>\n\
                 <label>Name<input id=\"rename\" data-subnet=\"{id}\" value=\"{}\" \
                 autocomplete=\"off\"></label>\n<p><button id=\"name\">{}</button></p>",
                escape(s.and_then(|s| s.name.as_deref()).unwrap_or("")),
                if s.and_then(|s| s.name.as_ref()).is_some() {
                    "Rename the subnet"
                } else {
                    "Name the subnet"
                }
            ),
            Device::Paired { .. } => "<h2>The subnet's name</h2>\n<p class=\"sub\">You are its \
                 root, so you can set its name. Naming it is signed as the identity, and \
                 this desktop holds no key of the identity's: name it on the phone.</p>"
                .to_string(),
        });
    }
    out
}

/// **Administering the node one subnet's row says this key runs**: the
/// door on a restored desktop, and on a paired one where the door is.
fn administer(snap: &Snapshot, s: &SubnetRow) -> String {
    match snap.device {
        Device::Restored => format!(
            "<p class=\"sub\">You run this subnet's node. What it declares it can be asked — \
             installs, grants, upgrades — is drawn here and sent to its machine over \
             ssh.</p>\n<p><button data-administer=\"{}\">Administer the node</button></p>\n",
            escape(&s.by)
        ),
        Device::Paired { .. } => "<p class=\"sub\">You run this subnet's node. Administering it \
             takes the machine's key, which comes from the identity's seed, and this desktop was \
             paired and holds none: administer it on the phone.</p>\n"
            .to_string(),
    }
}

/// **The nodes this identity runs** [author, 2026-11-26]: one per subnet
/// where this key published the endpoint record, each with its door, and
/// launching another below them.
fn instances(snap: &Snapshot) -> String {
    let mut out = bar("Nodes you run", true, None);
    let running: Vec<&SubnetRow> = snap.subnets.iter().filter(|s| s.operates).collect();
    if running.is_empty() {
        out.push_str("<p class=\"sub\">You run no node in any subnet this desktop holds.</p>\n");
    }
    for s in running {
        out.push_str(&format!("<h2>{}</h2>\n", escape(&subnet_name(s))));
        out.push_str(&administer(snap, s));
    }
    out.push_str(&row(
        "Launch a node",
        "at a provider you choose, with a credential of your own",
        "data-act=\"launch\"",
    ));
    out
}

/// **Which identity is in focus** [author, 2026-11-23]: the phone's list,
/// the one in focus marked, and nothing else — no narrative, no door to
/// another, since a desktop is given its identities by pairing.
fn identities(snap: &Snapshot) -> String {
    let mut out = bar("Identity", true, None);
    for h in &snap.held {
        let name = h
            .name
            .clone()
            .unwrap_or_else(|| format!("{}…", short(&h.by)));
        out.push_str(&format!(
            "<button class=\"row\" data-focus=\"{}\"><span><i class=\"swatch\" \
             style=\"background: var({})\"></i>{}{}</span></button>\n",
            h.by,
            token(&h.colour),
            if h.by == hex(&snap.me) { "● " } else { "" },
            escape(&name)
        ));
    }
    out
}

/// What the options offer for a board's pool, in megabytes (superset of
/// desktop & mobile bounds: 10 MB, 25 MB, 50 MB, 100 MB, 200 MB, 1 GB).
pub const POOL_CHOICES: [u64; 6] = [10, 25, 50, 100, 200, 1024];

/// A pool's bound as the options show it: whole megabytes or gigabytes.
#[must_use]
pub fn pool_name(bytes: u64) -> String {
    let mb = bytes / (1024 * 1024);
    if mb >= 1024 && mb.is_multiple_of(1024) {
        format!("{} GB", mb / 1024)
    } else {
        format!("{mb} MB")
    }
}

/// **How much each subnet's board keeps here**, the person's to set
/// (`light-client-requirements.md` §4.5): lowered, the oldest posts go at
/// once.
fn pool(snap: &Snapshot) -> String {
    let mut out = bar("Board storage", true, None);
    out.push_str(
        "<p class=\"sub\">What each subnet's board keeps on this desktop. At the bound the \
         oldest posts go first, by their own dates.</p>\n",
    );
    for mb in POOL_CHOICES {
        let bytes = mb * 1024 * 1024;
        out.push_str(&format!(
            "<button class=\"row\" data-pool=\"{bytes}\"><span>{}{}</span></button>\n",
            if snap.pool == bytes { "● " } else { "" },
            pool_name(bytes)
        ));
    }
    out
}

/// **The colour of the identity in focus**, chosen from the active 24-hue
/// palette by name.
fn colour(snap: &Snapshot) -> String {
    let mut out = bar("Color", true, None);
    for (name, tok) in palette_for(&snap.palette) {
        out.push_str(&format!(
            "<button class=\"row\" data-colour=\"{name}\"><span><i class=\"swatch\" \
             style=\"background: var({tok})\"></i>{}{name}</span></button>\n",
            if snap.colour == *name { "● " } else { "" }
        ));
    }
    out
}

/// **Who this key is under, and what leaving costs** (`light-client-
/// requirements.md` §6; the phone's authority screen): every line held,
/// each chosen for the cost of ending it, which arrives below.
fn authority(lines: &[LineRow]) -> String {
    let mut out = bar("Authority", true, None);
    out.push_str(&format!(
        "<p class=\"sub\">{}</p>\n",
        escape(crate::authority::WHY)
    ));
    if lines.is_empty() {
        out.push_str(&format!("<p>{}</p>\n", escape(crate::authority::NONE)));
    }
    for l in lines {
        out.push_str(&format!(
            "<button class=\"row\" data-cost=\"{}\" data-by=\"{}\"><span class=\"mono\">{}</span></button>\n",
            hex(&l.line.patron),
            escape(&l.by),
            escape(&crate::authority::line(&l.line, l.alias.as_deref()))
        ));
    }
    out.push_str("<div id=\"cost\"></div>");
    out
}

/// **What ending one line costs, put where the authority screen keeps it**:
/// the words, and the act — two presses, since it cannot be undone — or,
/// on a desktop that signs nothing, where the act is done instead.
pub fn cost_script(
    device: &Device,
    by: &str,
    patron: &str,
    alias: Option<&str>,
    cost: Result<&rhtn_model::Cost, &str>,
    names: &std::collections::HashMap<String, String>,
) -> String {
    let html = match cost {
        Err(why) => format!(
            "<p class=\"bad\">No cost for {}: {}</p>",
            escape(&crate::authority::party(patron, alias)),
            escape(why)
        ),
        Ok(c) => format!(
            "<pre>{}</pre>{}",
            crate::authority::words(c, names),
            match device {
                Device::Restored => format!(
                    "<p><button data-leave=\"{patron}\" data-by=\"{by}\" data-again=\"{}\">{}</button></p>",
                    escape(&crate::authority::button(patron, alias, true)),
                    escape(&crate::authority::button(patron, alias, false))
                ),
                Device::Paired { .. } => format!(
                    "<p class=\"sub\">{}</p>",
                    escape(crate::authority::ON_THE_PHONE)
                ),
            }
        ),
    };
    format!(
        "(() => {{ const c = document.getElementById('cost'); if (c) c.innerHTML = {}; }})();",
        js(&html)
    )
}

/// **One card per resource**, which is what opens it: its icon, else its
/// mark, its name, and its count above its corner where something waits
/// [author, 2026-11-23].
fn launchers(rows: &[ResourceRow], by: &str) -> String {
    if rows.is_empty() {
        return String::new();
    }
    let mut out = String::from("<div class=\"cards-wrap\"><div class=\"cards\">\n");
    for r in rows {
        let face = match &r.icon {
            Some((format, bytes)) => format!(
                "<img src=\"data:{};base64,{}\" alt=\"\">",
                match format {
                    2 => "image/jpeg",
                    3 => "image/webp",
                    _ => "image/png",
                },
                base64(bytes)
            ),
            None => escape(&mark(Some(&r.instance), &r.resource)),
        };
        out.push_str(&format!(
            "<button class=\"card\" data-open=\"{}\" data-node=\"{}\" data-by=\"{by}\" data-name=\"{}\">\
             <span class=\"icon\">{face}</span><span class=\"name\">{}</span>{}</button>\n",
            escape(&r.resource),
            escape(&r.node),
            escape(&r.instance),
            escape(&r.instance),
            count(r.unseen),
        ));
    }
    out.push_str("</div></div>");
    out
}

/// A count as an orb or a card wears it: nothing at none.
fn count(n: u32) -> String {
    match n {
        0 => String::new(),
        n if n > 99 => "<sup>99+</sup>".into(),
        n => format!("<sup>{n}</sup>"),
    }
}

/// A count as a label says it.
fn said(n: u32) -> String {
    match n {
        0 => String::new(),
        1 => ", 1 unseen".into(),
        n => format!(", {n} unseen"),
    }
}

/// **User Options** (`Robot/ui-pass-spec.md` §2E): pinned russet header,
/// display name, global 24-hue palette radio buttons, inline 6×4 swatch grid,
/// backup status & export, colour-outlined Serving node and Nodes you run
/// status blocks, board storage, and desktop device details.
fn options(snap: &Snapshot) -> String {
    let who = snap.who();
    let me_hex = hex(&snap.me);
    let active_tok = token_in(&snap.palette, &snap.colour);
    let mut out = bar("User Options", true, None);

    // 1. Display name
    out.push_str("<div class=\"section-divider\">Display name</div>\n");
    let alias_val = snap.default_alias.as_deref().unwrap_or("");
    match snap.device {
        Device::Restored => {
            out.push_str(&format!(
                "<div class=\"inline-form\">\
                 <input id=\"default-alias\" value=\"{}\" placeholder=\"a name\" autocomplete=\"off\">\
                 <button id=\"save-alias\" type=\"button\">Save</button></div>\n",
                escape(alias_val),
            ));
        }
        Device::Paired { .. } => {
            out.push_str(&format!(
                "<p class=\"sub\">{}</p>\n",
                if alias_val.is_empty() {
                    "Not set".to_string()
                } else {
                    escape(alias_val)
                }
            ));
        }
    }

    // 2. Color palette (global, inline radio buttons)
    // AUTHOR COPY [author, 2026-12-03]
    out.push_str("<div class=\"section-divider\">Color palette</div>\n");
    out.push_str(&format!(
        "<p class=\"sub\">This color indicates subnets, chats, and actions which will be taken as \
         {} as opposed to any others you may be using on this device.</p>\n",
        escape(&who),
    ));
    out.push_str(&format!(
        "<div class=\"palette-radios\">\
         <label><input type=\"radio\" name=\"palette-mode\" value=\"standard\"{}> Standard</label>\
         <label><input type=\"radio\" name=\"palette-mode\" value=\"colourblind\"{}> Colorblind-friendly</label>\
         </div>\n",
        if snap.palette != "colourblind" {
            " checked"
        } else {
            ""
        },
        if snap.palette == "colourblind" {
            " checked"
        } else {
            ""
        },
    ));

    // 3. Color — inline 6x4 swatch grid + row link to Place::Colour
    out.push_str(&row("Color", &snap.colour, "data-go=\"colour\""));
    out.push_str("<div class=\"swatch-grid\">\n");
    for (name, tok) in palette_for(&snap.palette) {
        let active = if snap.colour == *name { " active" } else { "" };
        out.push_str(&format!(
            "<button type=\"button\" class=\"swatch-tile{active}\" data-colour=\"{name}\" \
             title=\"{name}\" aria-label=\"{name}\" style=\"background: var({tok})\"></button>\n"
        ));
    }
    out.push_str("</div>\n");

    // 4. Backup (restored desktops)
    if snap.device == Device::Restored {
        out.push_str("<div class=\"section-divider\">Backup</div>\n");
        let age_line = match snap.backup_at {
            None => "You have no prior backups".to_string(),
            Some(ts) => {
                let days = snap.now.saturating_sub(ts) / 86_400;
                format!(
                    "Your most recent backup was taken {days} {} ago",
                    if days == 1 { "day" } else { "days" }
                )
            }
        };
        out.push_str(&format!(
            "<p class=\"sub\">{age_line}</p>\n\
             <p><button type=\"button\" data-export-backup=\"1\">Make a backup</button></p>\n"
        ));
    }

    // 5. Serving node (colour-outlined status blocks, max 3 visible scrollable)
    out.push_str("<div class=\"section-divider\">Serving node</div>\n");
    let my_subnets: Vec<&SubnetRow> = snap.subnets.iter().filter(|s| s.by == me_hex).collect();
    if !my_subnets.is_empty() && my_subnets.iter().any(|s| !s.serving_status.is_empty()) {
        out.push_str("<div class=\"node-list\">\n");
        for s in &my_subnets {
            if !s.serving_status.is_empty() {
                out.push_str(&format!(
                    "<button class=\"node-block\" data-go=\"node\" \
                     style=\"border-color: var({active_tok})\">{}</button>\n",
                    escape(&s.serving_status)
                ));
            }
        }
        out.push_str("</div>\n");
    }
    out.push_str(&row("Serving node", &snap.connection, "data-go=\"node\""));

    // 6. Nodes you run as <who>
    out.push_str(&format!(
        "<div class=\"section-divider\">Nodes you run as {}</div>\n",
        escape(&who)
    ));
    if !snap.operated_nodes.is_empty() {
        out.push_str("<div class=\"node-list\">\n");
        for n in &snap.operated_nodes {
            out.push_str(&format!(
                "<button class=\"node-block\" data-administer=\"{}\" \
                 style=\"border-color: var({active_tok})\">{}</button>\n",
                escape(&n.by),
                escape(&n.status)
            ));
        }
        out.push_str("</div>\n");
    }
    out.push_str(&row(
        "Nodes you run",
        &match snap.subnets.iter().filter(|s| s.operates).count() {
            0 => "none yet; launch one at a provider".to_string(),
            1 => "one, administered from here".to_string(),
            n => format!("{n}, administered from here"),
        },
        "data-go=\"instances\"",
    ));
    out.push_str(&row(
        "Enroll an existing unattached node or launch a fresh node at a provider",
        "configure a cloud provider token, generate a self-hosted setup script, or manage your nodes",
        "data-act=\"launch\"",
    ));

    // 7. Board storage
    out.push_str(&row(
        "Board storage",
        &format!(
            "{} on this desktop for each subnet's board, oldest posts out first",
            pool_name(snap.pool)
        ),
        "data-go=\"pool\"",
    ));

    // 8. This desktop & pairing/archive import
    let (said, dataset) = match &snap.device {
        Device::Paired { days, dataset } => (
            format!(
                "Paired from the phone: this desktop presents its own key under a run of \
                 {days} days the phone signed. It reads everything and signs nothing but a board post."
            ),
            match dataset {
                Some(true) => {
                    "<p class=\"sub\">Everything the phone holds of the identity came across.</p>"
                }
                Some(false) => {
                    "<p class=\"sub\">Nothing else was handed over; pair again to bring it across.</p>"
                }
                None => "",
            },
        ),
        Device::Restored => (
            "Restored from the phrase: this desktop holds the identity and can sign as it. \
             It knows only the nodes you introduce it to."
                .to_string(),
            "",
        ),
    };
    out.push_str(&format!(
        "<div class=\"section-divider\">This desktop</div>\n\
         <p class=\"sub\">{}</p>\n{dataset}\n<p class=\"sub mono\">{me_hex}</p>\n{}",
        escape(&said),
        if snap.device == Device::Restored {
            BACKUP.to_string()
        } else {
            row(
                "Pair again with the phone",
                "a new run at the next start, everything this desktop holds kept",
                "data-pair-again=\"1\"",
            )
        }
    ));
    out
}

/// **The serving node**, as the phone's attach screen has it: where this
/// desktop is connected, and a node already running to connect to.
fn node(snap: &Snapshot) -> String {
    format!(
        "{}<p class=\"mono\">{}</p>\n\
         <h2>Connect to a node already running</h2>\n\
         <p class=\"sub\">Its key and the address it answers at. A node you launched \
         answers to your own key, which is filled in.</p>\n\
         <label>Node key<input id=\"node\" class=\"mono\" value=\"{}\" \
         autocomplete=\"off\" spellcheck=\"false\"></label>\n\
         <label>Address<input id=\"address\" class=\"mono\" \
         placeholder=\"203.0.113.7:7431\" autocomplete=\"off\" spellcheck=\"false\"></label>\n\
         <p><button id=\"connect\">Connect</button></p>",
        bar("Serving node", true, None),
        escape(&snap.connection),
        hex(&snap.me),
    )
}

/// **The archive from a backup file**, the one way to it on a desktop
/// restored from the phrase: the archive never crosses the network
/// (design §23.3), and a restore brings back the key without it
/// (`light-client-requirements.md` §2).  The file is opened under the
/// identity, so only a backup of this one takes.
const BACKUP: &str = "<h2>Bring the archive from a backup</h2>\n\
     <p class=\"sub\">Restoring from the phrase brought back the key and not the archive: \
     your contacts and records come from a backup or not at all, and never over the \
     network. Write one on the phone, bring the file here, and open it.</p>\n\
     <label>Backup file<input id=\"backup\" type=\"file\" accept=\".rhtn\"></label>\n\
     <p><button id=\"import\">Open the backup</button></p>";

fn subnet_name(s: &SubnetRow) -> String {
    s.name
        .clone()
        .unwrap_or_else(|| format!("subnet {}", short(&s.id)))
}

fn short(h: &str) -> String {
    h.chars().take(16).collect()
}

fn js(s: &str) -> String {
    serde_json::Value::String(s.to_string()).to_string()
}

/// Standard base64 with padding, for an icon carried in a `data:` URL.
fn base64(b: &[u8]) -> String {
    const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(b.len().div_ceil(3) * 4);
    for c in b.chunks(3) {
        let n = (u32::from(c[0]) << 16)
            | (u32::from(*c.get(1).unwrap_or(&0)) << 8)
            | u32::from(*c.get(2).unwrap_or(&0));
        for i in 0..4 {
            out.push(if i <= c.len() {
                A[(n >> (18 - 6 * i)) as usize & 63] as char
            } else {
                '='
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snap() -> Snapshot {
        Snapshot {
            me: vec![0xab; 32],
            name: Some("Ann <A>".into()),
            device: Device::Restored,
            colour: "Teal".into(),
            palette: "standard".into(),
            default_alias: Some("Ann <A>".into()),
            backup_at: None,
            now: 1_700_000_000,
            feed: Vec::new(),
            operated_nodes: Vec::new(),
            pool: rhtn_ffi::native::POOL_BYTES as u64,
            held: vec![Holder {
                by: "ab".repeat(32),
                name: Some("Ann <A>".into()),
                colour: "Teal".into(),
            }],
            connection: "Connected to 1111111111111111…".into(),
            subnets: vec![SubnetRow {
                id: "22".repeat(32),
                name: Some("Mirror <Manse>".into()),
                rank: "Its operator.".into(),
                crown: Crown::Gold,
                node: "55".repeat(32),
                unseen: 3,
                by: "ab".repeat(32),
                colour: "Teal".into(),
                operates: false,
                patron_alias: None,
                has_patron: false,
                adopted_at: None,
                own_alias: None,
                serving_status: String::new(),
            }],
            people: vec![
                Person {
                    key: "33".repeat(32),
                    alias: Some("Carol".into()),
                    how: "met".into(),
                    by: "ab".repeat(32),
                    ..Default::default()
                },
                Person {
                    key: "44".repeat(32),
                    alias: None,
                    how: "introduced".into(),
                    by: "ab".repeat(32),
                    ..Default::default()
                },
            ],
            threads: vec![Entry {
                peer: "33".repeat(32),
                name: "33".repeat(32),
                direct: true,
                by: "ab".repeat(32),
            }],
            chosen: Default::default(),
            last: Default::default(),
        }
    }

    #[test]
    fn a_place_reads_back_from_its_name_and_nothing_else_is_one() {
        for p in [
            Place::Home,
            Place::Direct,
            Place::Options,
            Place::Node,
            Place::Thread("ab".repeat(32)),
            Place::Subnet("cd".repeat(32)),
            Place::SubnetOptions("ef".repeat(32)),
        ] {
            assert_eq!(Place::parse(&p.token()), Some(p));
        }
        assert_eq!(
            Place::parse(&format!("thread:{}", "AB".repeat(32))),
            Some(Place::Thread("ab".repeat(32)))
        );
        for bad in [
            "",
            "meet",
            "resources",
            "thread:ab",
            "subnet:",
            "erase:00",
            "thread:../../x",
        ] {
            assert_eq!(Place::parse(bad), None, "{bad}");
        }
    }

    // **the phone's navigation** [author, 2026-11-23]
    #[test]
    fn the_chrome_and_back_are_the_phones() {
        let id = "22".repeat(32);
        for p in [Place::Home, Place::Direct, Place::Subnet(id.clone())] {
            assert!(p.chrome(), "{p:?}");
        }
        for p in [
            Place::Options,
            Place::Node,
            Place::SubnetOptions(id.clone()),
            Place::Thread(id.clone()),
        ] {
            assert!(!p.chrome(), "{p:?}");
        }
        let mut h = History::default();
        h.go(Place::Subnet(id.clone()));
        h.go(Place::SubnetOptions(id.clone()));
        assert_eq!(h.back(), &Place::Subnet(id.clone()));
        assert_eq!(h.back(), &Place::Home);
        // nothing behind: back is where the place is reached from
        h.go(Place::Home);
        let mut fresh = History {
            here: Place::Node,
            before: vec![],
        };
        assert_eq!(fresh.back(), &Place::Options);
        // home empties it, and a place held is cut back to
        h.go(Place::Options);
        h.go(Place::Node);
        h.go(Place::Options);
        assert_eq!(h.back(), &Place::Home);
        h.go(Place::Direct);
        h.go(Place::Home);
        assert_eq!(h.back(), &Place::Home);
        h.go(Place::Direct);
        h.go(Place::Direct);
        assert_eq!(h.back(), &Place::Home, "a redraw is not a visit");
        for i in 0..(History::DEPTH + 5) {
            h.go(Place::Thread(format!("{i:064}")));
        }
        assert_eq!(h.before.len(), History::DEPTH);
    }

    #[test]
    fn the_rail_is_orbs_only_and_the_foot_carries_the_options_and_home() {
        let s = snap();
        let id = "22".repeat(32);
        let r = rail(&s, &Place::Subnet(id.clone()));
        // **orbs only, as narrow as one** [author, 2026-11-23]
        assert!(r.contains(&format!("class=\"orb here\" data-go=\"subnet:{id}\"")));
        assert!(
            r.contains("style=\"background: var(--identity-teal)\">M&lt;</span>"),
            "the mark, not the name"
        );
        assert!(r.contains("aria-label=\"Mirror &lt;Manse&gt;, you run a node here, 3 unseen\""));
        assert!(r.contains("<sup>3</sup>") && r.contains("var(--rail-gold)"));
        assert!(!r.contains("<polygon"), "a circlet has no points");
        assert!(r.contains("data-go=\"direct\"") && r.contains(">Msg.<") && !r.contains("meet"));
        assert!(!r.contains("options") && !r.contains("Options"));
        assert!(
            rail(&s, &Place::Thread("33".repeat(32)))
                .contains("class=\"orb dm here\" data-go=\"direct\"")
        );
        let f = foot(&s);
        assert!(f.contains("data-go=\"options\"") && f.contains(">A&lt;</a>"));
        assert!(f.contains("data-go=\"home\" style=\"background: var(--identity-teal)\"><b>Ann &lt;A&gt;</b><small>home</small>"));
        let unnamed = Snapshot {
            name: None,
            ..s.clone()
        };
        assert!(foot(&unnamed).contains(&format!(
            "<b class=\"mono\">{}…</b>",
            short(&"ab".repeat(32))
        )));
        assert!(foot(&unnamed).contains(">abab</a>"));
        assert_eq!(band(Crown::None, true), "");
        assert_eq!(band(Crown::Full, true).matches("<polygon").count(), 3);
        assert!(!band(Crown::Full, false).contains("<polygon"));
        assert_eq!(Crown::of(true, true, 3), Crown::Full);
        assert_eq!(Crown::of(false, true, 3), Crown::Gold);
        assert_eq!(Crown::of(false, false, 1), Crown::Silver);
        assert_eq!(Crown::of(false, false, 0), Crown::None);
        assert_eq!(mark(Some("Mirror's Manse"), "x"), "MM");
        assert_eq!(mark(Some("testapp"), "x"), "Te");
        assert_eq!(mark(Some(" "), "abcdef"), "abcd");
        assert_eq!(mark(None, "abcdef"), "abcd");
    }

    #[test]
    fn a_place_with_no_chrome_carries_its_own_way_back() {
        let s = snap();
        let o = page(&s, &Place::Options, &Body::Plain);
        assert!(!o.contains("id=\"rail\"") && !o.contains("id=\"foot\""));
        assert!(o.contains("data-act=\"back\""));
        let h = page(&s, &Place::Home, &Body::Plain);
        assert!(h.contains("id=\"rail\"") && h.contains("id=\"foot\""));
        assert!(!h.contains("data-act=\"back\""));
        let r = refresh(&s, &Place::Options, &Body::Plain);
        assert!(
            r.contains("put('rail'") && r.contains("if (e)"),
            "a rail that is not there is left"
        );
    }

    #[test]
    fn direct_messages_name_conversations_first_then_the_people_not_yet_spoken_to() {
        let d = direct(&snap());
        let carol = d.find("Carol").unwrap();
        let people = d.find("<h2>People</h2>").unwrap();
        assert!(carol < people, "the thread's party is under conversations");
        assert!(d.contains("4444444444444444") && d.matches("<b>Carol</b>").count() == 1);
    }

    #[test]
    fn a_conversation_is_a_card_naming_where_they_stand_and_what_waits() {
        let mut s = snap();
        let (me, carol) = ("ab".repeat(32), "33".repeat(32));
        s.people[0].subnet = Some("Mirror".into());
        s.people[0].offset = Some(1);
        s.people[0].in_line = true;
        s.chosen.insert(
            (me.clone(), carol.clone()),
            Chosen {
                unread: 4,
                ..Default::default()
            },
        );
        // **the last line said, then what was muted**, as the phone's card
        s.last
            .insert((me.clone(), carol.clone()), (false, "see <you>".into()));
        assert!(direct(&s).contains("<span><small>see &lt;you&gt;</small></span>"));
        s.last
            .insert((me.clone(), carol.clone()), (true, "on my way".into()));
        s.chosen
            .get_mut(&(me.clone(), carol.clone()))
            .unwrap()
            .muted = true;
        assert!(direct(&s).contains("<small>me: on my way · muted</small>"));
        s.last.remove(&(me.clone(), carol.clone()));
        assert!(direct(&s).contains("<small>no messages · muted</small>"));
        s.chosen
            .get_mut(&(me.clone(), carol.clone()))
            .unwrap()
            .muted = false;
        let d = direct(&s);
        assert!(d.contains("<b>Carol</b> <span class=\"place\">Mirror <b>+1</b></span>"));
        assert!(d.contains("<sup>4</sup>") && d.contains(&format!("data-person=\"{carol}\"")));
        assert!(rail(&s, &Place::Direct).contains("Direct messages, 4 unseen"));
        // **muted counts on its card alone**, and a branch beside this
        // key's line is not in bold
        s.people[0].in_line = false;
        s.chosen
            .get_mut(&(me.clone(), carol.clone()))
            .unwrap()
            .muted = true;
        let d = direct(&s);
        assert!(d.contains("Mirror +1</span>") && d.contains("<sup class=\"muted\">4</sup>"));
        assert_eq!(s.direct_unseen(), 0);
        let o = person(&s, &carol);
        assert!(o.contains("Unmute") && o.contains("Mute notifications") && o.contains("Block"));
        assert!(o.contains(&format!("Default ({})", person_colour(None, &carol))));
    }

    // functional: PAY-023
    #[test]
    fn bubbles_wear_the_speaker_s_identity_and_the_party_s_tint_and_a_block_ends_the_box() {
        let mut s = snap();
        let (me, carol) = ("ab".repeat(32), "33".repeat(32));
        s.chosen.insert(
            (me.clone(), carol.clone()),
            Chosen {
                colour: Some("Pink".into()),
                ..Default::default()
            },
        );
        let said = |mine| Message {
            id: 0,
            mine,
            who: String::new(),
            text: "hi".into(),
            delivery: Delivery::Sent,
            reason: None,
            at: 0,
        };
        let p = page(
            &s,
            &Place::Thread(carol.clone()),
            &Body::Thread(vec![said(false), said(true)], false),
        );
        assert!(p.contains("color-mix(in srgb, var(--contact-pink) 28%, var(--ground))"));
        assert!(p.contains("class=\"said mine\" style=\"border-color: var(--identity-teal)\""));
        assert!(p.contains("id=\"compose\""));
        // **a sender that could not be attributed is not answered**
        // [author, 2026-11-20], and the thread says why
        s.chosen
            .get_mut(&(me.clone(), carol.clone()))
            .unwrap()
            .unverified = true;
        let p = page(
            &s,
            &Place::Thread(carol.clone()),
            &Body::Thread(vec![], false),
        );
        assert!(!p.contains("id=\"compose\"") && p.contains("Unverified: this sender"));
        s.chosen
            .get_mut(&(me.clone(), carol.clone()))
            .unwrap()
            .unverified = false;
        s.chosen.get_mut(&(me, carol.clone())).unwrap().blocked = true;
        let p = page(&s, &Place::Thread(carol), &Body::Thread(vec![], false));
        assert!(!p.contains("id=\"compose\"") && p.contains("Blocked:"));
    }

    #[test]
    fn a_thread_escapes_what_was_said_and_says_what_was_not_sent() {
        let s = snap();
        let peer = "33".repeat(32);
        let messages = vec![
            Message {
                id: 0,
                mine: false,
                who: "Carol".into(),
                text: "<script>x</script>".into(),
                delivery: Delivery::Sent,
                reason: None,
                at: 1_700_000_000,
            },
            Message {
                id: 40,
                mine: true,
                who: "me".into(),
                text: "hi".into(),
                delivery: Delivery::Unsent,
                reason: Some("no session".into()),
                at: 1_700_000_060,
            },
        ];
        let p = page(
            &s,
            &Place::Thread(peer.clone()),
            &Body::Thread(messages, true),
        );
        assert!(p.contains("&lt;script&gt;x") && !p.contains("<script>x"));
        assert!(p.contains("not sent: no session") && p.contains("class=\"said mine\""));
        assert!(
            p.contains(&format!("data-peer=\"{peer}\"")) && p.contains("Say something to Carol")
        );
        assert!(
            p.contains(&format!(
                "data-earlier=\"{peer}\"><span>Earlier messages</span>"
            )) && p.contains("data-act=\"back\"")
        );
        let r = refresh(&s, &Place::Thread(peer), &Body::Thread(vec![], false));
        assert!(r.contains("put('main'") && !r.contains("compose"));
    }

    #[test]
    fn a_subnet_launches_what_its_node_offers_each_card_wearing_its_icon() {
        let s = snap();
        let id = "22".repeat(32);
        let rows = vec![
            ResourceRow {
                instance: "Shared drive".into(),
                node: "55".repeat(32),
                resource: "66".repeat(32),
                unseen: 0,
                icon: None,
            },
            ResourceRow {
                instance: "Notices".into(),
                node: "55".repeat(32),
                resource: "77".repeat(32),
                unseen: 2,
                icon: Some((1, b"\x89PNG".to_vec())),
            },
        ];
        let p = page(
            &s,
            &Place::Subnet(id.clone()),
            &Body::Launchers(rows, BoardList::default()),
        );
        // **a card each, which is what opens it** [author, 2026-11-23], and
        // **badged with the resource's icon**, as its node hands it
        assert!(p.contains(&format!(
            "<button class=\"card\" data-open=\"{}\" data-node=\"{}\" data-by=\"{}\" data-name=\"Notices\">\
             <span class=\"icon\"><img src=\"data:image/png;base64,iVBORw==\" alt=\"\"></span>\
             <span class=\"name\">Notices</span><sup>2</sup></button>",
            "77".repeat(32),
            "55".repeat(32),
            "ab".repeat(32)
        )));
        assert!(
            p.contains(
                "<span class=\"icon\">SD</span><span class=\"name\">Shared drive</span></button>"
            ),
            "its mark where it served none, and no count where nothing waits"
        );
        // the name leads to the subnet's options, which say the rank
        assert!(p.contains(&format!(
            "<a data-go=\"subnet-options:{id}\">Mirror &lt;Manse&gt;"
        )));
        assert!(!p.contains("Its operator."));
        assert!(page(&s, &Place::SubnetOptions(id), &Body::Plain).contains("Its operator."));
        // and the words of the abstraction it replaced are nowhere
        for gone in ["catalog", "Catalog", "Resources", "sweep", "Sweep"] {
            assert!(!p.contains(gone), "{gone} on the page");
        }
    }

    #[test]
    fn the_options_lead_to_the_serving_node_and_the_archive_where_it_is_owed() {
        let s = snap();
        let o = page(&s, &Place::Options, &Body::Plain);
        assert!(o.contains("data-go=\"node\"><span>Serving node</span><small>Connected to 1111"));
        assert!(o.contains("data-go=\"instances\"") && o.contains(&"ab".repeat(32)));
        // **the nodes this key runs, then launching another** [author,
        // 2026-11-26]: where an operator looks for them
        assert!(o.contains("none yet; launch one at a provider"));
        let running = Snapshot {
            subnets: vec![SubnetRow {
                operates: true,
                ..s.subnets[0].clone()
            }],
            ..s.clone()
        };
        assert!(
            page(&running, &Place::Options, &Body::Plain).contains("one, administered from here")
        );
        let i = page(&running, &Place::Instances, &Body::Plain);
        assert!(
            i.contains("data-administer=") && i.contains("data-act=\"launch\""),
            "{i}"
        );
        let none = page(&s, &Place::Instances, &Body::Plain);
        assert!(!none.contains("data-administer=") && none.contains("data-act=\"launch\""));
        assert_eq!(Place::parse("instances"), Some(Place::Instances));
        assert!(o.contains("Restored from the phrase"));
        assert!(
            !o.contains("id=\"connect\""),
            "the form is the serving node's"
        );
        let n = page(&s, &Place::Node, &Body::Plain);
        assert!(
            n.contains("id=\"connect\"") && n.contains(&format!("value=\"{}\"", "ab".repeat(32)))
        );
        let h = page(&s, &Place::Home, &Body::Plain);
        assert!(!h.contains("id=\"import\""), "the archive is in");
        assert!(
            o.contains("id=\"import\""),
            "a restored desktop can always open one"
        );
        let bare = Snapshot {
            subnets: vec![],
            ..s.clone()
        };
        assert!(page(&bare, &Place::Home, &Body::Plain).contains("not the archive"));
        let paired = Snapshot {
            device: Device::Paired {
                days: 90,
                dataset: Some(true),
            },
            ..bare
        };
        assert!(!page(&paired, &Place::Home, &Body::Plain).contains("id=\"import\""));
        let po = page(&paired, &Place::Options, &Body::Plain);
        assert!(
            !po.contains("id=\"import\"") && po.contains("90 days") && po.contains("came across")
        );
        // **a paired desktop is offered pairing again**, a restored one
        // nothing of it
        assert!(po.contains("data-pair-again") && !o.contains("data-pair-again"));
    }

    // **the authority screen and the subnet's name carry over** [author,
    // 2026-11-23], and a paired desktop leaves the signed acts to the phone
    #[test]
    fn a_subnets_options_lead_to_authority_and_its_root_names_it_where_this_desktop_signs() {
        let s = snap();
        let id = "22".repeat(32);
        let root = Snapshot {
            subnets: vec![SubnetRow {
                crown: Crown::Full,
                ..s.subnets[0].clone()
            }],
            ..s.clone()
        };
        let o = page(&root, &Place::SubnetOptions(id.clone()), &Body::Plain);
        assert!(o.contains("data-go=\"authority\"") && o.contains("Its operator."));
        assert!(o.contains(&format!(
            "id=\"rename\" data-subnet=\"{id}\" value=\"Mirror &lt;Manse&gt;\""
        )));
        assert!(o.contains(">Rename the subnet<"));
        let paired = Snapshot {
            device: Device::Paired {
                days: 90,
                dataset: None,
            },
            ..root.clone()
        };
        let po = page(&paired, &Place::SubnetOptions(id.clone()), &Body::Plain);
        assert!(!po.contains("id=\"rename\"") && po.contains("name it on the phone"));
        // **the node it runs**, administered on a restored desktop alone
        // [author, 2026-11-26]
        assert!(
            !o.contains("data-administer"),
            "only where this key runs one"
        );
        let running = |snap: &Snapshot| Snapshot {
            subnets: vec![SubnetRow {
                operates: true,
                ..snap.subnets[0].clone()
            }],
            ..snap.clone()
        };
        let ro = page(
            &running(&root),
            &Place::SubnetOptions(id.clone()),
            &Body::Plain,
        );
        assert!(
            ro.contains(&format!("data-administer=\"{}\"", root.subnets[0].by)),
            "{ro}"
        );
        let rpo = page(
            &running(&paired),
            &Place::SubnetOptions(id.clone()),
            &Body::Plain,
        );
        assert!(!rpo.contains("data-administer") && rpo.contains("administer it on the phone"));
        // not the root: no name to set at all
        assert!(!page(&s, &Place::SubnetOptions(id), &Body::Plain).contains("The subnet's name"));

        let line = rhtn_model::Line {
            patron: [0x33; 32],
            series: 2,
            anchor: [0; 32],
            nibbles: 0,
            adopted_at: 0,
        };
        let a = page(
            &s,
            &Place::Authority,
            &Body::Authority(vec![LineRow {
                line,
                alias: Some("Carol".into()),
                by: "ab".repeat(32),
            }]),
        );
        assert!(a.contains(&format!("data-cost=\"{}\"", "33".repeat(32))));
        assert!(a.contains("Carol, 333333333333…   series 2") && a.contains("id=\"cost\""));
        assert!(page(&s, &Place::Authority, &Body::Authority(vec![])).contains("under no patron"));

        let cost = rhtn_model::Cost {
            losing: vec![],
            keeping: 2,
            leaving: vec![],
            limits: vec![rhtn_model::Limit::PredicateNotHeld],
        };
        let names = std::collections::HashMap::new();
        let who = "33".repeat(32);
        let restored = cost_script(
            &Device::Restored,
            &"ab".repeat(32),
            &who,
            Some("Carol"),
            Ok(&cost),
            &names,
        );
        assert!(restored.contains("Nothing this device can see goes with it."));
        assert!(restored.contains("2 resources stay within reach."));
        assert!(
            restored.contains(&format!("data-leave=\\\"{who}\\\"")),
            "{restored}"
        );
        assert!(
            restored.contains("Press again to leave Carol") && restored.contains(">Leave Carol<")
        );
        let on_phone = cost_script(
            &paired.device,
            &"ab".repeat(32),
            &who,
            Some("Carol"),
            Ok(&cost),
            &names,
        );
        assert!(!on_phone.contains("data-leave") && on_phone.contains("leave on the phone"));
        let refused = cost_script(
            &Device::Restored,
            &"ab".repeat(32),
            &who,
            None,
            Err("no such line"),
            &names,
        );
        assert!(refused.contains("No cost for 333333333333…: no such line"));
    }

    #[test]
    fn the_identitys_colour_is_chosen_from_the_palette_and_worn_by_its_orbs_and_foot() {
        let s = snap();
        let c = page(&s, &Place::Colour, &Body::Plain);
        assert_eq!(c.matches("data-colour=").count(), PALETTE.len());
        assert!(c.contains("● Teal") && !c.contains("● Red"));
        assert!(
            rail(&s, &Place::Home)
                .contains("class=\"disc\" style=\"background: var(--identity-teal)\"")
        );
        assert!(foot(&s).matches("background: var(--identity-teal)").count() == 2);
        assert!(
            page(&s, &Place::Options, &Body::Plain)
                .contains("data-go=\"colour\"><span>Color</span><small>Teal</small>")
        );
        assert_eq!(token("Nonesuch"), "--rail-orb");
        assert_eq!(Place::parse("colour"), Some(Place::Colour));
        assert_eq!(Place::parse("authority"), Some(Place::Authority));
    }

    /// **How much each subnet's board keeps here is the person's**
    /// (`light-client-requirements.md` §4.5), chosen on the options from
    /// the bounds offered, the one in force marked.
    // functional: BRD-013
    #[test]
    fn the_board_pool_is_chosen_from_the_bounds_offered_the_one_in_force_marked() {
        let s = snap();
        let p = page(&s, &Place::Pool, &Body::Plain);
        assert_eq!(p.matches("data-pool=").count(), POOL_CHOICES.len());
        assert!(
            p.contains("data-pool=\"52428800\"><span>● 50 MB</span>"),
            "{p}"
        );
        assert!(!p.contains("● 10 MB"));
        assert!(
            page(&s, &Place::Options, &Body::Plain).contains(
                "data-go=\"pool\"><span>Board storage</span><small>50 MB on this desktop"
            )
        );
        assert_eq!(Place::parse("pool"), Some(Place::Pool));
        assert_eq!(Place::Pool.parent(), Place::Options);
    }

    // **every identity the desktop holds, and which acts** [author,
    // 2026-11-23]: the picker marks the one in focus, a thread is marked
    // with the colour of the identity it is held as once there are two, and
    // a subnet's orb wears its holder's colour
    #[test]
    fn the_identities_held_are_listed_and_each_row_wears_its_holders_colour() {
        let mut s = snap();
        let one = page(&s, &Place::Direct, &Body::Plain);
        assert!(
            !one.contains("class=\"swatch\""),
            "one identity marks nothing"
        );
        s.held.push(Holder {
            by: "cd".repeat(32),
            name: None,
            colour: "Pink".into(),
        });
        s.threads.push(Entry {
            peer: "44".repeat(32),
            name: "44".repeat(32),
            direct: true,
            by: "cd".repeat(32),
        });
        s.subnets[0].colour = "Pink".into();
        let d = page(&s, &Place::Direct, &Body::Plain);
        assert!(d.contains("var(--identity-teal)") && d.contains("var(--identity-pink)"));
        let i = page(&s, &Place::Identities, &Body::Plain);
        assert!(i.contains(&format!("data-focus=\"{}\"", "ab".repeat(32))));
        assert!(
            i.contains("● Ann &lt;A&gt;") && i.contains(&format!("{}…", short(&"cd".repeat(32))))
        );
        assert!(
            !i.contains("New"),
            "no door to another: a desktop's are paired"
        );
        assert!(rail(&s, &Place::Home).contains("var(--identity-pink)\">M&lt;"));
        assert!(
            foot(&s).contains("var(--identity-teal)"),
            "the foot is the focus's"
        );
        assert_eq!(Place::parse("identities"), Some(Place::Identities));
    }

    #[test]
    fn base64_is_the_standard_alphabet_padded() {
        for (i, o) in [
            (&b""[..], ""),
            (b"f", "Zg=="),
            (b"fo", "Zm8="),
            (b"foo", "Zm9v"),
            (b"foob", "Zm9vYg=="),
            (b"\xff\xfe\xfd", "//79"),
        ] {
            assert_eq!(base64(i), o);
        }
    }

    fn a_post(mine: bool, alias: Option<&str>, text: &str, at: u64) -> rhtn_model::BoardPost {
        rhtn_model::BoardPost {
            hash: [1; 32],
            thread: [0x44; 32],
            writer: if mine { [0xab; 32] } else { [0x66; 32] },
            alias: alias.map(String::from),
            mine,
            text: text.into(),
            written_at: at,
            up: 2,
            down: 3,
            read: true,
        }
    }

    // functional: UX-035
    #[test]
    fn a_subnets_page_lists_its_board_beside_its_launchers() {
        let s = snap();
        let id = "22".repeat(32);
        // nothing held yet: compact New thread card (no "Board" heading), and that it is empty
        let empty = page(
            &s,
            &Place::Subnet(id.clone()),
            &Body::Launchers(Vec::new(), BoardList::default()),
        );
        assert!(!empty.contains("<h2>Board</h2>"));
        assert!(
            empty.contains("class=\"new-thread\"")
                && empty.contains(&format!("data-go=\"board-new:{id}\""))
        );
        assert!(empty.contains("Nothing posted yet"));
        // a thread heads the list by its title, wearing what is unread and
        // leading to itself
        let board = BoardList {
            threads: vec![
                rhtn_model::BoardThread {
                    id: [0x44; 32],
                    title: Some("Meeting <notes>".into()),
                    began_by: Some([0x66; 32]),
                    posts: 3,
                    unread: 2,
                    latest: 1_000,
                },
                rhtn_model::BoardThread {
                    id: [0x45; 32],
                    title: None,
                    began_by: None,
                    posts: 1,
                    unread: 0,
                    latest: 400,
                },
            ],
            now: 1_000 + 7_200,
        };
        let p = page(
            &s,
            &Place::Subnet(id.clone()),
            &Body::Launchers(Vec::new(), board),
        );
        let thread = format!("board:{id}:{}", "44".repeat(32));
        assert!(p.contains(&format!("data-go=\"{thread}\"")));
        assert!(
            p.contains("<b>Meeting &lt;notes&gt;</b><sup>2</sup>"),
            "escaped, and counted"
        );
        assert!(p.contains("3 posts, 2 h ago") && p.contains("1 post, "));
        assert!(p.contains("Thread started outside your reach"));
        // the places read back as they are named, and a thread takes the
        // window while the subnet's page keeps the rail
        for place in [
            Place::Board(id.clone(), "44".repeat(32)),
            Place::BoardNew(id.clone()),
        ] {
            assert_eq!(Place::parse(&place.token()), Some(place.clone()));
            assert!(!place.chrome());
        }
        assert_eq!(Place::parse("board:22:44"), None);
        assert_eq!(Place::parse(&format!("board:{id}")), None);
    }

    #[test]
    fn a_thread_takes_the_window_with_each_post_saying_who_how_far_and_when() {
        let s = snap();
        let id = "22".repeat(32);
        let place = Place::Board(id.clone(), "44".repeat(32));
        let body = Body::Board {
            title: Some("Meeting notes".into()),
            posts: vec![
                a_post(false, Some("Cy <the writer>"), "First <b>post</b>", 1_000),
                a_post(true, None, "My reply", 1_030),
            ],
            now: 1_060,
        };
        let p = page(&s, &place, &body);
        assert!(p.contains("<h1>Meeting notes</h1>") && p.contains("data-act=\"back\""));
        assert!(!p.contains("id=\"rail\""), "the rail went with the chrome");
        // the alias the post carried, where this key holds no name for them
        assert!(p.contains("<b>Cy &lt;the writer&gt;</b> · +2/-3 · just now"));
        assert!(
            p.contains("First &lt;b&gt;post&lt;/b&gt;"),
            "what was written is text"
        );
        // this key's own to the right, outlined in the colour it speaks as
        assert!(p.contains("class=\"said mine\" style=\"border-color: var(--identity-teal)\""));
        // the reply box states the thread's reach and offers none
        assert!(p.contains(&format!(
            "id=\"board-reply\" rows=\"3\" data-subnet=\"{id}\""
        )));
        assert!(p.contains("It travels as the thread does: +2/-3"));
        assert!(!p.contains("id=\"board-up\""));
        // a refresh leaves what is being typed where it is
        let r = refresh(&s, &place, &body);
        assert!(r.contains("put('main'") && !r.contains("board-reply"));
        // a new thread offers its reach, two each way until changed
        let n = page(&s, &Place::BoardNew(id.clone()), &Body::Plain);
        assert!(n.contains("id=\"board-title\"") && n.contains("id=\"board-text\""));
        assert!(n.contains("id=\"board-up\" type=\"number\" min=\"0\" max=\"24\" value=\"2\""));
        assert!(n.contains(&format!("id=\"board-post\" data-subnet=\"{id}\"")));
        // an age is said shortly
        assert_eq!(ago(100, 100), "just now");
        assert_eq!(ago(700, 100), "10 min ago");
        assert_eq!(ago(100 + 7_200, 100), "2 h ago");
        assert_eq!(ago(100 + 3 * 86_400, 100), "3 d ago");
        assert_eq!(ago(100, 900), "just now", "a clock behind the writer's");
    }

    #[test]
    fn ux_pass_palettes_prd04_home_feed_timestamps_and_rich_reactions() {
        let mut s = snap();
        s.subnets[0].has_patron = true;
        s.subnets[0].patron_alias = Some("Elena".into());
        // single patron -> yellow '!' orb appears beneath the subnet orb
        let r = rail(&s, &Place::Home);
        assert!(r.contains("class=\"orb alert\" data-prd04=\"1\""), "{r}");
        // colourblind palette activates data-palette attribute & 24-hue swatch grid
        s.palette = "colourblind".into();
        s.colour = "Cobalt".into();
        let o = page(&s, &Place::Options, &Body::Plain);
        assert!(o.contains("data-palette=\"colourblind\""));
        assert!(o.contains("class=\"swatch-grid\""));
        assert_eq!(o.matches("class=\"swatch-tile").count(), 24);
        // Home feed + 7-day backup cooldown
        s.feed.push(FeedItem {
            by: "ab".repeat(32),
            colour: "Cobalt".into(),
            title: "Carol".into(),
            subtitle: "hello there".into(),
            go: format!("thread:{}", "33".repeat(32)),
            unseen: 2,
            at: s.now,
        });
        let h0 = page(&s, &Place::Home, &Body::Plain);
        assert!(h0.contains("Make a Backup") && h0.contains("hello there"));
        s.backup_at = Some(s.now - 2 * 86_400);
        let h_cool = page(&s, &Place::Home, &Body::Plain);
        assert!(!h_cool.contains("Make a Backup") && !h_cool.contains("Refresh your Backup"));
        s.backup_at = Some(s.now - 8 * 86_400);
        assert!(page(&s, &Place::Home, &Body::Plain).contains("Refresh your Backup"));
        // 2C header uses "<patron>'s <subnet>" and crown-gold divider
        let sub = page(
            &s,
            &Place::Subnet("22".repeat(32)),
            &Body::Launchers(
                vec![ResourceRow {
                    instance: "Commons".into(),
                    node: "55".repeat(32),
                    resource: "66".repeat(32),
                    unseen: 0,
                    icon: None,
                }],
                BoardList::default(),
            ),
        );
        assert!(sub.contains("Elena's Mirror &lt;Manse&gt;"));
        assert!(sub.contains("class=\"crown-divider\""));
        // 3B DM date dividers & rich link preview
        let rich_msg = rhtn_ffi::shell::rich::encode_rich_body(rhtn_ffi::shell::rich::RichBody {
            text: "Check this out".into(),
            preview: Some(rhtn_ffi::shell::rich::LinkPreview {
                url: "https://example.org".into(),
                title: "Example".into(),
                description: "Summary".into(),
                thumb_b64: None,
            }),
            ..Default::default()
        });
        let t = page(
            &s,
            &Place::Thread("33".repeat(32)),
            &Body::Thread(
                vec![Message {
                    id: 1,
                    mine: false,
                    who: "Carol".into(),
                    text: rich_msg,
                    delivery: Delivery::Sent,
                    reason: None,
                    at: s.now as i64,
                }],
                false,
            ),
        );
        assert!(t.contains("class=\"date-sep\">Today</div>"));
        assert!(t.contains("class=\"link-preview\"") && t.contains("<b>Example</b>"));
        // 3C board reaction folding
        let target_hash = [1u8; 32];
        let react_text = rhtn_ffi::shell::rich::encode_rich_body(rhtn_ffi::shell::rich::RichBody {
            text: String::new(),
            react: Some(rhtn_ffi::shell::rich::Reaction {
                target: hex(&target_hash),
                emoji: "🎉".into(),
                on: true,
            }),
            ..Default::default()
        });
        let b = page(
            &s,
            &Place::Board("22".repeat(32), "44".repeat(32)),
            &Body::Board {
                title: Some("Topic".into()),
                posts: vec![
                    a_post(false, Some("Carol"), "Hello board", 1_000),
                    a_post(true, None, &react_text, 1_010),
                ],
                now: 1_060,
            },
        );
        assert!(b.contains("🎉 1") && !b.contains("fn1:"));
    }
}
