//! The operator's view: what this node's configuration exposes, and to
//! whom.
//!
//! `infra-client-requirements.md` §8 obliges the daemon to tell an operator
//! plainly what their subordinates are exposed to by their configuration
//! and conduct.  §10.6 shows the hosting model when a resource is bound,
//! hosted against brokered, and §10.7 fixes what an accessing user sees:
//! the roles they hold, not the predicates that granted them.
//!
//! The catalogue carries all three as PRD-06, a manual entry, because the
//! obligation is discharged by a person reading a screen and not by a
//! value on the wire.
//!
//! What it owes:
//!
//! - **The binding view**: for each resource bound here, whether this node
//!   hosts it or brokers it, since the two expose the subordinate to
//!   different parties (`infra-client-requirements.md` §10.6).
//! - **The exposure view**: what this configuration creates for the
//!   identities below it — who can reach them, what is logged, and what
//!   leaves this node (`infra-client-requirements.md` §8, design §13).
//! - **The accessing user's view**: the roles a principal holds here,
//!   without the predicates behind them
//!   (`infra-client-requirements.md` §10.7).
//!
//! Where the view is rendered is not settled: a terminal on the host and a
//! page served to the operator alone are both open, and the choice belongs
//! to whoever runs one.  If it grows a frontend it leaves this crate, so
//! its dependencies stay out of the reference library's lockfile.
//!
//! **Everything here is data plus a rendering.** The module decides
//! nothing and consults nothing: it is handed what a node already holds and
//! turns it into lines a person reads, so a mistake here is a misleading
//! screen and never a wrong answer on the wire.  The renderings are plain
//! text, which is the one form that survives a terminal, a log and a page
//! alike.

use rhtn_archive::Keyhash;
use rhtn_node::resources::{Binding, Gateway, Row};
use std::fmt::Write;

/// A keyhash in full, lower-case hex.  It is not abbreviated: the operator
/// reading this is the one who writes keyhashes into a configuration, and a
/// short form is not the value they would paste back.
fn hex(k: &Keyhash) -> String {
    k.iter().map(|b| format!("{b:02x}")).collect()
}

// ------------------------------------------------------------- bindings

/// Where a bound resource runs.
///
/// `infra-client-requirements.md` §10.6 requires this to be shown when a
/// resource is bound, and states that it follows from where the resource
/// runs rather than from anything declared.  It matters because revocation
/// differs: a hosted package's session ends at this node, while an external
/// service continues on its own terms (design §11.2).  Neither is the
/// better answer, and the operator is owed only the knowledge of which one
/// they have.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hosting {
    /// The node carries the traffic itself, to a backend behind it.
    Hosted,
    /// The node brokers to an external service and holds no backend of its
    /// own for the resource.
    Brokered,
}

/// One resource bound at this node, as the operator is shown it.
///
/// The three facts are the ones `infra-client-requirements.md` §10.6 turns
/// on: which resource, whose it is, and where it runs.  The binding's
/// authority and its declared roles are omitted deliberately; they say what
/// the gateway addresses and what a row may name, neither of which is a
/// question about exposure.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BindingView {
    /// Which resource.
    pub resource: Keyhash,
    /// Whose it is.
    pub owner: Keyhash,
    /// Where it runs.
    pub hosting: Hosting,
}

impl BindingView {
    /// The view of one binding.
    ///
    /// The hosting model is derived and not declared: a binding with a
    /// local backend is a resource this node runs, and one without is a
    /// resource it brokers.  That is what `infra-client-requirements.md`
    /// §10.6 means by following from where the resource runs, and it is why
    /// there is no field on [`Binding`] to disagree with.
    pub fn of_binding(resource: Keyhash, binding: &Binding) -> BindingView {
        let hosting = if binding.backend.is_some() {
            Hosting::Hosted
        } else {
            Hosting::Brokered
        };
        BindingView {
            resource,
            owner: binding.owner,
            hosting,
        }
    }

    /// The view of one resource bound at `gateway`, or `None` where the
    /// gateway holds no binding for it.
    ///
    /// **This looks one resource up rather than listing what is bound.**
    /// `rhtn_node::resources::Gateway` publishes a lookup by keyhash and no
    /// iterator over its bindings, so a caller wanting the whole set must
    /// bring the keyhashes from wherever it bound them.  Widening the
    /// gateway's surface for the sake of a display would change the type
    /// that decides requests, and a display is not worth that.
    pub fn of(gateway: &Gateway, resource: Keyhash) -> Option<BindingView> {
        gateway
            .binding(&resource)
            .map(|b| BindingView::of_binding(resource, b))
    }

    /// The binding as a person reads it.
    ///
    /// The consequence is spelled out beside the model because the model
    /// alone means nothing to a reader who has not read
    /// `infra-client-requirements.md` §10.6.
    pub fn render(&self) -> String {
        let mut s = String::new();
        let _ = writeln!(s, "resource {}", hex(&self.resource));
        let _ = writeln!(s, "  owner  {}", hex(&self.owner));
        match self.hosting {
            Hosting::Hosted => {
                let _ = writeln!(s, "  hosted at this node");
                let _ = writeln!(s, "  a session here ends when this node ends it");
            }
            Hosting::Brokered => {
                let _ = writeln!(s, "  brokered to an external service");
                let _ = writeln!(
                    s,
                    "  a session there continues on the terms of the service the operator chose"
                );
                // **and what closing it would take** [author, 2026-11-05]:
                // the line above says the session outlives a revocation
                // here and left an operator to infer the rest. The party
                // that costs is one who revoked a membership and believed
                // it finished (§10.5).
                let _ = writeln!(
                    s,
                    "  revoking here does not end it: close it with that service"
                );
            }
        }
        s
    }
}

// -------------------------------------------------------------- exposure

/// What this node's configuration creates for the identities below it.
///
/// `infra-client-requirements.md` §8 owes an operator a plain statement of
/// what their subordinates are exposed to by their configuration and
/// conduct, and design §13 is where a subnet acquires the shape that makes
/// the question answerable at all.
///
/// **Every field is supplied by the caller.** The view does not read a node
/// to work any of it out, because a second reading of the node's state
/// taken at display time would be a second source of truth for it, and the
/// one on screen is the one nobody checks.  Whoever holds the node counts
/// the subordinates and knows what it is configured to carry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExposureView {
    /// How many identities sit directly below this node.
    pub subordinates: usize,
    /// Whether payload for those identities passes through this node.  It
    /// does wherever the relayed path is the one taken, which for a
    /// substantial minority of connections is the only path there is
    /// (`infra-client-requirements.md` §7).
    pub relays_payload: bool,
    /// Whether this node hosts resources those identities can reach, so
    /// that their requests arrive at a backend this operator runs
    /// (`infra-client-requirements.md` §9, §10.6).
    pub hosts_resources: bool,
    /// Whether this node attaches to a patron.  A node with none is a root
    /// and attaches to nobody.
    pub has_upstream: bool,
}

impl ExposureView {
    /// State the exposure.  The arguments are explicit for the reason given
    /// on the type: this module is told, and does not go looking.
    pub fn new(
        subordinates: usize,
        relays_payload: bool,
        hosts_resources: bool,
        has_upstream: bool,
    ) -> ExposureView {
        ExposureView {
            subordinates,
            relays_payload,
            hosts_resources,
            has_upstream,
        }
    }

    /// The exposure as a person reads it.
    ///
    /// Each line answers with a yes or a no first, so the shape of the
    /// screen does not change with the answer and a reader can scan the
    /// column.  A no carries no further clause: there is nothing to warn
    /// about in a thing this node does not do.
    pub fn render(&self) -> String {
        let mut s = String::new();
        let _ = writeln!(
            s,
            "what this node's configuration exposes the identities below it to"
        );
        let _ = writeln!(s, "  identities directly below  {}", self.subordinates);
        let _ = writeln!(
            s,
            "  payload relayed here       {}",
            match self.relays_payload {
                true => "yes: their payload passes through this node",
                false => "no",
            }
        );
        let _ = writeln!(
            s,
            "  resources hosted here      {}",
            match self.hosts_resources {
                true => "yes: their requests reach a backend this operator runs",
                false => "no",
            }
        );
        let _ = writeln!(
            s,
            "  attaches to a patron       {}",
            match self.has_upstream {
                true => "yes",
                false => "no: this node attaches to nobody",
            }
        );
        s
    }
}

// ----------------------------------------------------------------- roles

/// The roles one principal holds on one resource, as that principal is
/// shown them.
///
/// `infra-client-requirements.md` §10.7 fixes the content: the roles held,
/// and not the predicates that granted them, which are the operator's
/// business and may encode judgments they would rather not publish
/// (`resource-requirements.md` §7.4).  Withholding the roles as well would
/// leave a user unable to tell refused by policy from broken, and unaware
/// that departing a patron cost them access.
///
/// **The predicate is not in reach of this type, which is why it cannot be
/// rendered by accident.** Roles are read from the materialised table, and
/// that table is what authorises a request in any case: authorisation at
/// request time is a lookup and never a predicate evaluation
/// (`infra-client-requirements.md` §10.2, design §11.4).  A row does not
/// record what produced it, so there is nothing here to leak.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoleView {
    /// The principal the roles are held by.
    pub principal: Keyhash,
    /// The resource they are held on.
    pub resource: Keyhash,
    /// The application roles held, in the order the table holds them.
    pub roles: Vec<String>,
    /// Whether the row grants `connect`.  This is the node's own gate on
    /// reaching a backend rather than an application role, and a user who
    /// is not shown it cannot tell an empty role set from a closed door.
    pub connect: bool,
}

impl RoleView {
    /// The view of one row.
    pub fn of_row(principal: Keyhash, resource: Keyhash, row: &Row) -> RoleView {
        RoleView {
            principal,
            resource,
            roles: row.roles.iter().cloned().collect(),
            connect: row.connect,
        }
    }

    /// The view of one principal's row for one resource at `gateway`, or
    /// `None` where the gateway holds no row for the pair.  A missing row
    /// is not an empty one: it is the case where nothing was ever assigned.
    pub fn of(gateway: &Gateway, resource: Keyhash, principal: Keyhash) -> Option<RoleView> {
        gateway
            .row(&resource, &principal)
            .map(|r| RoleView::of_row(principal, resource, r))
    }

    /// The roles as the accessing user reads them.
    ///
    /// An empty role set renders as `none` rather than as a blank, because
    /// the user is owed the difference between holding no roles and being
    /// shown a screen that failed to load.
    pub fn render(&self) -> String {
        let mut s = String::new();
        let _ = writeln!(s, "principal {}", hex(&self.principal));
        let _ = writeln!(s, "  on resource  {}", hex(&self.resource));
        let _ = writeln!(
            s,
            "  roles        {}",
            match self.roles.is_empty() {
                true => "none".to_string(),
                false => self.roles.join(", "),
            }
        );
        let _ = writeln!(
            s,
            "  may reach the resource  {}",
            match self.connect {
                true => "yes",
                false => "no",
            }
        );
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rhtn_node::resources::{Backend, Manifest};
    use std::collections::BTreeSet;
    use std::sync::Arc;

    /// A backend that exists.  Nothing here calls it: what the views read
    /// is whether one is there at all.
    struct Stub;

    impl Backend for Stub {
        fn handle(&self, _message: &[u8]) -> Result<Vec<u8>, String> {
            Ok(Vec::new())
        }
        fn running(&self) -> bool {
            true
        }
    }

    fn roles(names: &[&str]) -> BTreeSet<String> {
        names.iter().map(|r| r.to_string()).collect()
    }

    fn binding(backend: Option<Arc<dyn Backend>>) -> Binding {
        Binding {
            name: None,
            owner: [2u8; 32],
            authority: "records.example".to_string(),
            backend,
            declared: Manifest {
                roles: roles(&["reader", "writer"]),
                ..Default::default()
            },
        }
    }

    // acceptance: DMN-44
    // acceptance: PRD-06
    #[test]
    fn hosted_and_brokered_render_differently() {
        let resource = [1u8; 32];
        let hosted = BindingView::of_binding(resource, &binding(Some(Arc::new(Stub))));
        let brokered = BindingView::of_binding(resource, &binding(None));

        assert_eq!(hosted.hosting, Hosting::Hosted);
        assert_eq!(brokered.hosting, Hosting::Brokered);
        assert_ne!(hosted.render(), brokered.render());

        // the model is named in words, not left to be inferred from a
        // field the reader cannot see
        assert!(
            hosted.render().contains("hosted at this node"),
            "{}",
            hosted.render()
        );
        assert!(
            brokered
                .render()
                .contains("brokered to an external service"),
            "{}",
            brokered.render()
        );

        // and the consequence that `infra-client-requirements.md` §10.6
        // says makes it matter: where the session ends
        assert!(hosted.render().contains("ends when this node ends it"));
        // **and what closing it takes** (§10.5 [author, 2026-11-05]): an
        // operator who revoked a membership and believed it finished is
        // the party that costs, so the words say where to go
        assert!(
            brokered.render().contains("close it with that service"),
            "{}",
            brokered.render()
        );
        assert!(
            !hosted.render().contains("close it with that service"),
            "a hosted session ends here, and there is nothing to warn of"
        );
        assert!(
            brokered
                .render()
                .contains("continues on the terms of the service")
        );

        // both name the same resource and owner, so the model is the only
        // difference between the two screens
        for view in [&hosted, &brokered] {
            assert!(view.render().contains(&hex(&resource)));
            assert!(view.render().contains(&hex(&[2u8; 32])));
        }
    }

    #[test]
    fn a_binding_view_reads_through_the_gateway() {
        let resource = [3u8; 32];
        let mut gateway = Gateway::default();
        gateway.bind(resource, binding(Some(Arc::new(Stub))));

        assert_eq!(
            BindingView::of(&gateway, resource).map(|v| v.hosting),
            Some(Hosting::Hosted)
        );
        assert_eq!(BindingView::of(&gateway, [9u8; 32]), None);
    }

    // acceptance: PRD-06
    #[test]
    fn a_role_view_never_renders_a_predicate() {
        // the predicate is the operator's, and lives entirely outside the
        // gateway: it selects members and is spent doing so
        let predicate = "clients above trust rank 10, joined before 2026-01-01";
        let resource = [4u8; 32];
        let principal = [5u8; 32];
        let mut gateway = Gateway::default();
        gateway.bind(resource, binding(None));
        gateway
            .materialise(
                resource,
                &[principal],
                Row {
                    roles: roles(&["reader"]),
                    connect: true,
                },
            )
            .unwrap();

        let view = RoleView::of(&gateway, resource, principal).unwrap();
        let out = view.render();

        // what `infra-client-requirements.md` §10.7 says the user is shown
        assert!(out.contains("reader"), "{out}");
        assert!(out.contains(&hex(&resource)), "{out}");

        // and what it says they are not.  The predicate's own text cannot
        // appear because the view never held it, and neither the word nor
        // any of the vocabulary `infra-client-requirements.md` §10.3 gives
        // a predicate is in the rendering.
        assert!(!out.contains(predicate), "{out}");
        for leak in [
            "predicate",
            "rank",
            "percentile",
            "tier",
            "joined",
            "template",
        ] {
            assert!(!out.to_lowercase().contains(leak), "{leak} in: {out}");
        }
    }

    #[test]
    fn an_empty_role_set_is_distinguishable_from_a_closed_door() {
        let (resource, principal) = ([6u8; 32], [7u8; 32]);
        let none = RoleView::of_row(principal, resource, &Row::default());
        let connect_only = RoleView::of_row(
            principal,
            resource,
            &Row {
                roles: BTreeSet::new(),
                connect: true,
            },
        );

        assert!(
            none.render().contains("roles        none"),
            "{}",
            none.render()
        );
        assert!(
            none.render().contains("may reach the resource  no"),
            "{}",
            none.render()
        );
        assert!(
            connect_only
                .render()
                .contains("may reach the resource  yes"),
            "{}",
            connect_only.render()
        );
    }

    // acceptance: PRD-06
    #[test]
    fn the_exposure_view_states_every_answer_either_way() {
        let exposed = ExposureView::new(4, true, true, true);
        let bare = ExposureView::new(0, false, false, false);

        assert!(
            exposed.render().contains("identities directly below  4"),
            "{}",
            exposed.render()
        );
        assert!(
            exposed.render().contains("payload relayed here       yes"),
            "{}",
            exposed.render()
        );
        assert!(
            exposed.render().contains("resources hosted here      yes"),
            "{}",
            exposed.render()
        );
        assert!(
            exposed.render().contains("attaches to a patron       yes"),
            "{}",
            exposed.render()
        );

        // a root that carries nothing still answers all four questions
        assert_eq!(
            bare.render().lines().count(),
            exposed.render().lines().count()
        );
        assert!(
            bare.render().contains("attaches to nobody"),
            "{}",
            bare.render()
        );
    }
}

// ---------------------------------------------------------------- status

/// **What this node is, holding and attached to**, as a page or a line at a
/// time (`infra-client-requirements.md` §8.1: "what it is shown is state,
/// who is attached, what is queued, what is held").
///
/// **Every field is a count, a keyhash or a time**, which is §8.1's other
/// half: an interface handed frames would be a second parser where the
/// first one already works. Nothing here is a control, and the page says so
/// — an operator's interface "reads and never speaks for the node".
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatusView {
    /// The identity it serves under.
    pub keyhash: Keyhash,
    /// The subnet it answers in.
    pub anchor: Keyhash,
    /// Its patron, or none at a root.
    pub patron: Option<Keyhash>,
    /// Whether it runs on a delegated credential and holds no seed
    /// (design §23.3).
    pub delegated: bool,
    /// How many credentials of its run are still ahead of now, and when
    /// the run ends: an instance's, and none for a node holding its seed.
    pub credentials: Option<usize>,
    /// When the run's last credential expires.
    pub run_end: Option<u64>,
    /// Who holds a session with it, the patron included: §8.1's "who is
    /// attached".
    pub attached: Vec<Keyhash>,
    /// How many identities sit directly beneath it.
    pub subordinates: usize,
    /// Topology objects held.
    pub topology_objects: usize,
    /// Subtree acknowledgements among them.
    pub acks_held: usize,
    /// Records in its own archive.
    pub archive_records: usize,
    /// The sequence number of the endpoint record it is serving, where its
    /// operator has signed one (`infra-client-requirements.md` §4.4).
    pub endpoint_seqno: Option<u32>,
    /// The same for its anchor entry.
    pub anchor_seqno: Option<u32>,
    /// The subtree size that entry claims, where one is signed.
    pub anchor_claims: Option<u64>,
    /// The subtree this node counts beneath itself now
    /// (`rhtn_node::view::NodeView::subtree_seen`): where it differs from
    /// what the entry claims, a re-signed entry is owed (§4.4).
    pub subtree: u64,
    /// Where it serves.
    pub listen: String,
    /// Its own clock, so an operator can see a skew for themselves.
    pub now: u64,
    /// The standing acknowledgement policy (design §11.2.1), which is an
    /// act an operator takes and so is shown beside its control.
    pub acknowledging: bool,
}

impl StatusView {
    /// **Read it off a running node**, under one lock each and nowhere
    /// twice: a page showing a count from one instant beside a count from
    /// another describes a state that never existed, which is the mistake
    /// `infra-client-requirements.md` §10.1 names for authorisation and is
    /// no better here.
    pub fn of(
        node: &rhtn_node::runtime::LiveNode,
        credential: Option<&std::sync::Arc<rhtn_transport::tls::Credential>>,
        endpoint_record: Option<&std::path::Path>,
        anchor_entry: Option<&std::path::Path>,
    ) -> StatusView {
        let attached = {
            use rhtn_node::Adjacency;
            node.adjacency.peers()
        };
        let view = node.view.lock().unwrap();
        let me = view.me();
        let (credentials, run_end) = match credential {
            None => (None, None),
            Some(cred) => {
                let now = view.now();
                (
                    Some(cred.issued().iter().filter(|i| i.not_after > now).count()),
                    cred.run_end(),
                )
            }
        };
        StatusView {
            keyhash: me,
            anchor: view.anchor(),
            patron: view.patron(),
            delegated: credential.is_some(),
            credentials,
            run_end,
            attached,
            subordinates: view.table.subordinates(&me).len(),
            topology_objects: view.store.len(),
            acks_held: view.store.acks_held(),
            archive_records: view.archive.len(),
            endpoint_seqno: endpoint_record.and_then(|p| {
                let b = std::fs::read(p).ok()?;
                rhtn_node::store::EndpointRecord::parse(&b)
                    .ok()
                    .map(|r| r.seqno.counter)
            }),
            anchor_seqno: anchor_entry.and_then(|p| {
                let b = std::fs::read(p).ok()?;
                rhtn_node::resolution::AnchorEntry::parse(&b)
                    .ok()
                    .map(|e| e.seqno.counter)
            }),
            anchor_claims: anchor_entry.and_then(|p| {
                let b = std::fs::read(p).ok()?;
                rhtn_node::resolution::AnchorEntry::parse(&b)
                    .ok()
                    .map(|e| e.subtree_size)
            }),
            subtree: view.subtree_seen(),
            listen: node.addr.to_string(),
            now: view.now(),
            acknowledging: view.ack_policy.is_some(),
        }
    }

    /// The status as lines, which is what survives a terminal and a log
    /// alike — the same form the other views take.
    pub fn render(&self) -> String {
        let mut out = String::new();
        let _ = writeln!(out, "serving as   {}", hex(&self.keyhash));
        let _ = writeln!(out, "in subnet    {}", hex(&self.anchor));
        let _ = writeln!(
            out,
            "patron       {}",
            match &self.patron {
                Some(p) => hex(p),
                None => "none: this node is a root".into(),
            }
        );
        let _ = writeln!(
            out,
            "runs on      {}",
            if self.delegated {
                "a credential its operator's client signed; no seed here (design §23.3)"
            } else {
                "its own seed"
            }
        );
        if let Some(n) = self.credentials {
            let _ = writeln!(
                out,
                "run          {n} credential(s) ahead of now, ending {}",
                self.run_end.unwrap_or(0)
            );
        }
        let _ = writeln!(out, "listening on {}", self.listen);
        let _ = writeln!(out, "clock        {}", self.now);
        let _ = writeln!(out, "attached     {}", self.attached.len());
        for a in &self.attached {
            let _ = writeln!(out, "             {}", hex(a));
        }
        let _ = writeln!(out, "subordinates {}", self.subordinates);
        let _ = writeln!(
            out,
            "acknowledges {}",
            if self.acknowledging {
                "yes: every adoption beneath it, as it is stored"
            } else {
                "no"
            }
        );
        let _ = writeln!(
            out,
            "holding      {} topology object(s), {} acknowledgment(s), {} record(s)",
            self.topology_objects, self.acks_held, self.archive_records
        );
        let _ = writeln!(
            out,
            "endpoints    {}",
            match self.endpoint_seqno {
                Some(s) => format!("an operator-signed record at seqno {s}"),
                None => "none signed: nothing has told your horizon where to reach you".into(),
            }
        );
        let _ = writeln!(
            out,
            "anchor entry {}",
            match (self.anchor_seqno, self.anchor_claims) {
                (Some(s), Some(c)) => format!(
                    "operator-signed at seqno {s}, claiming a subtree of {c}; {} beneath this node now",
                    self.subtree
                ),
                (Some(s), None) => format!("operator-signed at seqno {s}"),
                _ => format!("none signed; {} beneath this node now", self.subtree),
            }
        );
        out
    }
}

/// **The administration page a node serves for its own operator**
/// (`infra-client-requirements.md` §8.3): "a node develops and serves its
/// own administration pages; a client provides the frame they are presented
/// in".
///
/// **Why the node serves it rather than the client drawing it.** §8.3:
/// third-party implementations of both roles are expected, and a surface
/// agreed between them would have to be defined universally — constraining
/// what either may build and fixing behaviour with no reason to be common.
/// Serving its own, each implementation administers itself with a surface
/// that matches its software.
///
/// **What this page may and may not carry** [corrected, 2026-10-08]. An
/// earlier note here read §8.1's "reads and never speaks for the node" as
/// forbidding any control at all. It does not: its own gloss is that the
/// interface "does not compose, sign or send anything **on the wire**",
/// OPS-011 names the prohibition exactly — "arbitrary frame composition,
/// traffic replay, signature creation or manual packet approval controls" —
/// and OPS-012 has an operator's hosting, predicates and standing policies
/// kept as **explicit management acts**, which presupposes acts. A control
/// within the node's own authority is one of those; a packet workbench is
/// what §8.1 and OPS-011 forbid.
///
/// **The controls it does carry are grants** [2026-10-09], which is
/// OPS-012's "explicit management acts" over an operator's predicates, in
/// §10.3's vocabulary. They are plain forms: §8.3 has the client provide
/// the frame, and nothing the node serves should need more of it than a
/// browser already does.
///
/// **What can never be a control is an act needing the operator's
/// *seed***: the endpoint record and the anchor entry carry their
/// signature and not the delegation's (§4.4), and the instance does not
/// hold that key (design §23.3) — those the page can only ask the client
/// for.
///
/// The client that presents this does so in a frame isolated from its keys,
/// archive and sealed captures (§8.3), because a seized node serving a
/// hostile page must reach nothing on the device that still holds the seed
/// (design §18.1, §23.3) — **that isolation is the client's to provide and
/// nothing here can assert it**.
pub fn page(
    status: &StatusView,
    exposure: &ExposureView,
    resources: &[ResourceView],
    showing: Option<&Keyhash>,
) -> String {
    let mut out = String::new();
    let _ = write!(
        out,
        "<!DOCTYPE html>\n<html lang=\"en\"><head><meta charset=\"utf-8\">\n\
         <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n\
         <title>{} · rhtnd</title>\n<style>\n\
         :root {{ color-scheme: light dark;\n\
           --bg: #f6f7fa; --card: #ffffff; --ink: #1a1b1e; --sub: #525866;\n\
           --rule: rgba(26,27,30,.14); --accent: #c37c00; --btn-bg: rgba(195,124,0,.10) }}\n\
         @media (prefers-color-scheme: dark) {{ :root {{\n\
           --bg: #15171b; --card: #1e2127; --ink: #e8eaef; --sub: #9aa2b1;\n\
           --rule: rgba(255,255,255,.12); --accent: #d49428; --btn-bg: rgba(212,148,40,.14) }} }}\n\
         * {{ box-sizing: border-box }}\n\
         body {{ font: 15px/1.55 system-ui, -apple-system, sans-serif; margin: 0;\n\
                padding: 1.1rem 1rem 2rem; max-width: 48rem; background: var(--bg);\n\
                color: var(--ink) }}\n\
         h1 {{ font-size: 1.15rem; margin: 0 0 .2rem; letter-spacing: -.01em }}\n\
         h2 {{ font-size: .82rem; text-transform: uppercase; letter-spacing: .06em;\n\
               color: var(--sub); margin: 1.4rem 0 .45rem }}\n\
         p.sub {{ margin: 0 0 .9rem; color: var(--sub); font-size: .9rem }}\n\
         pre {{ margin: 0; padding: .85rem .95rem; overflow-x: auto;\n\
               background: var(--card); border: 1px solid var(--rule); border-radius: 10px;\n\
               font: 12.5px/1.55 ui-monospace, SFMono-Regular, monospace; white-space: pre-wrap;\n\
               word-break: break-word }}\n\
         footer {{ margin-top: 2rem; padding-top: .9rem; border-top: 1px solid var(--rule);\n\
                  color: var(--sub); font-size: .82rem }}\n\
         h3 {{ font-size: .95rem; margin: 0 0 .25rem }}\n\
         a {{ color: var(--accent) }}\n\
         .ctrl {{ background: var(--card); border: 1px solid var(--rule); border-radius: 10px;\n\
                 padding: .85rem .95rem; margin: .55rem 0 }}\n\
         .ctrl p.sub {{ margin: 0 0 .6rem; font-size: .88rem }}\n\
         details {{ margin-top: 1.1rem }}\n\
         details > summary {{ cursor: pointer; font-weight: 600; font-size: .88rem;\n\
                             color: var(--sub); padding: .35rem 0; user-select: none }}\n\
         a.act {{ display: inline-block; margin: .25rem .45rem .1rem 0;\n\
               padding: .45rem .85rem; font-size: .88rem; font-weight: 600;\n\
               text-decoration: none; color: var(--ink); background: var(--btn-bg);\n\
               border: 1px solid var(--accent); border-radius: 8px }}\n\
         div.act {{ display: flex; flex-wrap: wrap; gap: .45rem;\n\
               align-items: center; margin-top: .35rem }}\n\
         nav {{ display: flex; flex-wrap: wrap; gap: .45rem; margin: 0 0 1rem;\n\
               padding-bottom: .75rem; border-bottom: 1px solid var(--rule) }}\n\
         nav a {{ padding: .35rem .75rem; border-radius: 999px; text-decoration: none;\n\
                 font-size: .88rem; color: var(--sub); background: var(--card);\n\
                 border: 1px solid var(--rule) }}\n\
         nav a.on {{ font-weight: 600; color: var(--ink); border-color: var(--accent);\n\
                    background: var(--btn-bg) }}\n\
         </style></head><body>\n",
        &hex(&status.keyhash)[..16]
    );
    let _ = write!(
        out,
        "<h1>{}</h1>\n<p class=\"sub\">{}</p>\n",
        &hex(&status.keyhash)[..16],
        if status.delegated {
            "a delegated node: it runs on a credential its operator's client signed, and holds no seed"
        } else {
            "a node holding its own seed"
        }
    );
    let _ = write!(out, "{}", tabs(resources, showing));
    match showing.and_then(|k| resources.iter().find(|r| r.resource == *k)) {
        Some(r) => {
            let _ = write!(out, "{}", r.render_html());
        }
        None => {
            let _ = write!(
                out,
                "<h2>State</h2>\n<pre>{}</pre>\n",
                escape(&status.render())
            );
            let _ = write!(
                out,
                "<h2>What this exposes the identities below it to</h2>\n<pre>{}</pre>\n",
                escape(&exposure.render())
            );
            let _ = write!(out, "{}", owed(status));
            let _ = write!(out, "{}", node_controls(status));
        }
    }
    let _ = write!(
        out,
        "<footer>Changes triggered from this page are confirmed natively by your client before \
         being sent. Endpoint records and anchor entries are signed by your identity key on your \
         device and never leave it.</footer>\n</body></html>\n"
    );
    out
}

/// **One resource bound here**, as its tab shows it
/// (`infra-client-requirements.md` §10.6, §10.7).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResourceView {
    /// The resource's identity.
    pub resource: Keyhash,
    /// Who owns it.
    pub owner: Keyhash,
    /// The authority its backend is addressed by.
    pub authority: String,
    /// The friendly display name set at install time, if any.
    pub name: Option<String>,
    /// Whether this node runs the backend or brokers to one elsewhere:
    /// §10.6 has the two shown apart, since they expose a subordinate to
    /// different parties.
    pub hosted: bool,
    /// The roles the package declared, each with whether any grant
    /// reaches it: `resource-requirements.md` §7 wants the unbound ones
    /// visible, so that *"you installed this and have not decided who may
    /// use it"* is on the page rather than silent.
    pub roles: Vec<(String, bool)>,
    /// What the operator granted, in the predicate language
    /// (`rhtn_node::grant::Grant`), as the operator would read it back.
    pub grants: Vec<String>,
    /// The grants the package shipped ready-made: a name, a label, what
    /// it would grant, and **how many members it would reach now**
    /// (`rhtn_node::grant::Template`, §10.4's population made explicit).
    /// **Offered, not applied** — §10.4 has shrink-wrapping mean trusting
    /// the author's judgment about access, which is the operator's to
    /// give.
    pub templates: Vec<(String, String, String, usize)>,
    /// Each member with a row here, the roles it holds, and whether the
    /// row came from the standing grant rather than from the operator.
    pub rows: Vec<(Keyhash, Vec<String>, bool)>,
    /// Hosted sessions open against it.
    pub sessions: usize,
    /// Requests answered under the package's `requests_per_minute` budget
    /// rather than handed off since this node started: the one exceeded,
    /// named here (`infra-client-requirements.md` §9.3).
    pub throttled: u64,
    /// What its package declared it can be asked to do
    /// (`rhtn_node::resources::Operation`).
    pub admin: Vec<rhtn_node::resources::Operation>,
    /// **Whether its storage was sealed at installation, and whether it is
    /// open** (`infra-client-requirements.md` §9.4): absent for one that
    /// was not, and a closed one shown as waiting for its operator.
    pub sealed: Option<bool>,
    /// Its side of the directive plane, where the node has one for it
    /// ([`FederationView`]).
    pub federation: Option<FederationView>,
    /// Container image digest and loopback port when this resource was
    /// installed as a managed package through the node's surface (enables
    /// the in-place `Upgrade package` control on the package's admin tab).
    pub installed_package: Option<(String, u16)>,
}

/// **An instance's federation, as the operator's page shows it**
/// (`rhtn_node::federation`; `resource-design/federation-model.md`): the
/// relationships the operator configured, every record the instance has
/// been handed and whether it stands, and the counts that say whether
/// the plane is moving — waiting for the resource, pending for an
/// instance elsewhere, in conflict, dropped. The legibility floor's
/// operator half: what was pushed here and from whom is on the page;
/// what the members see of it is the application's to show.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FederationView {
    /// The patron's instance.
    pub patron: Option<Keyhash>,
    /// The subordinates' instances.
    pub subordinates: Vec<Keyhash>,
    /// Named kin groups.
    pub kin: Vec<(String, Vec<Keyhash>)>,
    /// Each record held: origin, record id, revision, and whether live.
    pub held: Vec<(Keyhash, String, u64, bool)>,
    /// Envelopes waiting for the resource to take them.
    pub waiting: usize,
    /// Envelopes emitted for an instance this node does not host.
    pub pending: usize,
    /// Conflicts seen.
    pub conflicts: usize,
    /// Work this plane stopped carrying: declined to exhaustion, or
    /// revoked because the relationship it travelled under is gone.
    pub stopped: usize,
    /// **Whether what this node takes is written where a restart finds
    /// it** (`rhtn_node::federation::Custody`): without it a `2xx` to a
    /// sending node promises nothing across a restart, and an operator
    /// reading this page is the one who can fix that.
    pub custody: bool,
}

impl FederationView {
    fn render_html(&self, resource: &Keyhash) -> String {
        let mut out = String::from("<h2>Federation</h2>\n<pre>");
        let _ = writeln!(
            out,
            "patron        {}",
            self.patron
                .map_or("none configured".to_string(), |k| hex(&k))
        );
        let _ = writeln!(
            out,
            "subordinates  {}",
            if self.subordinates.is_empty() {
                "none configured".to_string()
            } else {
                self.subordinates
                    .iter()
                    .map(hex)
                    .collect::<Vec<_>>()
                    .join(", ")
            }
        );
        for (name, members) in &self.kin {
            let _ = writeln!(
                out,
                "kin {:<9} {}",
                escape(name),
                members.iter().map(hex).collect::<Vec<_>>().join(", ")
            );
        }
        let _ = writeln!(
            out,
            "waiting {}  pending elsewhere {}  conflicts {}  stopped {}",
            self.waiting, self.pending, self.conflicts, self.stopped
        );
        let _ = writeln!(
            out,
            "custody       {}",
            if self.custody {
                "kept where a restart finds it"
            } else {
                "IN MEMORY: a restart loses what has not been handed on. Configure `[federation] store`"
            }
        );
        out.push_str("</pre>\n");
        if self.held.is_empty() {
            out.push_str("<pre>nothing has been handed to this instance</pre>\n");
        } else {
            out.push_str("<pre>");
            for (o, r, rev, live) in &self.held {
                let _ = writeln!(
                    out,
                    "{} {:<40} rev {:<6} {}",
                    &hex(o)[..16],
                    escape(r),
                    rev,
                    if *live { "live" } else { "withdrawn" }
                );
            }
            out.push_str("</pre>\n");
        }
        let _ = writeln!(
            out,
            "<p class=\"sub\">The plane as JSON, pending envelopes included: \
             <code>GET /node/resource/{0}/federation</code>. Deliver an envelope from a related \
             instance: <code>PUT /node/resource/{0}/envelope</code>. Run a pass now: \
             <code>POST /node/resource/{0}/federate</code>.</p>",
            hex(resource)
        );
        out
    }
}

impl ResourceView {
    /// The tab's body.
    fn render_html(&self) -> String {
        let mut out = String::new();
        let _ = write!(
            out,
            "<h2>{}</h2>\n<pre>resource  {}\nowner     {}\nhosting   {}\nsessions  {}\nthrottled {}\nroles     {}{}</pre>\n",
            escape(&self.authority),
            hex(&self.resource),
            hex(&self.owner),
            if self.hosted {
                "this node runs the backend"
            } else {
                "brokered: the traffic goes to a backend elsewhere"
            },
            self.sessions,
            self.throttled,
            escape(
                &self
                    .roles
                    .iter()
                    .map(|(r, bound)| if *bound {
                        r.clone()
                    } else {
                        format!("{r} (nobody)")
                    })
                    .collect::<Vec<String>>()
                    .join(", ")
            ),
            match self.sealed {
                None => "",
                Some(true) => "\nsealed    open",
                Some(false) => "\nsealed    closed: waiting for its operator's device",
            }
        );
        out.push_str("<h2>Who may reach it</h2>\n");
        if self.grants.is_empty() {
            out.push_str("<pre>nothing is granted here</pre>\n");
        }
        let who = hex(&self.resource);
        for g in &self.grants {
            let _ = writeln!(out, "<pre>{}</pre>", escape(g));
            // **a grant is named by what it says** [author, 2026-11-28],
            // not by where it stands in this list, which moves when one
            // before it is withdrawn
            let hints = [("resource", who.as_str()), ("grant", g.as_str())];
            out.push_str("<div class=\"act\">");
            out.push_str(&control("grant-drop", "Withdraw", &hints));
            out.push_str(&control("grant-narrow", "Narrow", &hints));
            out.push_str("</div>\n");
        }
        if self.roles.is_empty() {
            out.push_str(
                "<p class=\"sub\">This package declares no role, so a grant here carries \
                 none: reaching the resource is the whole of it.</p>\n",
            );
        }
        out.push_str(&control(
            "grant",
            "Grant access",
            &[("resource", who.as_str())],
        ));
        if self.rows.is_empty() {
            out.push_str("<pre>no member holds a row here</pre>\n");
        } else {
            let mut body = String::new();
            for (member, roles, derived) in &self.rows {
                let _ = writeln!(
                    body,
                    "{}  {}{}",
                    hex(member),
                    roles.join(", "),
                    if *derived { "   (from a grant)" } else { "" }
                );
            }
            let _ = writeln!(out, "<pre>{}</pre>", escape(&body));
        }
        out.push_str(&self.render_templates());
        if let Some(f) = &self.federation {
            out.push_str(&f.render_html(&self.resource));
        }
        out.push_str(&self.render_admin());
        out.push_str(&self.render_upgrade());
        out.push_str(&self.render_advanced());
        out.push_str(
            "<p class=\"sub\">Grants take effect immediately and persist across restarts in \
             this node&#39;s access table.</p>\n",
        );
        out
    }

    /// In-place upgrade control for managed resource packages, bouncing to
    /// `rhtn-act:install` with the existing resource identity, authority, port,
    /// image, and display name so clients launch their upgrade flow (and
    /// third-party clients fall back to the declared `install` act pre-filled).
    fn render_upgrade(&self) -> String {
        let Some((image, port)) = &self.installed_package else {
            return String::new();
        };
        let who = hex(&self.resource);
        let port_str = port.to_string();
        let mut hints: Vec<(&str, &str)> = vec![
            ("resource", who.as_str()),
            ("authority", self.authority.as_str()),
            ("port", port_str.as_str()),
            ("image", image.as_str()),
        ];
        if let Some(name) = self.name.as_deref().filter(|n| !n.is_empty()) {
            hints.push(("name", name));
        }
        let mut out = String::from(
            "<h2>Package updates</h2>\n\
             <div class=\"ctrl\"><h3>Upgrade package</h3>\
             <p class=\"sub\">Install a newer version of this package in place while preserving \
             its resource identity, permissions, and storage.</p>",
        );
        out.push_str(&control("install", "Upgrade package", &hints));
        out.push_str("</div>\n");
        out
    }

    /// Advanced lifecycle and federation controls for this resource, tucked
    /// behind an expandable `<details><summary>Advanced options</summary>`.
    fn render_advanced(&self) -> String {
        let who = hex(&self.resource);
        let hint = [("resource", who.as_str())];
        let mut out = String::from("<details><summary>Advanced options</summary>\n");
        if self.hosted {
            out.push_str(
                "<div class=\"ctrl\"><h3>Container logs</h3>\
                 <p class=\"sub\">Read recent log output from this package&#39;s container.</p>",
            );
            out.push_str(&control("logs", "View logs", &hint));
            out.push_str("</div>\n");
        }
        out.push_str(
            "<div class=\"ctrl\"><h3>Federation relationships</h3>\
             <p class=\"sub\">Link or unlink related instances on other nodes.</p>\
             <div class=\"act\">",
        );
        out.push_str(&control("relate", "Add relationship", &hint));
        out.push_str(&control("unrelate", "Remove relationship", &hint));
        out.push_str("</div></div>\n");
        if self.hosted {
            out.push_str(
                "<div class=\"ctrl\"><h3>Remove package</h3>\
                 <p class=\"sub\">Stop the container and remove this package from the node. \
                 Storage and grants remain on disk until purged.</p>",
            );
            out.push_str(&control("remove", "Remove package", &hint));
            out.push_str("</div>\n");
        }
        out.push_str("</details>\n");
        out
    }
}

impl ResourceView {
    /// **The grants the package shipped**, printed in the same vocabulary
    /// an operator's own grant prints in, which is §10.4's requirement
    /// exactly: legible "before the click, in the vocabulary they use
    /// elsewhere". Taking one is the operator's act and nothing here takes
    /// it for them.
    fn render_templates(&self) -> String {
        if self.templates.is_empty() {
            return String::new();
        }
        let mut out = String::from("<h2>Suggested access templates</h2>\n");
        let who = hex(&self.resource);
        for (name, label, grant, reach) in &self.templates {
            let _ = writeln!(
                out,
                "<div class=\"ctrl\"><pre>{}</pre>",
                escape(&format!(
                    "{name}  {label}\n  grants {grant}\n  reaching {reach} member(s) as the \
                     horizon is now"
                ))
            );
            out.push_str(&control(
                "grant-template",
                "Apply grant",
                &[("resource", who.as_str()), ("name", name)],
            ));
            out.push_str("</div>\n");
        }
        out.push_str(
            "<p class=\"sub\">Templates are suggested by the package and never applied \
             automatically.</p>\n",
        );
        out
    }

    fn render_admin(&self) -> String {
        use rhtn_node::resources::Kind;
        if self.admin.is_empty() {
            return String::new();
        }
        let mut out = String::from("<h2>Package operations</h2>\n");
        for op in &self.admin {
            out.push_str("<div class=\"ctrl\">");
            let _ = writeln!(out, "<h3>{}</h3>", escape(&op.label));
            if !op.help.is_empty() {
                let _ = writeln!(out, "<p class=\"sub\">{}</p>", escape(&op.help));
            }
            let mut says = String::new();
            for p in &op.parameters {
                let what = match &p.kind {
                    Kind::Flag => "on or off".to_string(),
                    Kind::Number { low, high } => format!("a number, {low} to {high}"),
                    Kind::Text { max } => format!("text, at most {max} characters"),
                    Kind::Choice { of } => format!("one of: {}", of.join(", ")),
                    Kind::Several { of } => format!("any of: {}", of.join(", ")),
                    Kind::Keyhash => "a keyhash".to_string(),
                    Kind::Member => "a member".to_string(),
                    Kind::Expiry => "when it lapses, or never".to_string(),
                };
                let _ = writeln!(says, "{}  {}  ({what})", p.name, p.label);
            }
            if says.is_empty() {
                says.push_str("takes nothing\n");
            }
            let _ = writeln!(out, "<pre>{}</pre></div>", escape(&says));
        }
        out
    }
}

/// **The scheme a control on this page bounces an act back to the client
/// through** [author, 2026-11-02].
///
/// A form in a frame cannot reach this surface ([`crate::acts`]), so the
/// page does not carry one: each act is a link in this scheme, which the client's frame
/// recognises as *not this instance's origin* and takes rather than
/// follows. The client then draws the act's declared fields, asks the
/// person, supplies what [`crate::acts::Brings`] names, and makes one
/// invocation.
///
/// **What rides in the link is a hint and never an instruction.** The
/// query pre-fills what the operator is already looking at — the resource
/// of the tab they are on, the place in the list of the grant beside the
/// button — so they are not asked to retype a keyhash they can see. But
/// **this page comes from the node**, and a seized node is a case this
/// design plans for (design §18.1): the client must treat every value
/// here as text to put in a field the person confirms, never as an act to
/// perform. A page that could make an act happen would be a page that
/// could grant itself a role.
pub const ACT_SCHEME: &str = "rhtn-act";

/// One control: the act's name, what the operator reads, and the hints.
fn control(name: &str, label: &str, hints: &[(&str, &str)]) -> String {
    let mut target = format!("{ACT_SCHEME}:{name}");
    for (i, (k, v)) in hints.iter().enumerate() {
        let _ = write!(
            target,
            "{}{}={}",
            if i == 0 { '?' } else { '&' },
            k,
            escape_query(v)
        );
    }
    format!(
        "<a class=\"act\" href=\"{}\">{}</a>\n",
        escape(&target),
        escape(label)
    )
}

/// Percent-escaping for a hint's value, which is a keyhash or a number
/// today and is escaped anyway: a renderer that relies on what its inputs
/// happen to contain is one new field away from being wrong.
fn escape_query(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                (b as char).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}

/// The tab strip: the node itself, then one per resource bound here.
fn tabs(resources: &[ResourceView], showing: Option<&Keyhash>) -> String {
    let mut out = String::from("<nav>");
    let on = |yes: bool| if yes { " class=\"on\"" } else { "" };
    let _ = write!(out, "<a href=\"/\"{}>The node</a>", on(showing.is_none()));
    for r in resources {
        let _ = write!(
            out,
            " <a href=\"/?resource={}\"{}>{}</a>",
            hex(&r.resource),
            on(showing == Some(&r.resource)),
            escape(&r.authority)
        );
    }
    out.push_str("</nav>\n");
    out
}

/// **What this node cannot do for itself** (`infra-client-requirements.md`
/// §4.4): the two records carry its operator's signature and not its
/// delegation's, so where one is missing the page says so rather than
/// offering a control that could not work.
fn owed(status: &StatusView) -> String {
    let mut want = Vec::new();
    if status.endpoint_seqno.is_none() {
        want.push(
            "an <strong>endpoint record</strong>, without which nothing has told your horizon \
             where to reach this node",
        );
    }
    if status.anchor_seqno.is_none() {
        want.push("an <strong>anchor entry</strong>");
    }
    let restate = match status.anchor_claims {
        Some(c) if c != status.subtree => Some(format!(
            "a <strong>re-signed anchor entry</strong>, since it claims a subtree of {c} and \
             {} are beneath this node now",
            status.subtree
        )),
        _ => None,
    };
    if let Some(r) = &restate {
        want.push(r);
    }
    if want.is_empty() {
        return String::new();
    }
    format!(
        "<h2>Pending from your device</h2>\n<p class=\"sub\">This node is waiting for {}. \
         These records are signed by your identity key on your device and sent automatically \
         when your client connects.</p>\n",
        want.join(" and ")
    )
}

/// Human-friendly button label for a node control on the administration page.
fn control_label(name: &str, acknowledging: bool) -> &'static str {
    match name {
        "upgrade" => "Upgrade node",
        "running" => "Check running packages",
        "acknowledge" if acknowledging => "Turn off countersigning",
        "acknowledge" => "Turn on countersigning",
        "reload" => "Reload hosting file",
        "stop" => "Stop node",
        "emoji-add" => "Add custom emoji",
        "emoji-remove" => "Remove custom emoji",
        _ => "Open",
    }
}

/// **The controls this node exposes on its administration page.**
///
/// Functions handled natively by the light client (`move`, `runner-refresh`,
/// and `install` via the in-app Resource Store) stay declared on `GET /node/acts`
/// so clients can invoke them, and are omitted from this page to avoid
/// duplicating client-managed workflows.
fn node_controls(status: &StatusView) -> String {
    let mut out = String::from("<h2>Node controls</h2>\n");
    let is_advanced = |a: &crate::acts::Act| {
        a.tier == crate::acts::Tier::Advanced
            || matches!(a.operation.name.as_str(), "emoji-add" | "emoji-remove")
    };
    let mut acts: Vec<crate::acts::Act> = crate::acts::node_acts(status.acknowledging)
        .into_iter()
        .filter(|a| {
            !matches!(
                a.operation.name.as_str(),
                "move" | "runner-refresh" | "install"
            )
        })
        .collect();
    acts.sort_by_key(&is_advanced);
    let mut folded = false;
    for a in acts {
        if is_advanced(&a) && !folded {
            out.push_str("<details><summary>Advanced options</summary>\n");
            folded = true;
        }
        out.push_str("<div class=\"ctrl\">");
        let _ = writeln!(out, "<h3>{}</h3>", escape(&a.operation.label));
        if !a.operation.help.is_empty() {
            let _ = writeln!(out, "<p class=\"sub\">{}</p>", escape(&a.operation.help));
        }
        // the upgrade's image is suggested rather than typed: a hint the
        // operator confirms, never an action the page performs itself
        let hints: &[(&str, &str)] = if a.operation.name == "upgrade" {
            &[("image", crate::acts::NODE_IMAGE_HINT)]
        } else {
            &[]
        };
        out.push_str(&control(
            &a.operation.name,
            control_label(&a.operation.name, status.acknowledging),
            hints,
        ));
        out.push_str("</div>\n");
    }
    if folded {
        out.push_str("</details>\n");
    }
    out
}

/// The five characters that would otherwise close a tag or an attribute.
/// **Everything on the page goes through this**, counts included: a keyhash
/// cannot carry one of them today, and a renderer that relies on what its
/// inputs happen to contain is one new field away from being wrong.
fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(c),
        }
    }
    out
}

/// **The page an instance serves before it is enrolled**: what it is
/// waiting for, and the public half an operator's client signs over.
///
/// An operator who opens the surface on a fresh instance should read why it
/// is not serving rather than an empty table, and the one thing they need
/// from it is the key — so the key is the page.
pub fn waiting_page(
    transport_public: &str,
    credentials: usize,
    endpoint_record: &str,
    anchor_entry: &str,
) -> String {
    format!(
        "<!DOCTYPE html>\n<html lang=\"en\"><head><meta charset=\"utf-8\">\n\
         <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n\
         <title>waiting for a run · rhtnd</title>\n<style>\n\
         :root {{ color-scheme: light dark }}\n\
         body {{ font: 15px/1.5 system-ui, sans-serif; margin: 0; padding: 1.5rem;\n\
                max-width: 48rem }}\n\
         h1 {{ font-size: 1.1rem; margin: 0 0 .25rem }}\n\
         p.sub {{ margin: 0 0 1rem; opacity: .7 }}\n\
         pre {{ margin: 0; padding: .6rem .8rem; overflow-x: auto;\n\
               background: rgba(127,127,127,.12); border-radius: 4px;\n\
               font: 13px/1.5 ui-monospace, monospace; white-space: pre-wrap;\n\
               word-break: break-all }}\n\
         footer {{ margin-top: 2rem; opacity: .7; font-size: .85rem }}\n\
         </style></head><body>\n\
         <h1>Not serving yet</h1>\n\
         <p class=\"sub\">This instance has minted a transport key and is waiting for the run \
         its operator&#39;s client signs over it.</p>\n\
         <pre>transport key   {}\n\
         credentials     {credentials}\n\
         endpoint record {}\n\
         anchor entry    {}</pre>\n\
         <footer>Sign a run over that key and PUT it to <code>/node/run</code>; the two records \
         go to <code>/node/endpoint-record</code> and <code>/node/anchor-entry</code> first, \
         because taking the run is what ends this wait \
         (<code>infra-client-requirements.md</code> §4.4, §7).</footer>\n\
         </body></html>\n",
        escape(transport_public),
        escape(endpoint_record),
        escape(anchor_entry),
    )
}

#[cfg(test)]
mod tab_tests {
    use super::*;

    #[test]
    fn nav_tabs_separate_node_and_resource_links() {
        let view = |byte: u8, auth: &str| ResourceView {
            resource: [byte; 32],
            authority: auth.into(),
            name: None,
            owner: [0; 32],
            hosted: true,
            roles: vec![],
            grants: vec![],
            templates: vec![],
            rows: vec![],
            sessions: 0,
            throttled: 0,
            admin: vec![],
            sealed: None,
            federation: None,
            installed_package: None,
        };
        let html = tabs(
            &[view(1, "testapp.internal"), view(2, "stream.internal")],
            None,
        );
        assert!(
            html.contains(">The node</a> <a "),
            "links must be separated: {html}"
        );
        assert!(
            html.contains(">testapp.internal</a> <a "),
            "resource links must be separated: {html}"
        );
    }

    #[test]
    fn node_controls_omit_client_migrated_flows_and_act_jargon() {
        let status = StatusView {
            keyhash: [1u8; 32],
            anchor: [2u8; 32],
            patron: None,
            delegated: true,
            credentials: Some(5),
            run_end: Some(1_800_000_000),
            attached: vec![],
            subordinates: 0,
            topology_objects: 0,
            acks_held: 0,
            archive_records: 0,
            endpoint_seqno: Some(1),
            anchor_seqno: Some(1),
            anchor_claims: Some(0),
            subtree: 0,
            listen: "0.0.0.0:7431".into(),
            now: 1_799_900_000,
            acknowledging: false,
        };
        let html = node_controls(&status);
        assert!(html.contains("<h2>Node controls</h2>"), "{html}");
        assert!(html.contains("rhtn-act:upgrade"), "{html}");
        assert!(html.contains("rhtn-act:acknowledge"), "{html}");
        assert!(html.contains("Upgrade node"), "{html}");
        assert!(
            html.contains("<details><summary>Advanced options</summary>"),
            "{html}"
        );
        assert!(
            !html.contains("rhtn-act:install"),
            "install moved to client Resource Store: {html}"
        );
        assert!(!html.contains("rhtn-act:move"), "{html}");
        assert!(!html.contains("rhtn-act:runner-refresh"), "{html}");
        assert!(!html.contains("Make this act"), "{html}");
        assert!(!html.contains("<h2>Acts</h2>"), "{html}");
    }

    #[test]
    fn resource_tab_shows_upgrade_control_for_installed_packages_only() {
        let mut v = ResourceView {
            resource: [0xabu8; 32],
            authority: "academy.internal".into(),
            name: Some("Academy".into()),
            owner: [0; 32],
            hosted: true,
            roles: vec![],
            grants: vec![],
            templates: vec![],
            rows: vec![],
            sessions: 0,
            throttled: 0,
            admin: vec![],
            sealed: None,
            federation: None,
            installed_package: None,
        };
        let without = v.render_html();
        assert!(!without.contains("Upgrade package"), "{without}");

        v.installed_package = Some(("docker.io/sarcina/fn-academy@sha256:abcd".into(), 7460));
        let with = v.render_html();
        assert!(with.contains("Upgrade package"), "{with}");
        assert!(with.contains("rhtn-act:install?resource="), "{with}");
        assert!(with.contains("authority=academy.internal"), "{with}");
        assert!(with.contains("port=7460"), "{with}");
        assert!(with.contains("name=Academy"), "{with}");
    }
}
