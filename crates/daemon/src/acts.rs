//! **What this instance declares it can be asked for**, so something
//! other than its own page can draw it [author, 2026-11-02].
//!
//! ## The problem this answers
//!
//! `infra-client-requirements.md` §8.3 gives the node its own
//! administration pages and the client the frame, and the reason is
//! durable: *"each implementation administers itself with a surface that
//! matches its software and stays in step with it as that software
//! changes"*, with the client shipping *"the provisioning pages and no
//! others"*. A client holding native screens for the node's acts would be
//! shipping other pages, and would have to ship one per node version and
//! one per third-party package besides.
//!
//! **But a form in a frame cannot reach the surface.** The surface is a
//! socket behind the machine's own ssh (`crate::administration`), opened
//! with a key derived from the operator's seed, and the frame a page is
//! shown in is deliberately kept from that seed. So either the page's
//! acts stop working from a phone, or something outside the page makes
//! them.
//!
//! ## The mechanism is the one a package already uses
//!
//! A package does not ship its administration page either: it **declares**
//! its operations — a name, a label, and parameters from a closed set —
//! and the node draws them, *"so an operator learns one idiom rather than
//! one per package"* (`rhtn_node::resources::Operation`). **This is the
//! same contract one level up.** The node declares its own acts in that
//! same vocabulary, a client draws them natively and makes each
//! invocation, and nothing about layout or behaviour is agreed between the
//! two — only the field types, which were already a closed set because the
//! node had to render every one of them.
//!
//! So the division §8.3 draws survives intact, and sharpens:
//!
//! | | Whose | How it travels |
//! |---|---|---|
//! | **what is shown** — the status, the rows, the planes, the counts | the node's | its own page, in the client's frame, read-only |
//! | **what may be asked** | the node's, declared | [`Act`], drawn by whoever is asking |
//! | **the asking** | the client's | one invocation on one route |
//!
//! ## Three things a client needs and the page cannot give it
//!
//! **A version**, so a client and an instance that were built apart can
//! tell how far apart ([`SURFACE`]). A client meeting a version it does
//! not know draws what it understands and says plainly that the rest needs
//! a newer client; it does not guess.
//!
//! **What an act is about** ([`About`]), so a client pre-fills the
//! resource an operator is looking at rather than asking them to paste a
//! keyhash they are already reading.
//!
//! **What the client must bring** ([`Brings`]), which is the whole reason
//! the acts had to leave the page: a package's install needs the
//! restricted ssh key for the machine, derived from the operator's signing
//! seed, and **a seed is the one thing the frame is isolated from** (§8.3:
//! *"isolated from the presenting client's keys"*; design §23.3). The node
//! says it needs one; the client is where one can be had.
//!
//! ## The declared names are the field names
//!
//! An act's parameters are named exactly as the implementing route reads
//! them, so an invocation of `grant` is the body `/node/grant` already
//! takes. **Nothing is translated**, which is what keeps a declaration
//! from drifting from the act it describes: a parameter nobody reads would
//! have to be wired to be read.
//!
//! **`key` is never a declared parameter.** What a person answers is
//! declared; what their client supplies is [`Brings`]. A page that could
//! name the key field could ask for a key.

use rhtn_node::resources::{Kind, Operation, Parameter};

/// **The administration vocabulary's version**, as the host surface is
/// versioned (`rhtn_node::resources::HOST_VERSIONS`).
///
/// It names the *vocabulary*, not the acts: an act added or withdrawn is
/// an ordinary change a client reads out of the declaration, and only a
/// change to what a declaration means — a new parameter kind, a new
/// field on an act — is a new version. **Bindings are only ever added
/// within a version**, which is §9.3's rule for the host surface and is
/// this one's for the same reason.
///
/// **Version 2** [author, 2026-11-28] added two parameter kinds, `member`
/// and `expiry`, and a `tier` on every act.
pub const SURFACE: &str = "rhtn/administration@2";

/// What an act is about, so a client knows what to fill in and what to
/// ask.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum About {
    /// The instance itself.
    Node,
    /// One resource it hosts, named by the `resource` parameter.
    Resource,
}

impl About {
    /// Its name in the declaration.
    pub fn name(self) -> &'static str {
        match self {
            About::Node => "node",
            About::Resource => "resource",
        }
    }
}

/// **What the client must supply that neither the person nor the page
/// can.**
///
/// Closed, and short on purpose: every member is something the instance
/// cannot hold and the frame must not see. A client meeting one it does
/// not know refuses the act rather than sending it without.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Brings {
    /// Nothing; the parameters are the whole of it.
    Nothing,
    /// **The restricted ssh key for this instance's host**, derived from
    /// the operator's signing seed and good for one act
    /// (`rhtn_crypto::ssh::host_runner_key`, [`crate::runner`]). The
    /// client sends it as `key`.
    HostKey,
    /// **The restricted key and this client's own runner, signed by the
    /// operator's key** [author, 2026-11-16]: the one thing a client brings
    /// that the node could not make, since the key that signs it is never
    /// handed to an instance.
    SignedRunner,
}

impl Brings {
    /// Its name in the declaration.
    pub fn name(self) -> &'static str {
        match self {
            Brings::Nothing => "nothing",
            Brings::HostKey => "host-key",
            Brings::SignedRunner => "signed-runner",
        }
    }
}

/// **Whether an act is one an operator comes for, or one that keeps the
/// machine running** [author, 2026-11-28]. A client draws the first
/// where its person looks and folds the second away; nothing about what
/// either does or who may ask for it differs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tier {
    /// What an operator comes to do.
    Routine,
    /// Maintenance: reloading, stopping, the standing policy.
    Advanced,
}

impl Tier {
    /// Its name in the declaration.
    pub fn name(self) -> &'static str {
        match self {
            Tier::Routine => "routine",
            Tier::Advanced => "advanced",
        }
    }
}

/// One act this instance declares.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Act {
    /// Its name, label, help and parameters, in the vocabulary a package
    /// declares its own operations in.
    pub operation: Operation,
    /// What it is about.
    pub about: About,
    /// What the client brings.
    pub brings: Brings,
    /// Where a client draws it.
    pub tier: Tier,
}

impl Act {
    /// The same act, as maintenance.
    fn advanced(mut self) -> Act {
        self.tier = Tier::Advanced;
        self
    }
}

/// A parameter, shortly.
fn p(name: &str, label: &str, kind: Kind) -> Parameter {
    Parameter {
        name: name.into(),
        label: label.into(),
        kind,
    }
}

/// An act, shortly.
fn act(
    name: &str,
    label: &str,
    help: &str,
    about: About,
    brings: Brings,
    parameters: Vec<Parameter>,
) -> Act {
    Act {
        operation: Operation {
            name: name.into(),
            label: label.into(),
            help: help.into(),
            parameters,
        },
        about,
        brings,
        tier: Tier::Routine,
    }
}

/// **The acts about the instance itself**, which every serving node
/// declares.
///
/// `acknowledging` is the policy in force, because the label of a toggle
/// is the state it moves to and a client drawing "turn it on" over a node
/// that is already acknowledging would be lying about what the act does.
pub fn node_acts(acknowledging: bool) -> Vec<Act> {
    vec![
        act(
            "acknowledge",
            if acknowledging {
                "Stop countersigning adoptions"
            } else {
                "Countersign every adoption beneath this node"
            },
            "The standing acknowledgment policy (design §11.2.1). It is in force until the \
             next start, which takes what the configuration says: this act does not rewrite \
             the configuration, which is a file its operator owns.",
            About::Node,
            Brings::Nothing,
            vec![p(
                "acknowledge",
                "on or off",
                Kind::Choice {
                    of: vec!["on".into(), "off".into()],
                },
            )],
        )
        .advanced(),
        act(
            "reload",
            "Re-read the hosting file",
            "What this node hosts and who may reach it, re-read without a restart.",
            About::Node,
            Brings::Nothing,
            Vec::new(),
        )
        .advanced(),
        act(
            "emoji-add",
            "Add a custom emoji or sticker",
            "Store a small WebP (at most 64 KiB) under a shortcode on this node for chats and boards.",
            About::Node,
            Brings::Nothing,
            vec![
                p(
                    "name",
                    "shortcode: 2-32 lowercase letters, digits, _ or -",
                    Kind::Text {
                        max: rhtn_codec::bounds::EMOJI_NAME_BYTES,
                    },
                ),
                p(
                    "webp_base64",
                    "base64-encoded WebP image (small WebP emoji/sticker)",
                    Kind::Text {
                        max: rhtn_node::resources::MAX_TEXT,
                    },
                ),
            ],
        ),
        act(
            "emoji-remove",
            "Remove a custom emoji or sticker",
            "Delete a node-hosted custom emoji or sticker by its shortcode.",
            About::Node,
            Brings::Nothing,
            vec![p(
                "name",
                "shortcode to remove",
                Kind::Text {
                    max: rhtn_codec::bounds::EMOJI_NAME_BYTES,
                },
            )],
        ),
        act(
            "stop",
            "Stop this node",
            "Writing back what is held and losing nothing in flight: the same path a SIGTERM \
             takes.",
            About::Node,
            Brings::Nothing,
            Vec::new(),
        )
        .advanced(),
        act(
            "install",
            "Install a package on this machine",
            // **what sealing costs, said where it is chosen**
            // (`light-client-requirements.md` §10): this package alone,
            // after a restart or a restore, until the operator attaches
            "The image is fetched and manifest admitted before starting. You hold all declared \
             roles; others wait on a grant. Sealed, this package alone stays closed after \
             restart or restore until you attach.",
            About::Node,
            Brings::HostKey,
            vec![
                p("resource", "the resource it is hosted as", Kind::Keyhash),
                p("owner", "whose horizon reaches it", Kind::Member),
                p(
                    "authority",
                    "the authority it answers under",
                    Kind::Text { max: 253 },
                ),
                p(
                    "name",
                    "the name its members see it by; empty shows the authority",
                    Kind::Text {
                        max: rhtn_codec::bounds::PAGE_NAME_BYTES,
                    },
                ),
                p(
                    "image",
                    "the image the machine pulls",
                    Kind::Text { max: 512 },
                ),
                p(
                    "port",
                    "where it listens on this machine's loopback (blank = auto)",
                    Kind::Number {
                        low: 1,
                        high: 65_535,
                    },
                ),
                p(
                    "manifest",
                    "the package's own manifest",
                    Kind::Text {
                        max: rhtn_node::resources::MAX_TEXT,
                    },
                ),
                p(
                    "sealed",
                    "seal its storage: closed after a restart or a restore, until you attach",
                    Kind::Flag,
                ),
            ],
        ),
        act(
            "running",
            "What the machine says is running",
            "The packages this node installed, as its host reports them.",
            About::Node,
            Brings::HostKey,
            Vec::new(),
        ),
        act(
            "upgrade",
            "Upgrade this node in place",
            "Pulls the image first; a failed pull changes nothing. Then replaces this node on \
             the same address and state, and puts the old one back if the new one will not \
             start. Its page answers again when the new one is up.",
            About::Node,
            Brings::HostKey,
            vec![p(
                "image",
                "the node image to run, as the registry names it",
                Kind::Text { max: 512 },
            )],
        ),
        act(
            "move",
            "Move this node to another of your machines",
            "Sends this node, its state and its blocks, to the machine at that address, pinned \
             to the host key your client launched it with. It stops here; it answers there \
             when it is up.",
            About::Node,
            Brings::HostKey,
            vec![
                p(
                    "to",
                    "the address of the machine to move to",
                    Kind::Text { max: 15 },
                ),
                p(
                    "host",
                    "that machine's host key, as your client minted it",
                    Kind::Text { max: 128 },
                ),
            ],
        ),
        act(
            "runner-refresh",
            "Give the machine this client's runner",
            "The runner limits what this node may ask its host, so this node cannot rewrite \
             it: the client signs its own copy with the operator's key, which this node never \
             holds, and the machine checks that first.",
            About::Node,
            Brings::SignedRunner,
            Vec::new(),
        )
        .advanced(),
    ]
}

/// **What the upgrade control suggests**: the image a launch pulls unless
/// its operator names another (`rhtn_launch`'s default, held to this by a
/// test). A hint, which the operator confirms or changes.
pub const NODE_IMAGE_HINT: &str = "docker.io/sarcina/rhtnd:latest";

/// **The acts about one resource**, drawn from what that resource is: the
/// roles its package declared, the grants that stand on it now, and the
/// templates it shipped.
///
/// **So the declaration is of this instant and not of this build.** A
/// client that asks again after a grant gets a different one, which is
/// what lets a grant be chosen from the grants that exist.
pub fn resource_acts(view: &crate::operator::ResourceView, installed: bool) -> Vec<Act> {
    let roles: Vec<String> = view.roles.iter().map(|(r, _)| r.clone()).collect();
    let clauses = || {
        let mut of: Vec<String> = rhtn_node::grant::VOCABULARY
            .iter()
            .map(|n| n.of.to_string())
            .collect();
        of.sort();
        of
    };
    let mut whole = clauses();
    whole.insert(0, "everyone".into());
    let mut out = vec![act(
        "grant",
        "Grant a role",
        "A grant takes effect when it is made and is written to this node's own table, so a \
         restart takes it. `everyone` is the absence of a clause: every member of the owner's \
         horizon and nothing further.",
        About::Resource,
        Brings::Nothing,
        vec![
            p("resource", "the resource", Kind::Keyhash),
            p("roles", "the roles it carries", Kind::Several { of: roles }),
            p("of", "who it reaches", Kind::Choice { of: whole }),
            p(
                "with",
                "that clause's parameter, where it takes one",
                Kind::Text { max: 64 },
            ),
            p("member", "who, where it names one member", Kind::Member),
            p("until", "when it lapses", Kind::Expiry),
        ],
    )];
    // **narrowing and withdrawing exist only where there is something to
    // narrow**, and the grant is named by what it says [author,
    // 2026-11-28], as the page shows it: a place in the list would name
    // another grant once one before it was withdrawn
    if !view.grants.is_empty() {
        let standing = || {
            let mut of: Vec<String> = Vec::new();
            for g in &view.grants {
                if !of.contains(g) {
                    of.push(g.clone());
                }
            }
            Kind::Choice { of }
        };
        out.push(act(
            "grant-narrow",
            "Narrow a grant",
            "Every clause on a grant must hold, which is the conjunction \
             `resource-requirements.md` §7.1 asks for.",
            About::Resource,
            Brings::Nothing,
            vec![
                p("resource", "the resource", Kind::Keyhash),
                p("grant", "which grant", standing()),
                p("of", "and also", Kind::Choice { of: clauses() }),
                p(
                    "with",
                    "that clause's parameter, where it takes one",
                    Kind::Text { max: 64 },
                ),
                p("member", "who, where it names one member", Kind::Member),
            ],
        ));
        out.push(act(
            "grant-drop",
            "Withdraw a grant",
            "The rows it wrote go, and the sessions they were carrying end with them (§10.5).",
            About::Resource,
            Brings::Nothing,
            vec![
                p("resource", "the resource", Kind::Keyhash),
                p("grant", "which grant", standing()),
            ],
        ));
    }
    if !view.templates.is_empty() {
        out.push(act(
            "grant-template",
            "Take a grant this package offers",
            "Offered, not applied: §10.4 has a permission default be a security decision, and \
             the package author's incentive runs toward breadth. Taking one is the operator's \
             act.",
            About::Resource,
            Brings::Nothing,
            vec![
                p("resource", "the resource", Kind::Keyhash),
                p(
                    "name",
                    "which grant",
                    Kind::Choice {
                        of: view.templates.iter().map(|(n, ..)| n.clone()).collect(),
                    },
                ),
            ],
        ));
    }
    // **and the two that need the machine**, declared only for a package
    // this node installed itself: a resource its operator wrote into the
    // hosting file by hand is theirs to stop and start
    if installed {
        out.push(act(
            "logs",
            "What this package wrote",
            "The package's own process output, as the machine's engine kept it. What the \
             instance wrote through the host's log binding is on this page already.",
            About::Resource,
            Brings::HostKey,
            vec![
                p("resource", "the resource", Kind::Keyhash),
                p(
                    "lines",
                    "how many lines",
                    Kind::Number { low: 1, high: 500 },
                ),
            ],
        ));
        out.push(act(
            "remove",
            "Remove this package",
            "The package is stopped and the entry dropped. Its grants, relationships, storage \
             block and log are kept, because a removal and an install of one resource is \
             how a package is upgraded.",
            About::Resource,
            Brings::HostKey,
            vec![p("resource", "the resource", Kind::Keyhash)],
        ));
        // **whom it federates with** (`infra-client-requirements.md`
        // §9.2), for the same reason as the two above: the node writes
        // only the entries it generated, so a hand-written resource is
        // related in the operator's own half of the file
        let relation = || {
            p(
                "relation",
                "how it is related",
                Kind::Choice {
                    of: vec!["patron".into(), "subordinate".into(), "kin".into()],
                },
            )
        };
        let group = || {
            p(
                "group",
                "the kin group's name, for kin",
                Kind::Text {
                    max: rhtn_node::federation::MAX_KIN_NAME,
                },
            )
        };
        out.push(act(
            "relate",
            "Federate with another instance",
            "Re-read at once and told to the instance. One hosted by another node is reached at \
             the listener and key its operator gave you; without them, what is emitted for it \
             waits here as pending.",
            About::Resource,
            Brings::Nothing,
            vec![
                p("resource", "the resource", Kind::Keyhash),
                relation(),
                p(
                    "instance",
                    "the other instance, by its resource keyhash",
                    Kind::Keyhash,
                ),
                group(),
                p(
                    "address",
                    "where another node hosts it: its federation listener, address:port",
                    Kind::Text { max: 64 },
                ),
                p(
                    "presents",
                    "the key that listener presents, 64 hex digits",
                    Kind::Text { max: 64 },
                ),
            ],
        ));
        // **withdrawing exists only where there is something to withdraw**
        if view
            .federation
            .as_ref()
            .is_some_and(|f| f.patron.is_some() || !f.subordinates.is_empty() || !f.kin.is_empty())
        {
            out.push(act(
                "unrelate",
                "Withdraw a relationship",
                "The work it authorized stops with it, both ways, as shown on this page (§9.2).",
                About::Resource,
                Brings::Nothing,
                vec![
                    p("resource", "the resource", Kind::Keyhash),
                    relation(),
                    p(
                        "instance",
                        "the other instance, by its resource keyhash",
                        Kind::Keyhash,
                    ),
                    group(),
                ],
            ));
        }
    }
    out
}

/// A parameter as the declaration carries it.
fn parameter_json(p: &Parameter) -> serde_json::Value {
    let mut v = serde_json::json!({ "name": p.name, "label": p.label });
    let o = v.as_object_mut().expect("an object");
    match &p.kind {
        Kind::Flag => {
            o.insert("kind".into(), "flag".into());
        }
        Kind::Number { low, high } => {
            o.insert("kind".into(), "number".into());
            o.insert("low".into(), (*low).into());
            o.insert("high".into(), (*high).into());
        }
        Kind::Text { max } => {
            o.insert("kind".into(), "text".into());
            o.insert("max".into(), (*max).into());
        }
        Kind::Choice { of } => {
            o.insert("kind".into(), "choice".into());
            o.insert("of".into(), of.clone().into());
        }
        Kind::Several { of } => {
            o.insert("kind".into(), "several".into());
            o.insert("of".into(), of.clone().into());
        }
        Kind::Keyhash => {
            o.insert("kind".into(), "keyhash".into());
        }
        Kind::Member => {
            o.insert("kind".into(), "member".into());
        }
        Kind::Expiry => {
            o.insert("kind".into(), "expiry".into());
        }
    }
    v
}

/// One act as the declaration carries it.
pub fn act_json(a: &Act) -> serde_json::Value {
    serde_json::json!({
        "name": a.operation.name,
        "label": a.operation.label,
        "help": a.operation.help,
        "about": a.about.name(),
        "brings": a.brings.name(),
        "tier": a.tier.name(),
        "parameters": a.operation.parameters.iter().map(parameter_json).collect::<Vec<_>>(),
    })
}

/// **The whole declaration**: the vocabulary's version, the acts about the
/// node, and per resource the acts about it — including the ones its own
/// package declared, which travel in the same shape so a client draws one
/// idiom for both.
///
/// A package's own operation brings nothing and is about that resource;
/// invoking one is not wired yet (`rhtn_node::resources::RESERVED_ROLES`),
/// and it is declared here so that a client drawing this page draws what
/// the node draws rather than a shorter list.
pub fn declaration(
    acknowledging: bool,
    resources: &[(crate::operator::ResourceView, bool)],
) -> serde_json::Value {
    let mut acts: Vec<serde_json::Value> = node_acts(acknowledging).iter().map(act_json).collect();
    let mut per: Vec<serde_json::Value> = Vec::new();
    for (view, installed) in resources {
        let mut theirs: Vec<serde_json::Value> = resource_acts(view, *installed)
            .iter()
            .map(act_json)
            .collect();
        for op in &view.admin {
            theirs.push(act_json(&Act {
                operation: op.clone(),
                about: About::Resource,
                brings: Brings::Nothing,
                tier: Tier::Routine,
            }));
        }
        let mut entry = serde_json::json!({
            "resource": view.resource.iter().map(|b| format!("{b:02x}")).collect::<String>(),
            "authority": view.authority,
            "installed": installed,
            "acts": theirs,
        });
        if let Some(name) = view.name.as_deref().filter(|n| !n.is_empty())
            && let Some(obj) = entry.as_object_mut()
        {
            obj.insert("name".into(), serde_json::Value::String(name.to_string()));
        }
        per.push(entry);
    }
    acts.sort_by(|a, b| a["name"].as_str().cmp(&b["name"].as_str()));
    serde_json::json!({
        "surface": SURFACE,
        "node": acts,
        "resources": per,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    // acceptance: DMN-40
    #[test]
    fn every_declared_act_is_one_a_client_could_draw_and_the_node_would_read() {
        // the admission check a package's operation meets, met by the
        // node's own: a declaration that would render an unanswerable
        // field is the same fault whoever wrote it
        let mut names: Vec<String> = Vec::new();
        for a in node_acts(false).iter().chain(node_acts(true).iter()) {
            assert_eq!(
                a.operation.refused(),
                None,
                "{} is not admissible",
                a.operation.name
            );
            names.push(a.operation.name.clone());
            // **`key` is never declared**: what a person answers is
            // declared, what their client supplies is `brings`
            assert!(
                !a.operation.parameters.iter().any(|p| p.name == "key"),
                "{} declares the key as a field",
                a.operation.name
            );
        }
        // an act that needs the machine says so, and one that does not
        // does not
        let acts = node_acts(false);
        let brings = |n: &str| acts.iter().find(|a| a.operation.name == n).expect(n).brings;
        assert_eq!(brings("install"), Brings::HostKey);
        assert_eq!(brings("upgrade"), Brings::HostKey);
        assert_eq!(brings("runner-refresh"), Brings::SignedRunner);
        assert_eq!(brings("move"), Brings::HostKey);
        assert_eq!(brings("running"), Brings::HostKey);
        assert_eq!(brings("reload"), Brings::Nothing);
        assert_eq!(brings("stop"), Brings::Nothing);
        assert_eq!(brings("acknowledge"), Brings::Nothing);
    }

    /// **The acts that keep a machine running are marked so, and the ones
    /// an operator comes for are not** [author, 2026-11-28]; a member is
    /// declared as one and an expiry as one, never as hex or a number.
    // acceptance: DMN-40
    // functional: OPS-039
    #[test]
    fn maintenance_is_marked_and_a_person_or_a_time_is_declared_as_what_it_is() {
        let acts = node_acts(false);
        let tier = |n: &str| acts.iter().find(|a| a.operation.name == n).expect(n).tier;
        for n in ["acknowledge", "reload", "stop", "runner-refresh"] {
            assert_eq!(tier(n), Tier::Advanced, "{n}");
        }
        for n in ["install", "upgrade", "running", "move"] {
            assert_eq!(tier(n), Tier::Routine, "{n}");
        }
        let d = declaration(false, &[]);
        assert_eq!(d["surface"], "rhtn/administration@2");
        for a in d["node"].as_array().unwrap() {
            assert!(
                matches!(a["tier"].as_str(), Some("routine" | "advanced")),
                "{}",
                a["name"]
            );
        }
        let install = acts.iter().find(|a| a.operation.name == "install").unwrap();
        let owner = install
            .operation
            .parameters
            .iter()
            .find(|p| p.name == "owner")
            .unwrap();
        assert_eq!(owner.kind, Kind::Member);
    }

    // acceptance: DMN-40
    #[test]
    fn a_toggle_is_labelled_by_what_it_does_rather_than_by_what_is_true() {
        let on = node_acts(true);
        let off = node_acts(false);
        let label = |v: &[Act]| {
            v.iter()
                .find(|a| a.operation.name == "acknowledge")
                .expect("the toggle")
                .operation
                .label
                .clone()
        };
        assert!(label(&on).starts_with("Stop"), "{}", label(&on));
        assert!(label(&off).starts_with("Countersign"), "{}", label(&off));
    }

    // acceptance: DMN-40
    #[test]
    fn the_declaration_carries_its_version_and_every_kind_in_the_closed_set() {
        let d = declaration(false, &[]);
        assert_eq!(d["surface"], SURFACE);
        assert!(d["resources"].as_array().expect("an array").is_empty());
        let node = d["node"].as_array().expect("the node's acts");
        // sorted, so a client reading them twice reads them in one order
        let names: Vec<&str> = node.iter().map(|a| a["name"].as_str().unwrap()).collect();
        let mut sorted = names.clone();
        sorted.sort_unstable();
        assert_eq!(names, sorted);
        // every parameter carries its kind and that kind's own bounds
        for a in node {
            for p in a["parameters"].as_array().unwrap() {
                let kind = p["kind"].as_str().expect("a kind");
                assert!(
                    [
                        "flag", "number", "text", "choice", "several", "keyhash", "member",
                        "expiry"
                    ]
                    .contains(&kind),
                    "{kind} is not in the closed set"
                );
                match kind {
                    "number" => {
                        assert!(p["low"].is_i64() && p["high"].is_i64());
                    }
                    "text" => assert!(p["max"].is_u64()),
                    "choice" | "several" => assert!(p["of"].is_array()),
                    _ => {}
                }
            }
        }
    }

    /// The upgrade's suggested image is the one a launch pulls by default.
    #[test]
    fn the_upgrades_suggested_image_is_the_launchs_default() {
        assert_eq!(
            NODE_IMAGE_HINT,
            format!(
                "{}/{}:{}",
                rhtn_launch::REGISTRY_DEFAULT,
                rhtn_launch::IMAGE,
                rhtn_launch::TAG_DEFAULT
            )
        );
    }
}
