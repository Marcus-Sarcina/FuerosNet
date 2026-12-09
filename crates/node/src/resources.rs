//! The gateway (`wire-format.md` §11; `resource-requirements.md` §1 to
//! §3; `infra-client-requirements.md` §9, §10): a resource behind the
//! node, reached by a request the node evaluates in the normative order
//! from one snapshot, answered with the one code that step yields, and
//! handed on once as a credential the resource reads.  The role table is
//! materialised per resource and consulted by lookup; a row change ends
//! the hosted session and nothing else.

use crate::Keyhash;
use crate::catalog::CatalogService;
use crate::grant::{Grant, GrantError, Standing, Template};
use crate::http::{self, Credential, pairwise_principal};
use rhtn_archive::catalog::*;
use rhtn_archive::topology::Table;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

/// A row carries at most this many roles (`resource-requirements.md` §3).
pub const MAX_ROLES: usize = 64;

/// What a hosted package is to the gateway: a place to hand one message
/// and read one back, and whether it is running.
pub trait Backend: Send + Sync {
    /// Answer one request to this resource.
    fn handle(&self, message: &[u8]) -> Result<Vec<u8>, String>;
    /// Whether the backend is up.
    fn running(&self) -> bool;
}

/// A resource bound at this node: its owner, the authority the backend is
/// addressed by, the backend where the node carries the traffic and none
/// where it brokers, and what the package declared.
///
/// **The declarations are the manifest itself** rather than fields copied
/// out of it [2026-10-08]: roles, administrative operations and templates
/// are one object with one set of bounds, checked once at admission, and a
/// binding that held its own copies would be a second place for them to
/// drift. A brokered resource (§10.6, no backend) carries what its
/// operator configured for it in the same shape, since nothing downstream
/// cares which of the two wrote it.
pub struct Binding {
    /// Who owns the resource.
    pub owner: Keyhash,
    /// The authority its backend is addressed by.
    pub authority: String,
    /// **The name it was installed under**, where its operator gave one
    /// [author, 2026-11-26]: what the catalog page shows it by where no
    /// entry names it (`wire-format.md` §6.9 field 3). Display only.
    pub name: Option<String>,
    /// The backend where this node carries the traffic; `None` where it
    /// brokers and the traffic goes elsewhere.
    pub backend: Option<Arc<dyn Backend>>,
    /// What the package declared ([`Manifest`]).
    pub declared: Manifest,
}

/// One member's row for one resource: application roles, and whether
/// `connect` is granted.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Row {
    /// The application roles the member holds.
    pub roles: BTreeSet<String>,
    /// Whether `connect` is granted.
    pub connect: bool,
}

/// Why a row could not be made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RowError {
    /// Wider than a header could carry: refused at configuration.
    TooWide(usize),
    /// A role the package did not declare.
    Undeclared(String),
    /// A name reserved for the node's own evaluation
    /// (`resource-requirements.md` §3).
    Reserved(String),
    /// No resource is bound here under that identity.
    NoSuchResource,
    /// More grants on one resource than the node will hold.
    TooManyGrants(usize),
    /// A grant the node will not hold ([`crate::grant::GrantError`]).
    BadGrant(GrantError),
}

impl std::fmt::Display for RowError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            RowError::TooWide(n) => {
                write!(f, "a row carries at most {MAX_ROLES} roles, not {n}")
            }
            RowError::Undeclared(r) => write!(f, "`{r}` is not a role this package declared"),
            RowError::Reserved(r) => {
                write!(f, "`{r}` is reserved for the node's own evaluation")
            }
            RowError::NoSuchResource => write!(f, "no resource is bound under that identity"),
            RowError::TooManyGrants(n) => write!(
                f,
                "at most {} grants on one resource, not {n}",
                crate::grant::MAX_GRANTS
            ),
            RowError::BadGrant(e) => write!(f, "{e}"),
        }
    }
}

/// The gateway's state.
#[derive(Default)]
pub struct Gateway {
    bindings: BTreeMap<Keyhash, Binding>,
    /// The grants an operator wrote, by resource: the predicates whose
    /// expansion writes rows (`infra-client-requirements.md` §10.2).
    grants: BTreeMap<Keyhash, Vec<Grant>>,
    rows: BTreeMap<(Keyhash, Keyhash), Row>,
    /// Rows this gateway wrote by expanding a standing grant, as against
    /// ones the operator set for a named member.
    ///
    /// **A standing grant is a floor under the table, not an overwrite**,
    /// so the two must be told apart: a change to the grant rewrites what
    /// the grant produced and leaves the operator's own entries where they
    /// are.  Without the distinction a grant narrowed to nothing left
    /// every row it had written standing as if each were an individual
    /// decision (`infra-client-requirements.md` §10.2).
    derived: BTreeSet<(Keyhash, Keyhash)>,
    /// Hosted sessions: the identifier under which a resource sees a
    /// principal, minted per (member, resource).
    sessions: BTreeMap<(Keyhash, Keyhash), [u8; 16]>,
    /// When the expiry pass last looked ([`Gateway::lapsed`]), so a grant's
    /// expiry is acted on once, on the first pass at or after it.
    passed: u64,
    /// Handoffs attempted per resource, for a test to count.
    pub attempts: BTreeMap<Keyhash, u64>,
    /// The minute each resource is in and the requests handed off in it,
    /// for the package's `requests_per_minute` ([`Budget`]).
    minutes: BTreeMap<Keyhash, (u64, u64)>,
    /// Requests answered under that budget rather than handed off, per
    /// resource: what the operator's surface names as the one exceeded
    /// (`infra-client-requirements.md` §9.3).
    throttled: BTreeMap<Keyhash, u64>,
    /// **What each resource counts as waiting for each member**, the
    /// latest it said and nothing before it (`resource-requirements.md`
    /// §3.3) [author, 2026-11-23]: the count and its one line, by
    /// (resource, member). Held in memory: a restart forgets them, and a
    /// resource says them again when it is next told its relationships.
    notices: BTreeMap<(Keyhash, Keyhash), (u32, Option<String>)>,
}

/// **Why a resource's notice was not taken** (`resource-requirements.md`
/// §3.3).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NoticeRefused {
    /// No member granted that resource here goes by that principal.
    NoOne,
    /// The line is empty, longer than 128 bytes, or more than one line.
    Line,
}

impl std::fmt::Display for NoticeRefused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            NoticeRefused::NoOne => "no member granted this resource here goes by that principal",
            NoticeRefused::Line => "a line is 1 to 128 bytes of text on one line",
        })
    }
}

/// One granted member visible to a package that imported `rhtn/1:members`
/// (`infra-client-requirements.md` §9.3, `resource-requirements.md` §3.3).
///
/// Identified solely by its pairwise principal (`design` §11.0.2), never by
/// raw network keyhash, so cross-resource unlinkability holds and every
/// returned principal works directly with `rhtn-notices`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GrantedMember {
    /// Pairwise principal `SHA-256("rhtn/1:pairwise" || resource || user)`.
    pub principal: [u8; 32],
    /// Application roles the member currently holds on this resource.
    pub roles: Vec<String>,
    /// Published display alias if the node holds one for this member.
    pub alias: Option<String>,
}

impl Gateway {
    /// **Every in-horizon member currently holding `connect` on `resource`**,
    /// identified by pairwise principal (`design` §11.0.2), with their
    /// materialised roles and optional display alias.
    ///
    /// Refused unless `resource` is bound and its manifest declared
    /// `rhtn/1:members` in `imports`. Returned sorted by pairwise principal so
    /// the order itself never reveals raw network keyhash ordering.
    pub fn granted_members(
        &self,
        resource: &Keyhash,
        alias_of: impl Fn(&Keyhash) -> Option<String>,
    ) -> Result<Vec<GrantedMember>, &'static str> {
        let Some(b) = self.bindings.get(resource) else {
            return Err("no such resource");
        };
        if !b.declared.imports.iter().any(|i| i == "rhtn/1:members") {
            return Err("this package did not import rhtn/1:members");
        }
        let mut out: Vec<GrantedMember> = self
            .rows
            .iter()
            .filter(|((r, _), row)| r == resource && row.connect)
            .map(|((_, member), row)| GrantedMember {
                principal: pairwise_principal(resource, member),
                roles: row.roles.iter().cloned().collect(),
                alias: alias_of(member).filter(|a| !a.is_empty()),
            })
            .collect();
        out.sort_by_key(|m| m.principal);
        Ok(out)
    }

    /// Deduplicated identities of every member currently holding `connect`
    /// on any bound resource whose manifest imports `rhtn/1:members`.
    ///
    /// Used internally by the hosting node to populate missing `KIND_OWN`
    /// display profiles for granted members (`infra-client-requirements.md`
    /// §9.3); never exposed to resource packages.
    pub fn granted_member_identities(&self) -> Vec<Keyhash> {
        let mut out: BTreeSet<Keyhash> = BTreeSet::new();
        for ((resource, member), row) in &self.rows {
            if !row.connect {
                continue;
            }
            let Some(b) = self.bindings.get(resource) else {
                continue;
            };
            if b.declared.imports.iter().any(|i| i == "rhtn/1:members") {
                out.insert(*member);
            }
        }
        out.into_iter().collect()
    }

    /// **Take what `resource` counts as waiting for the member it knows as
    /// `principal`** (`resource-requirements.md` §3.3) [author,
    /// 2026-11-23]: the latest replaces what it said before, and a count of
    /// none withdraws it. The member is found by the pairwise principal
    /// the resource was given for them (design §11.0.2), among those
    /// granted it here, so a resource can name only someone who reached
    /// it; that member is what comes back, for the node to tell.
    pub fn notice(
        &mut self,
        resource: Keyhash,
        principal: [u8; 32],
        count: u32,
        line: Option<String>,
    ) -> Result<Keyhash, NoticeRefused> {
        if line.as_ref().is_some_and(|l| {
            l.is_empty()
                || l.len() > rhtn_codec::bounds::NOTICE_LINE_BYTES
                || l.chars().any(char::is_control)
        }) {
            return Err(NoticeRefused::Line);
        }
        let member = self
            .rows
            .iter()
            .filter(|((r, _), row)| *r == resource && row.connect)
            .map(|((_, m), _)| *m)
            .find(|m| pairwise_principal(&resource, m) == principal)
            .ok_or(NoticeRefused::NoOne)?;
        if count == 0 {
            self.notices.remove(&(resource, member));
        } else {
            self.notices.insert((resource, member), (count, line));
        }
        Ok(member)
    }

    /// Bind `resource` at this node.
    pub fn bind(&mut self, resource: Keyhash, binding: Binding) {
        self.bindings.insert(resource, binding);
    }

    /// Unbind `resource` and drop every grant, row, session, notice, and rate
    /// counter held for it (`infra-client-requirements.md` §9.2, §9.4).
    pub fn unbind(&mut self, resource: &Keyhash) {
        self.bindings.remove(resource);
        self.grants.remove(resource);
        self.rows.retain(|(r, _), _| r != resource);
        self.derived.retain(|(r, _)| r != resource);
        self.sessions.retain(|(r, _), _| r != resource);
        self.attempts.remove(resource);
        self.minutes.remove(resource);
        self.throttled.remove(resource);
        self.notices.retain(|(r, _), _| r != resource);
    }

    /// Retain only resources present in `keep`, unbinding any that were
    /// removed from the hosting configuration since the previous load.
    pub fn retain_bound(&mut self, keep: &[Keyhash]) {
        let drop_ids: Vec<Keyhash> = self
            .bindings
            .keys()
            .copied()
            .filter(|r| !keep.contains(r))
            .collect();
        for r in drop_ids {
            self.unbind(&r);
        }
    }

    /// Every resource bound here, in keyhash order: what an operator's
    /// page lists (`infra-client-requirements.md` §10.6).
    pub fn bound(&self) -> Vec<Keyhash> {
        self.bindings.keys().copied().collect()
    }

    /// The grants written for `resource` (§10.2): the floor under the
    /// table, as against the rows an operator set for a named member.
    pub fn grants_for(&self, resource: &Keyhash) -> &[Grant] {
        self.grants.get(resource).map_or(&[], |g| g.as_slice())
    }

    /// Which of a resource's declared roles some grant reaches, and which
    /// none does: `resource-requirements.md` §7 wants a role list with
    /// "bound/unbound state, so *\"you installed this and have not decided
    /// who may use it\"* is visible rather than a silent default".
    pub fn role_bindings(&self, resource: &Keyhash) -> Vec<(String, bool)> {
        let Some(b) = self.bindings.get(resource) else {
            return Vec::new();
        };
        let granted: BTreeSet<&String> = self
            .grants_for(resource)
            .iter()
            .flat_map(|g| g.roles.iter())
            .collect();
        b.declared
            .roles
            .iter()
            .map(|r| (r.clone(), granted.contains(r)))
            .collect()
    }

    /// **Whom a re-score would consider**: the union of the horizons of
    /// every resource owner bound here, which is the set a rank clause's
    /// line is drawn across.
    pub fn candidates(&self, table: &Table) -> Vec<Keyhash> {
        let mut all = BTreeSet::new();
        for b in self.bindings.values() {
            all.extend(table.horizon(&b.owner, 2));
        }
        all.into_iter().collect()
    }

    /// Whether any grant held here reads a rank, so a caller can skip the
    /// policy where none does. design §16.2 has standing computed on
    /// demand; this says when the demand exists.
    pub fn wants_standing(&self) -> bool {
        self.grants.values().flatten().any(|g| g.reads_rank())
            || self
                .bindings
                .values()
                .flat_map(|b| b.declared.templates.iter())
                .any(|t| t.grant.reads_rank())
    }

    /// **How many members a grant would reach as the horizon is now.**
    ///
    /// `infra-client-requirements.md` §10.4 has a template's population
    /// made explicit, and the operator's page shows this count beside the
    /// template's name so that a one-click grant's reach is legible before
    /// the click rather than after it.
    pub fn population(
        &self,
        resource: &Keyhash,
        grant: &Grant,
        table: &Table,
        standing: &Standing,
        now: u64,
    ) -> usize {
        let Some(b) = self.bindings.get(resource) else {
            return 0;
        };
        table
            .horizon(&b.owner, 2)
            .iter()
            .filter(|m| grant.admits(&b.owner, m, table, standing, now))
            .count()
    }

    /// The binding for `resource`, where it is bound here.
    pub fn binding(&self, resource: &Keyhash) -> Option<&Binding> {
        self.bindings.get(resource)
    }

    /// Set a member's row for a resource, refusing one wider than 64 roles,
    /// naming a reserved name, or naming a role the package did not
    /// declare.  A changed row ends the member's hosted session with that
    /// resource.
    pub fn set_row(
        &mut self,
        resource: Keyhash,
        member: Keyhash,
        row: Row,
    ) -> Result<(), RowError> {
        let b = self
            .bindings
            .get(&resource)
            .ok_or(RowError::NoSuchResource)?;
        if row.roles.len() > MAX_ROLES {
            return Err(RowError::TooWide(row.roles.len()));
        }
        if let Some(r) = row
            .roles
            .iter()
            .find(|r| RESERVED_ROLES.contains(&r.as_str()))
        {
            return Err(RowError::Reserved(r.clone()));
        }
        if let Some(r) = row.roles.iter().find(|r| !b.declared.roles.contains(*r)) {
            return Err(RowError::Undeclared(r.clone()));
        }
        self.derived.remove(&(resource, member));
        self.write_row(resource, member, row);
        Ok(())
    }

    /// The same write, without the checks the operator's path runs and
    /// marked as the grant's: §10.5 has a changed row end the member's
    /// hosted session either way.
    fn write_row(&mut self, resource: Keyhash, member: Keyhash, row: Row) {
        let changed = self.rows.get(&(resource, member)) != Some(&row);
        self.rows.insert((resource, member), row);
        if changed {
            self.sessions.remove(&(member, resource));
        }
    }

    /// A predicate expanded into rows (design §11.4): `members` is what
    /// the predicate matched among the owner's Dunbar Org, each given
    /// `row`.  The predicate is the operator's tool; what authorises a
    /// request afterwards is the table alone.
    pub fn materialise(
        &mut self,
        resource: Keyhash,
        members: &[Keyhash],
        row: Row,
    ) -> Result<(), RowError> {
        for m in members {
            self.set_row(resource, *m, row.clone())?;
        }
        Ok(())
    }

    /// The row `member` holds for `resource`.
    pub fn row(&self, resource: &Keyhash, member: &Keyhash) -> Option<&Row> {
        self.rows.get(&(*resource, *member))
    }

    /// Remove a member's row for a resource: the row, its provenance mark
    /// and the member's hosted session go together, and nothing says what
    /// the row used to be (`infra-client-requirements.md` §10.2: the table
    /// keeps no history of replaced rows).
    pub fn clear_row(&mut self, resource: Keyhash, member: Keyhash) {
        self.rows.remove(&(resource, member));
        self.derived.remove(&(resource, member));
        self.sessions.remove(&(member, resource));
    }

    /// Whether the row for this pair was written by a standing grant
    /// rather than set for the member by name: the one provenance mark the
    /// table keeps, and it exists only while the row does.
    pub fn is_derived(&self, resource: &Keyhash, member: &Keyhash) -> bool {
        self.derived.contains(&(*resource, *member))
    }

    /// Every row held, for an inspection that the table holds the current
    /// rows and nothing else.
    pub fn rows(&self) -> Vec<((Keyhash, Keyhash), Row)> {
        self.rows.iter().map(|(k, r)| (*k, r.clone())).collect()
    }

    /// How many sessions this node hosts across all resources.
    pub fn hosted_sessions(&self) -> usize {
        self.sessions.len()
    }

    /// How many hosted sessions are open for `resource`.
    pub fn hosted_sessions_for(&self, resource: &Keyhash) -> usize {
        self.sessions.keys().filter(|(r, _)| r == resource).count()
    }

    /// **Write the grants for a resource**, replacing whatever was there.
    ///
    /// A grant is a predicate and its roles ([`crate::grant`]), and it is
    /// *expanded* rather than evaluated: `infra-client-requirements.md`
    /// §10.1 answers a request *from the row, not by evaluating a
    /// predicate*, so what a request reads is a row that was already
    /// there. The empty predicate is the simplest grant there is — §10.1's
    /// outer gate and nothing further.
    ///
    /// **Every grant is checked here**, once, because §10.2 has the
    /// operator hear about a bad one "at configuration time, never a
    /// requester at request time".
    pub fn set_grants(&mut self, resource: Keyhash, grants: Vec<Grant>) -> Result<(), RowError> {
        let Some(b) = self.bindings.get(&resource) else {
            return Err(RowError::NoSuchResource);
        };
        if grants.len() > crate::grant::MAX_GRANTS {
            return Err(RowError::TooManyGrants(grants.len()));
        }
        for g in &grants {
            if let Some(why) = g.refused(&b.declared.roles) {
                return Err(RowError::BadGrant(why));
            }
        }
        // **changing the policy changes the rows it wrote**
        // (`infra-client-requirements.md` §10.2: re-evaluate when an
        // operator is configuring roles).  The rows this grant produced
        // are dropped so the next expansion writes the new grant into
        // them; ending their sessions is §10.5's, and it happens because
        // the row changes rather than in spite of it.  An operator's own
        // row is not the grant's to rewrite.
        if self.grants.get(&resource) != Some(&grants) {
            let stale: Vec<Keyhash> = self
                .derived
                .iter()
                .filter(|(r, _)| *r == resource)
                .map(|(_, m)| *m)
                .collect();
            for m in stale {
                self.derived.remove(&(resource, m));
                self.rows.remove(&(resource, m));
                self.sessions.remove(&(m, resource));
            }
        }
        self.grants.insert(resource, grants);
        Ok(())
    }

    /// Expand every standing grant over the owner's horizon as it is now,
    /// and say how many rows were written and dropped.
    ///
    /// **Called when membership moves, not when a request arrives**
    /// (§10.2's four moments, none of them a request): a new member is
    /// scored against the standing grants and given rows, and a departing
    /// one has theirs removed. A member with a row of their own that the
    /// operator set is left alone — the standing grant is a floor under
    /// the table, not a thing that overwrites it.
    pub fn refresh(&mut self, table: &Table, standing: &Standing, now: u64) -> (usize, usize) {
        let (granted, dropped) = self.rescore(table, standing, now);
        tracing::debug!(target: "node", granted, dropped, "node.resource.refreshed");
        (granted, dropped)
    }

    /// **Whether a grant's expiry has passed since this was last asked**:
    /// the clock's own moment among `infra-client-requirements.md` §10.2's
    /// four, "periodically for time-dependent predicates, whose values move
    /// with time alone". The caller refreshes when this says so, and the
    /// rows a lapsed grant wrote go on time with no message having arrived
    /// (`resource-requirements.md` §7.1.2). Asked once per tick rather than
    /// re-expanding every tick; the first ask reads from the beginning, so
    /// a grant already past its expiry when the node starts is dropped on
    /// the first tick.
    pub fn lapsed(&mut self, now: u64) -> bool {
        let since = self.passed;
        self.passed = now;
        self.grants
            .values()
            .flatten()
            .any(|g| g.until.is_some_and(|t| since < t && t <= now))
    }

    fn rescore(&mut self, table: &Table, standing: &Standing, now: u64) -> (usize, usize) {
        let (mut granted, mut dropped) = (0, 0);
        let written: Vec<(Keyhash, Vec<Grant>)> =
            self.grants.iter().map(|(k, g)| (*k, g.clone())).collect();
        for (resource, grants) in written {
            let Some(owner) = self.bindings.get(&resource).map(|b| b.owner) else {
                continue;
            };
            for m in table.horizon(&owner, 2) {
                // an operator's own row is the floor's exception and is
                // left alone; a row a grant wrote is the grants' to
                // rewrite, and one already correct costs nothing
                if self.rows.contains_key(&(resource, m)) && !self.derived.contains(&(resource, m))
                {
                    continue;
                }
                // **a member matched by two grants holds both their
                // roles**, which is what makes a second grant the
                // disjunction the language has no operator for
                // ([`crate::grant::Grant`])
                let matched: Vec<&Grant> = grants
                    .iter()
                    .filter(|g| g.admits(&owner, &m, table, standing, now))
                    .collect();
                if matched.is_empty() {
                    // **a predicate that stopped matching is §10.5's own
                    // example** of an authorisation change, so the row it
                    // wrote goes and the session goes with it
                    if self.derived.remove(&(resource, m)) {
                        self.rows.remove(&(resource, m));
                        self.sessions.remove(&(m, resource));
                        dropped += 1;
                    }
                    continue;
                }
                let row = Row {
                    connect: true,
                    roles: matched
                        .iter()
                        .flat_map(|g| g.roles.iter().cloned())
                        .collect(),
                };
                if self.rows.get(&(resource, m)) != Some(&row) {
                    self.write_row(resource, m, row);
                    self.derived.insert((resource, m));
                    granted += 1;
                }
            }
        }
        // **the purge is over every resource, not only the granted ones**
        // [author, 2026-09-14].  A row an operator set by hand on a
        // resource with no standing grant outlived the membership it was
        // written for, so a departed or disavowed party kept a permission
        // after the tree had let it go.  Membership is the outer gate
        // (`infra-client-requirements.md` §10.1) and the gate is the same
        // whoever wrote the row.
        //
        // **Recursive by construction.** The horizon is a walk over open
        // bindings, so a departure takes the departing party's whole
        // down-line out of it in one step: nothing here enumerates a
        // subtree, and nothing can miss a generation of one.
        let bound: Vec<(Keyhash, Keyhash)> =
            self.bindings.iter().map(|(r, b)| (*r, b.owner)).collect();
        for (resource, owner) in bound {
            let members = table.horizon(&owner, 2);
            // §10.2 has a departing party's rows removed, and §10.5 has
            // the row change end the session
            let gone: Vec<Keyhash> = self
                .rows
                .keys()
                .filter(|(r, m)| *r == resource && !members.contains(m))
                .map(|(_, m)| *m)
                .collect();
            for m in gone {
                self.rows.remove(&(resource, m));
                self.derived.remove(&(resource, m));
                self.sessions.remove(&(m, resource));
                dropped += 1;
            }
        }
        (granted, dropped)
    }

    /// The hosted session identifier for (member, resource), if one is
    /// open.
    pub fn session(&self, member: &Keyhash, resource: &Keyhash) -> Option<[u8; 16]> {
        self.sessions.get(&(*member, *resource)).copied()
    }

    fn session_for(&mut self, member: Keyhash, resource: Keyhash) -> [u8; 16] {
        if let Some(s) = self.sessions.get(&(member, resource)) {
            return *s;
        }
        // **drawn, never derived** [review, 2026-11-25]: an identifier
        // made from the member, the resource and a count came out the same
        // from a gateway started again, so a package was handed a session
        // it had seen end as though it were new, under whatever roles the
        // member held by then; and anyone could compute it
        let id = rhtn_transport::tls::random_bytes::<16>();
        self.sessions.insert((member, resource), id);
        id
    }

    /// Serve one request from `requester`, evaluated in the normative
    /// order from the state read now: decodes, exists, member of the
    /// owner's Dunbar Org, acknowledged where above the patron level, a
    /// row granting connect, a well-formed message, a running backend;
    /// then one handoff.
    ///
    /// `now` is this node's clock in seconds: the minute it names is the
    /// one a package's `requests_per_minute` is counted in.
    pub fn serve(
        &mut self,
        me: &Keyhash,
        table: &Table,
        requester: &Keyhash,
        body: &[u8],
        now: u64,
    ) -> ResourceResponse {
        match self.decide(me, table, requester, body, now) {
            Decided::Answered(r) => r,
            Decided::Handoff(h) => h.carry(),
        }
    }

    /// **Whether a request decided a moment ago would still be handed
    /// off**: the resource is bound here and the requester's row still
    /// grants `connect`. What a caller that carried a [`Handoff`] holding
    /// no lock checks before it answers
    /// (`infra-client-requirements.md` §9.2), and the status to answer
    /// with where it would not.
    #[must_use]
    pub fn moved_under(&self, resource: &Keyhash, requester: &Keyhash) -> Option<u64> {
        if !self.bindings.contains_key(resource) {
            return Some(STATUS_REFUSED);
        }
        if !self
            .rows
            .get(&(*resource, *requester))
            .is_some_and(|r| r.connect)
        {
            return Some(STATUS_NO_ROLE);
        }
        None
    }

    /// **Whether an in-flight [`Handoff`] is still authorised under the
    /// exact grant and session it was admitted with** (`network-design.md`
    /// §11.4; `infra-client-requirements.md` §§10.1, 10.5): checks the
    /// binding and `connect` flag via [`moved_under`](Self::moved_under) and
    /// verifies that the hosted session has not been retired by a role change
    /// (such as revoking an application role while keeping `connect` true).
    #[must_use]
    pub fn moved_under_handoff(
        &self,
        resource: &Keyhash,
        requester: &Keyhash,
        session: &[u8; 16],
    ) -> Option<u64> {
        if let Some(code) = self.moved_under(resource, requester) {
            return Some(code);
        }
        if self.sessions.get(&(*requester, *resource)) != Some(session) {
            return Some(STATUS_NO_ROLE);
        }
        None
    }

    /// How many requests a resource has answered under its
    /// `requests_per_minute` budget rather than handed off, since this
    /// node started.
    #[must_use]
    pub fn throttled(&self, resource: &Keyhash) -> u64 {
        self.throttled.get(resource).copied().unwrap_or(0)
    }

    /// **The request-rate budget, spent or not** [author, 2026-11-15]:
    /// where the package declared `requests_per_minute` and this minute
    /// has already seen that many handoffs, the answer is composed here
    /// in the application's shape — an HTTP 429 with the seconds to the
    /// next minute as `retry-after` — and delivered as status 0, since
    /// the network delivered it and the ceiling is the package's own
    /// claim about itself (`wire-format.md` §11;
    /// `infra-client-requirements.md` §9.3). Otherwise the handoff is
    /// counted and `None` says to go on.
    fn over_budget(
        &mut self,
        resource: &Keyhash,
        limit: Option<u64>,
        now: u64,
    ) -> Option<ResourceResponse> {
        let limit = limit?;
        let minute = now / 60;
        let entry = self.minutes.entry(*resource).or_insert((minute, 0));
        if entry.0 != minute {
            *entry = (minute, 0);
        }
        if entry.1 >= limit {
            *self.throttled.entry(*resource).or_insert(0) += 1;
            tracing::warn!(
                target: "node",
                resource8 = %crate::diag::id8(resource),
                budget = "requests_per_minute",
                limit,
                "node.resource.budget"
            );
            let wait = 60 - (now % 60);
            let composed = crate::http::Response {
                status: 429,
                reason: "Too Many Requests".into(),
                headers: vec![
                    ("retry-after".into(), wait.to_string()),
                    ("content-type".into(), "text/plain".into()),
                ],
                body: format!(
                    "this resource takes {limit} requests a minute, and this minute's are spent\n"
                )
                .into_bytes(),
            };
            return Some(ResourceResponse {
                status: STATUS_DELIVERED,
                body: Some(crate::http::serialise_response(&composed)),
            });
        }
        entry.1 += 1;
        None
    }

    /// **Decide one request from the state read now, and call nothing**
    /// (`infra-client-requirements.md` §9.2): every step of [`serve`]'s
    /// order but the handoff itself, which is returned for the caller to
    /// carry once it holds no lock of this node's. A package may take as
    /// long as its patience allows, and a request decided and carried
    /// under one lock stopped the node's topology, queue and
    /// administration for that long.
    ///
    /// [`serve`]: Gateway::serve
    pub fn decide(
        &mut self,
        me: &Keyhash,
        table: &Table,
        requester: &Keyhash,
        body: &[u8],
        now: u64,
    ) -> Decided {
        let decided = self.evaluate(me, table, requester, body, now);
        if let Decided::Answered(response) = &decided {
            tracing::debug!(
                target: "node",
                requester8 = %crate::diag::id8(requester),
                status = response.status,
                "node.resource"
            );
        }
        decided
    }

    fn evaluate(
        &mut self,
        me: &Keyhash,
        table: &Table,
        requester: &Keyhash,
        body: &[u8],
        now: u64,
    ) -> Decided {
        let answered = |code| Decided::Answered(ResourceResponse::code(code));
        let Ok(req) = ResourceRequest::decode(body) else {
            return answered(STATUS_MALFORMED);
        };
        let Some(binding) = self.bindings.get(&req.resource) else {
            return answered(STATUS_REFUSED);
        };
        if !table.horizon(&binding.owner, 2).contains(requester) {
            return answered(STATUS_REFUSED);
        }
        // above the patron level: this host's own acknowledgement
        let below_me = table.downline_contains(me, requester)
            && !table.subordinates(me).contains(requester)
            && requester != me;
        if below_me
            && !table
                .acks()
                .iter()
                .any(|a| a.node == *requester && a.grandpatron == *me)
        {
            return answered(STATUS_NO_ACK);
        }
        let Some(row) = self
            .rows
            .get(&(req.resource, *requester))
            .filter(|r| r.connect)
            .cloned()
        else {
            return answered(STATUS_NO_ROLE);
        };
        let parsed = match http::parse(&req.message) {
            Ok(p) => p,
            Err(_) => return answered(STATUS_MALFORMED),
        };
        // **a path under `/.rhtn/` is the node's own**
        // ([`crate::federation`]): a member's request naming one is
        // refused here, so a resource that sees such a path is seeing its
        // host and nothing else
        if parsed.target.starts_with(crate::federation::PATH_PREFIX) {
            return answered(STATUS_REFUSED);
        }
        // **its icon is this node's to give and never the package's**
        // (`infra-client-requirements.md` §9.4) [author, 2026-11-25]: the
        // file its installation delivered, so a launcher is badged for a
        // person who has opened nothing and no code of the package runs to
        // badge it. Asked of a package shut or stopped, it is the same
        // file; one that delivered none has none
        if parsed.method == "GET" && parsed.target == ICON_PATH {
            let composed = match &binding.declared.icon {
                Some(icon) => http::Response {
                    status: 200,
                    reason: "OK".into(),
                    headers: vec![("content-type".into(), icon.media.clone())],
                    body: icon.bytes.clone(),
                },
                None => http::Response {
                    status: 404,
                    reason: "Not Found".into(),
                    headers: vec![("content-type".into(), "text/plain".into())],
                    body: b"this resource was installed with no icon\n".to_vec(),
                },
            };
            return Decided::Answered(ResourceResponse {
                status: STATUS_DELIVERED,
                body: Some(http::serialise_response(&composed)),
            });
        }
        let Some(backend) = binding.backend.clone() else {
            return answered(STATUS_UNAVAILABLE);
        };
        if !backend.running() {
            return answered(STATUS_UNAVAILABLE);
        }
        let authority = binding.authority.clone();
        let limit = binding.declared.budget.requests_per_minute;
        if let Some(spent) = self.over_budget(&req.resource, limit, now) {
            return Decided::Answered(spent);
        }
        let session = self.session_for(*requester, req.resource);
        let cred = Credential {
            principal: pairwise_principal(&req.resource, requester),
            roles: row.roles.iter().cloned().collect(),
            audience: req.resource,
            session,
        };
        let message = http::serialise(&parsed, &authority, &cred);
        *self.attempts.entry(req.resource).or_insert(0) += 1;
        Decided::Handoff(Handoff {
            backend,
            message,
            resource: req.resource,
            requester: *requester,
            session,
        })
    }

    /// **The catalog page for `viewer`** (design §11.5, `wire-format.md`
    /// §6.9): every resource here the viewer holds `connect` on, with the
    /// roles it holds, and nothing it cannot use. **No entry is needed**
    /// [author, 2026-11-23]: a resource is named by the instance name of
    /// the entry held for it, otherwise by the name it was installed under
    /// [2026-11-26], and otherwise by the authority it is bound under; one
    /// with none is nothing this node can name and is left out. In resource keyhash order, at most
    /// [`CATALOG_REPLY_ENTRIES`](rhtn_codec::bounds::CATALOG_REPLY_ENTRIES).
    pub fn page(&self, viewer: &Keyhash, catalog: &CatalogService) -> Vec<PageItem> {
        let name_bytes = rhtn_codec::bounds::PAGE_NAME_BYTES;
        self.rows
            .iter()
            .filter(|((_, m), r)| m == viewer && r.connect)
            .filter_map(|((res, _), r)| {
                let entry = catalog
                    .held(res)
                    .and_then(|h| CatalogEntry::parse(&h.bytes).ok());
                let binding = self.bindings.get(res);
                let (owner, name) = match (&entry, binding) {
                    (Some(e), _) => (e.owner, e.instance.clone()),
                    (None, Some(b)) if b.name.as_ref().is_some_and(|n| !n.is_empty()) => {
                        (b.owner, b.name.clone().unwrap_or_default())
                    }
                    (None, Some(b)) if !b.authority.is_empty() => (b.owner, b.authority.clone()),
                    _ => return None,
                };
                // a name past the bound is cut at a character boundary,
                // since it is shown and never matched
                let mut name = name;
                while name.len() > name_bytes {
                    name.pop();
                }
                let (count, line) = self
                    .notices
                    .get(&(*res, *viewer))
                    .cloned()
                    .unwrap_or((0, None));
                Some(PageItem {
                    resource: *res,
                    owner,
                    name,
                    roles: r.roles.iter().cloned().collect(),
                    count,
                    line,
                })
            })
            .take(rhtn_codec::bounds::CATALOG_REPLY_ENTRIES)
            .collect()
    }
}

/// **What a request came to once this node's own state was read**
/// (`infra-client-requirements.md` §9.2): an answer the node composed
/// itself, or a handoff still to be carried.
pub enum Decided {
    /// Answered here: a refusal, or a budget's 429.
    Answered(ResourceResponse),
    /// Admitted, and the package not yet asked.
    Handoff(Handoff),
}

/// **One admitted request, on its way to the package**: the backend, and
/// the message as this node re-serialised it with the credential. It holds
/// nothing of the node's, so it is carried with no lock held.
pub struct Handoff {
    backend: Arc<dyn Backend>,
    message: Vec<u8>,
    resource: Keyhash,
    requester: Keyhash,
    session: [u8; 16],
}

impl Handoff {
    /// The resource asked.
    #[must_use]
    pub fn resource(&self) -> &Keyhash {
        &self.resource
    }

    /// Who asked.
    #[must_use]
    pub fn requester(&self) -> &Keyhash {
        &self.requester
    }

    /// The hosted session identifier the request was admitted under.
    #[must_use]
    pub fn session(&self) -> &[u8; 16] {
        &self.session
    }

    /// **Ask the package, once.** Blocks for as long as the backend's
    /// patience allows.
    #[must_use]
    pub fn carry(self) -> ResourceResponse {
        let (requester, resource) = (self.requester, self.resource);
        let response = match self.backend.handle(&self.message) {
            // **the answer is parsed and written back, not relayed**
            // [2026-10-28]. `wire-format.md` §11 field 2 carries *same
            // reasoning as the request*, and the request's own reasoning
            // is that opaque means this node does not interpret the
            // application's semantics — *not that it forwards unexamined
            // input*. Until this, it forwarded the backend's bytes, so a
            // package emitting two HTTP messages reached the asking
            // client with both: §11.2's own *that is the attack*, on the
            // one leg of the exchange that had no parser.
            //
            // **A package whose answer cannot be read is unavailable**,
            // which is what that status already means here for a trap or
            // an oversized reply: a defect in the package rather than a
            // refusal of the asker, and the operator is the one who can
            // act on it.
            Ok(resp) => match crate::http::parse_response(&resp) {
                // **one answer is one message, and bounded as one**
                // (`wire-format.md` §11) [author, 2026-11-24]: what the
                // asker would stop reading is not sent, and the operator
                // is told which package wrote it
                Ok(parsed) => match crate::http::serialise_response(&parsed) {
                    whole if whole.len() > rhtn_codec::bounds::RESOURCE_MESSAGE_BYTES => {
                        tracing::warn!(
                            target: "node",
                            resource8 = %crate::diag::id8(&resource),
                            bytes = whole.len(),
                            bound = rhtn_codec::bounds::RESOURCE_MESSAGE_BYTES,
                            "node.resource.oversized"
                        );
                        ResourceResponse::code(STATUS_UNAVAILABLE)
                    }
                    whole => ResourceResponse {
                        status: STATUS_DELIVERED,
                        body: Some(whole),
                    },
                },
                Err(why) => {
                    tracing::warn!(
                        target: "node",
                        resource8 = %crate::diag::id8(&resource),
                        why = ?why,
                        "node.resource.unreadable"
                    );
                    ResourceResponse::code(STATUS_UNAVAILABLE)
                }
            },
            // one attempt, never a retry: the requester decides.  The
            // sandbox's refusal (exhausted, trapped, oversized) is known
            // here and nowhere later, since the wire carries one code
            Err(refusal) => {
                tracing::debug!(
                    target: "node",
                    requester8 = %crate::diag::id8(&requester),
                    resource8 = %crate::diag::id8(&resource),
                    refusal = %refusal,
                    "node.resource.refused"
                );
                ResourceResponse::code(STATUS_UNAVAILABLE)
            }
        };
        tracing::debug!(
            target: "node",
            requester8 = %crate::diag::id8(&requester),
            status = response.status,
            "node.resource"
        );
        response
    }
}

impl crate::federation::Addresses for Gateway {
    fn reachable(&self, resource: &Keyhash) -> Option<(String, Arc<dyn Backend>)> {
        let b = self.bindings.get(resource)?;
        Some((b.authority.clone(), b.backend.clone()?))
    }
}

// ------------------------------------------------------------ packages

/// The bindings a host offers a package (`infra-client-requirements.md`
/// §9.2, §9.3): its credentialled request traffic, a storage block, a log,
/// its notices, and (where imported) its own granted members, and nothing
/// else.  There is no binding for topology, liveness, the queue, node keys
/// or role inputs, so a manifest naming one is refused.
pub const HOST_EXPORTS: [&str; 6] = [
    "rhtn/1:request",
    "rhtn/1:response",
    "rhtn/1:block",
    "rhtn/1:log",
    "rhtn/1:notices",
    "rhtn/1:members",
];

/// The versions of the host surface this node offers a package
/// (`infra-client-requirements.md` §9.3): a manifest names the ones it
/// tolerates, and one that tolerates none of these is refused at
/// installation with both lists named.
pub const HOST_VERSIONS: [&str; 1] = ["rhtn/host@1"];

/// Reserved for the node's own evaluation and never an application role
/// (`resource-requirements.md` §3, design §11.4).  `connect` is the gate
/// spent getting a request to a backend and `discover` decides a catalog
/// answer; a backend is present for neither decision, so a row carrying
/// either name would put the node's own vocabulary in the credential and
/// a package could claim a grant nobody made.
pub const RESERVED_ROLES: [&str; 2] = ["connect", "discover"];

/// **An administrative operation a package declares**
/// (`resource-requirements.md` §8: "declare what you need in the
/// manifest"), for the node to render on its operator's page.
///
/// **This is the surface an application presents to its host, not the
/// application itself.** A hosted resource is an independent program — a
/// web interface, a business application, a game — and it serves its own
/// users directly, on ports it claims, with the node there to authenticate
/// them and gate their reach. None of that passes through here. What an
/// operation covers is only what the *operator* may ask of the instance
/// they are hosting, which is why the set is structured options, with free
/// text where only free text will do: a name for this instance.
///
/// **So the package describes an operation and the node draws it**, which
/// is the line §8.3 draws — a node "develops and serves its own
/// administration pages". Nothing here is markup, a layout or a script: it
/// is a name, a label, and parameters from a closed set, drawn the same way
/// for every package, so an operator learns one idiom rather than one per
/// package.
///
/// **Access is not declared here.** §7.3 requires an access template to be
/// "expressed in the predicate language, not as opaque configuration", so
/// who may reach a resource stays in the grant section the node renders
/// from predicates. What this covers is a resource's own configuration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Operation {
    /// Its name, which is what an invocation will carry: `[a-z0-9_-]`, as
    /// a role name is.
    pub name: String,
    /// What the operator reads.
    pub label: String,
    /// A sentence under it, or empty.
    pub help: String,
    /// What it takes.
    pub parameters: Vec<Parameter>,
}

/// One of an [`Operation`]'s parameters.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Parameter {
    /// Its name.
    pub name: String,
    /// What the operator reads beside the field.
    pub label: String,
    /// What it holds.
    pub kind: Kind,
}

/// **The closed set of things a parameter may be.**
///
/// Closed because the node renders every one of them: a type it cannot
/// draw is a type a package could declare and an operator could not
/// answer. A bound on each is part of the type rather than a convention,
/// so a manifest that would render an unusable field is refused at
/// admission instead of discovered at the screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Kind {
    /// A checkbox.
    Flag,
    /// A whole number between two bounds, inclusive.
    Number {
        /// The least it may be.
        low: i64,
        /// The most.
        high: i64,
    },
    /// Free text, **length-limited** [author, 2026-10-08]: a field a
    /// package can make arbitrarily long is a field that can fill a
    /// request, so the limit is declared and bounded by [`MAX_TEXT`].
    Text {
        /// The most characters it takes.
        max: usize,
    },
    /// One of a fixed list.
    Choice {
        /// What it may be.
        of: Vec<String>,
    },
    /// **Any number of a fixed list, none of them included** [author,
    /// 2026-11-02]: a set rather than a choice, which is what a grant's
    /// roles are and what a checkbox group has always drawn on the node's
    /// own page.
    ///
    /// It joined the closed set when the set became something a *client*
    /// draws as well (`infra-client-requirements.md` §8.3): the node's own
    /// acts are declared in this vocabulary now, and a grant carries a set
    /// of roles, so a vocabulary without this one could not describe the
    /// act an operator makes most.
    Several {
        /// What may be chosen.
        of: Vec<String>,
    },
    /// A keyhash, which the node checks for shape before it is sent.
    Keyhash,
    /// **A member, by keyhash** [author, 2026-11-28]: the same value a
    /// keyhash is and checked the same way, declared apart so a client
    /// draws the people its person knows to choose from rather than a
    /// field for sixty-four hex digits. The node's own acts declare it
    /// (`rhtn_daemon::acts`); a package's manifest does not carry it.
    Member,
    /// **When something lapses** [author, 2026-11-28]: seconds since the
    /// epoch, or empty for never, declared apart so a client draws a
    /// choice of never, a few common spans or a date rather than a
    /// number nobody reads. Declared by the node's own acts, as
    /// [`Kind::Member`] is.
    Expiry,
}

/// At most this many operations in one manifest: a tab a person reads
/// rather than a surface they search.
pub const MAX_OPERATIONS: usize = 32;
/// At most this many parameters on one operation.
pub const MAX_PARAMETERS: usize = 16;
/// The longest a declared text field may be, whatever it asks for.
pub const MAX_TEXT: usize = 4096;
/// At most this many literals in a choice.
pub const MAX_CHOICES: usize = 32;
/// The longest a label may be, and a help line.
pub const MAX_LABEL: usize = 80;
/// The longest help line.
pub const MAX_HELP: usize = 240;

/// Whether `name` is the shape a role, an operation or a parameter takes.
pub(crate) fn namelike(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 32
        && name
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_' || c == b'-')
}

impl Operation {
    /// Why this operation cannot be admitted, where it cannot.
    ///
    /// **Checked at admission and not at the screen**: a manifest naming a
    /// field nobody could answer is a manifest a node declines to host,
    /// which `infra-client-requirements.md` §9 makes ordinary capacity
    /// rather than a fault on either side.
    pub fn refused(&self) -> Option<String> {
        if !namelike(&self.name) {
            return Some(format!("`{}` is not [a-z0-9_-], 1 to 32 bytes", self.name));
        }
        if self.label.is_empty() || self.label.len() > MAX_LABEL {
            return Some(format!(
                "`{}`: a label is 1 to {MAX_LABEL} bytes",
                self.name
            ));
        }
        if self.help.len() > MAX_HELP {
            return Some(format!("`{}`: help is at most {MAX_HELP} bytes", self.name));
        }
        if self.parameters.len() > MAX_PARAMETERS {
            return Some(format!(
                "`{}` takes {} parameters, more than {MAX_PARAMETERS}",
                self.name,
                self.parameters.len()
            ));
        }
        let mut seen = BTreeSet::new();
        for p in &self.parameters {
            if !namelike(&p.name) {
                return Some(format!(
                    "`{}`: `{}` is not [a-z0-9_-], 1 to 32 bytes",
                    self.name, p.name
                ));
            }
            if !seen.insert(&p.name) {
                return Some(format!("`{}`: `{}` is named twice", self.name, p.name));
            }
            if p.label.is_empty() || p.label.len() > MAX_LABEL {
                return Some(format!(
                    "`{}`.`{}`: a label is 1 to {MAX_LABEL} bytes",
                    self.name, p.name
                ));
            }
            if let Some(why) = p.kind.refused() {
                return Some(format!("`{}`.`{}`: {why}", self.name, p.name));
            }
        }
        None
    }
}

impl Kind {
    /// Why this parameter cannot be drawn, where it cannot.
    pub fn refused(&self) -> Option<String> {
        match self {
            Kind::Flag | Kind::Keyhash | Kind::Member | Kind::Expiry => None,
            Kind::Number { low, high } if low >= high => Some(format!("{low} is not below {high}")),
            Kind::Number { .. } => None,
            Kind::Text { max } if *max == 0 || *max > MAX_TEXT => Some(format!(
                "a text field takes 1 to {MAX_TEXT} characters, not {max}"
            )),
            Kind::Text { .. } => None,
            Kind::Choice { of } | Kind::Several { of }
                if of.is_empty() || of.len() > MAX_CHOICES =>
            {
                Some(format!(
                    "a choice is 1 to {MAX_CHOICES} literals, not {}",
                    of.len()
                ))
            }
            Kind::Choice { of } | Kind::Several { of } => of
                .iter()
                .find(|c| !namelike(c))
                .map(|c| format!("`{c}` is not [a-z0-9_-], 1 to 32 bytes")),
        }
    }
}

/// **Where a member's client asks for a resource's icon**, the path the
/// web's own browsers try: answered by the node from what the package's
/// installation delivered, and never handed to the package
/// (`infra-client-requirements.md` §9.4) [author, 2026-11-25].
pub const ICON_PATH: &str = "/favicon.ico";

/// **The kinds an icon may be, each with the file extension that says
/// so**: a profile image's formats (`wire-format.md` §7.11). The name
/// declares the type and nothing is sniffed.
pub const ICON_KINDS: [(&str, &str); 3] = [
    ("image/png", "png"),
    ("image/jpeg", "jpg"),
    ("image/webp", "webp"),
];

/// **A package's icon, as its installation delivered it** [author,
/// 2026-11-25]: a file of the package's, kept by its host and shown with
/// no code of the package running.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Icon {
    /// Its declared type, one of [`ICON_KINDS`].
    pub media: String,
    /// The image, 1 byte to
    /// [`PROFILE_IMAGE_BYTES`](rhtn_codec::bounds::PROFILE_IMAGE_BYTES).
    pub bytes: Vec<u8>,
}

impl Icon {
    /// An icon of `media` holding `bytes`, or why it is none: a type that
    /// is not one of the three, or a size outside the bound.
    pub fn of(media: &str, bytes: Vec<u8>) -> Result<Icon, String> {
        if !ICON_KINDS.iter().any(|(m, _)| *m == media) {
            return Err(format!(
                "`{media}` is not an icon's type: image/png, image/jpeg or image/webp"
            ));
        }
        let most = rhtn_codec::bounds::PROFILE_IMAGE_BYTES;
        if bytes.is_empty() || bytes.len() > most {
            return Err(format!(
                "an icon is 1 to {most} bytes, and this is {}",
                bytes.len()
            ));
        }
        Ok(Icon {
            media: media.to_string(),
            bytes,
        })
    }
}

/// What a package declares (`resource-requirements.md` §7, §8).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Manifest {
    /// The application roles it declares. **These are what an operator
    /// has to allocate** — §7: "the package says what roles exist; the
    /// operator binds predicates to them", so a package cannot invent one
    /// after installation and an operator cannot grant one the package
    /// does not understand.
    pub roles: BTreeSet<String>,
    /// The host exports it imports.
    pub imports: Vec<String>,
    /// The administrative operations it offers its host's operator
    /// ([`Operation`]).
    pub admin: Vec<Operation>,
    /// The grants it ships ready-made
    /// ([`crate::grant::Template`]), which an operator may take or ignore.
    pub templates: Vec<Template>,
    /// The host-surface versions it tolerates ([`HOST_VERSIONS`]); empty
    /// where it names none, which a package written before the surface
    /// was versioned does.
    pub host: Vec<String>,
    /// What it asks its host to bound it at ([`Budget`]).
    pub budget: Budget,
    /// **The one UDP port it holds on its host's own machine for what must
    /// arrive as it happens** (`resource-requirements.md` §3) [author,
    /// 2026-11-24]: declared, so the operator reads it at installation,
    /// and above [`MEDIA_PORT_FLOOR`]. Absent where it holds none.
    pub media: Option<u16>,
    /// **The endpoints elsewhere its pages stream with**, each `host:port`
    /// ([`endpoint_refused`]) [author, 2026-11-25]: its own statement,
    /// which its operator reads before trusting it and no host checks
    /// beyond its shape.
    pub media_endpoints: Vec<String>,
    /// **Whether its pages stream between its members' own devices**
    /// [author, 2026-11-25]: its statement likewise, that the endpoints
    /// are ones it verified as belonging to its authorised users.
    pub media_members: bool,
    /// **Its icon, where its installation delivered one** ([`Icon`]): not
    /// a line of the manifest, and held with it because it arrives with
    /// it and is replaced with it.
    pub icon: Option<Icon>,
}

/// The most endpoints a package may declare its pages stream with.
pub const MAX_MEDIA_ENDPOINTS: usize = 16;

/// Why a declared media endpoint is refused, or nothing where it is one a
/// package may name: `host:port`, the host a name or a public address and
/// never the node's own machine or a private network, the port a port.
#[must_use]
pub fn endpoint_refused(e: &str) -> Option<String> {
    let said = |why: &str| Some(format!("`{e}`: {why}"));
    if e.contains(['/', '?', '#', '@', '*', ' ']) || e.contains("://") {
        return said("a media endpoint is host:port, with no scheme, path, user or wildcard");
    }
    let Some((host, port)) = e.rsplit_once(':') else {
        return said("a media endpoint is host:port");
    };
    if port.parse::<u16>().map_or(true, |p| p == 0) {
        return said("a media endpoint names a port");
    }
    // the rule for a host is the one a fetch destination is held to
    destination_refused(&format!("https://{host}")).map(|_| {
        format!(
            "`{e}`: a media endpoint is a name or a public address, never the node's own \
             machine or a private network"
        )
    })
}

/// The lowest port a package may declare for its media: above the ports
/// an operating system keeps for itself [author, 2026-11-24].
pub const MEDIA_PORT_FLOOR: u16 = 1024;

/// What a package declares it needs of its host, and is bounded at
/// (`infra-client-requirements.md` §9.3): each absent where the package
/// does not use that binding.  The first values are the package's own
/// claims; the host enforces them and names the one exceeded.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Budget {
    /// The storage block's ceiling, in bytes.
    pub block_bytes: Option<u64>,
    /// The operator-visible log retained, in bytes.
    pub log_bytes: Option<u64>,
    /// Requests a minute.
    pub requests_per_minute: Option<u64>,
}

/// Why a fetch destination is refused, or nothing where it is one a
/// package may name: `https://host` or `https://host:port`, nothing
/// else — no path, no query, no userinfo, no wildcard — and a host that
/// is a name or a public address, never the node's own machine or its
/// network (the discipline every adapter owes, stated once here).
#[must_use]
pub fn destination_refused(d: &str) -> Option<String> {
    let Some(rest) = d.strip_prefix("https://") else {
        return Some(format!(
            "`{d}`: a destination is https://host or https://host:port"
        ));
    };
    if rest.is_empty() || rest.contains(['/', '?', '#', '@', '*', ' ']) {
        return Some(format!(
            "`{d}`: a destination names a host and at most a port, with no path, query, user or wildcard"
        ));
    }
    let (host, port) = match rest.rsplit_once(':') {
        Some((h, p)) if !h.contains(':') => (h, Some(p)),
        _ => (rest, None),
    };
    if let Some(p) = port
        && p.parse::<u16>().is_err()
    {
        return Some(format!("`{d}`: `{p}` is not a port"));
    }
    if host.is_empty() {
        return Some(format!("`{d}`: no host"));
    }
    if host.eq_ignore_ascii_case("localhost")
        || host.ends_with(".local")
        || host.ends_with(".internal")
    {
        return Some(format!(
            "`{d}`: the node's own machine and network are not destinations"
        ));
    }
    if let Ok(ip) = host.trim_matches(['[', ']']).parse::<std::net::IpAddr>() {
        let private = match ip {
            std::net::IpAddr::V4(v) => {
                v.is_loopback()
                    || v.is_private()
                    || v.is_link_local()
                    || v.is_unspecified()
                    || v.is_broadcast()
            }
            std::net::IpAddr::V6(v) => {
                v.is_loopback()
                    || v.is_unspecified()
                    || (v.segments()[0] & 0xfe00) == 0xfc00
                    || (v.segments()[0] & 0xffc0) == 0xfe80
                    || v.to_ipv4_mapped().is_some_and(|v4| {
                        v4.is_loopback()
                            || v4.is_private()
                            || v4.is_link_local()
                            || v4.is_unspecified()
                            || v4.is_broadcast()
                    })
            }
        };
        if private {
            return Some(format!(
                "`{d}`: the node's own machine and network are not destinations"
            ));
        }
    }
    None
}

/// A package instantiated against the host's exports.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Package {
    /// The roles the instantiated package holds.
    pub roles: BTreeSet<String>,
}

/// What the host exports to a package.
pub fn exports() -> &'static [&'static str] {
    &HOST_EXPORTS
}

/// Admit a package's manifest: every binding it names must be one the
/// host has.
pub fn instantiate(m: &Manifest) -> Result<Package, String> {
    if let Some(i) = m
        .imports
        .iter()
        .find(|i| !HOST_EXPORTS.contains(&i.as_str()))
    {
        return Err(format!("no such binding: {i}"));
    }
    // **a package whose tolerances meet none of the host's versions is
    // refused at installation with the versions named on both sides**
    if !m.host.is_empty() && !m.host.iter().any(|v| HOST_VERSIONS.contains(&v.as_str())) {
        return Err(format!(
            "the package tolerates {:?} and this host offers {:?}",
            m.host, HOST_VERSIONS
        ));
    }
    if m.media_endpoints.len() > MAX_MEDIA_ENDPOINTS {
        return Err(format!(
            "a manifest declares at most {MAX_MEDIA_ENDPOINTS} media endpoints, not {}",
            m.media_endpoints.len()
        ));
    }
    if let Some(why) = m.media_endpoints.iter().find_map(|e| endpoint_refused(e)) {
        return Err(why);
    }
    if let Some(p) = m.media
        && p < MEDIA_PORT_FLOOR
    {
        return Err(format!(
            "a media port is {MEDIA_PORT_FLOOR} or above, not {p}"
        ));
    }
    if m.admin.len() > MAX_OPERATIONS {
        return Err(format!(
            "a manifest declares at most {MAX_OPERATIONS} administrative operations, not {}",
            m.admin.len()
        ));
    }
    if m.templates.len() > crate::grant::MAX_TEMPLATES {
        return Err(format!(
            "a manifest declares at most {} templates, not {}",
            crate::grant::MAX_TEMPLATES,
            m.templates.len()
        ));
    }
    let mut named = BTreeSet::new();
    for op in &m.admin {
        if let Some(why) = op.refused() {
            return Err(why);
        }
        if !named.insert(&op.name) {
            return Err(format!("`{}` is declared twice", op.name));
        }
    }
    // **a row could not encode them all** (`resource-requirements.md` §3:
    // at most 64 application roles per resource, and a node "refuses to
    // materialise a row it could not encode").  Asked here, the operator
    // hears about it at installation rather than at configuration, which
    // is earlier still
    if m.roles.len() > MAX_ROLES {
        return Err(format!(
            "a package declares at most {MAX_ROLES} roles, not {}",
            m.roles.len()
        ));
    }
    if m.roles.iter().any(|r| {
        r.is_empty()
            || r.len() > 32
            || !r
                .bytes()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_' || c == b'-')
    }) {
        return Err("a role name is [a-z0-9_-], 1 to 32 bytes".into());
    }
    if let Some(r) = m
        .roles
        .iter()
        .find(|r| RESERVED_ROLES.contains(&r.as_str()))
    {
        return Err(format!("{r} is reserved for the node's own evaluation"));
    }
    let mut named = BTreeSet::new();
    for t in &m.templates {
        if let Some(why) = t.refused(&m.roles) {
            return Err(why);
        }
        if !named.insert(&t.name) {
            return Err(format!("`{}` is declared twice", t.name));
        }
    }
    Ok(Package {
        roles: m.roles.clone(),
    })
}
