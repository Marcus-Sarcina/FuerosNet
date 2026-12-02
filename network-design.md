# Reconfigurable-Hierarchic Trust Network — Design Document

## Preface

I have produced this document and its subsidiary files with the assistance of
generative AI, primarily Anthropic's Opus 5 model circa late Summer of 2026. While
the high level concept and most of the structural innovations it contains are mine,
I will not pretend that I would have been able to elaborate and validate a design of
this complexity by my own efforts alone. Utilizing Claude allowed me to benefit from
a far wider and deeper base of cryptography, networking, security architecture, and
software design knowledge than I could have obtained by my own efforts in a
reasonable timeframe.

This project describes one of several such platforms I have conceived in the years
since 2009 when my experience being hired at US Airways first exposed me to the
inefficiencies of corporate administration and most especially since 2012 when my
first encounter with Bitcoin launched me into a near-constant daydream about the
potential of cryptographic signatures to structure distributed institutions. The
root of this obsession may go back even farther, to my early exposure to role
playing games and later early MMOs, which inspired me to meditate on the
interactions between systems of rules or incentives and emergent social behavior.

A previous attempt at such a project can be seen in Sarcina (sarcina.co), my concept
for a distributed labor platform. Despite valiant effort by a very talented
co-founder (who may not wish to be named here), development of Sarcina stalled when
the volume of design and development effort it required out-scaled what unpaid,
part-time contributors could bring to bear. With that lesson in mind, my new hope is
that I can today realize some of these daydreams as operational systems with the aid
of generative AI.

Like many people today in 2026, I recognize that the advent of generative AI has
broken some crucial assumptions that our larger society and conventions of behavior
relied upon. You used to be able to trust that when a document or piece of media
consumed your attention, there was a human behind that content who had invested a
level of effort at least equal to your effort in consuming it. It was true that
broadcast media might "consume" millions of hours of attention for content that took
mere hours or days to produce, but since popularity was itself earned by people's
appreciation of a certain thing, it remained true on balance that the human attention
devoted to a work was tethered to its ability to deliver some positive value.

Today though, a person lacking skill or insight or even interest
can, with a few sentences of prompt, generate a firehose of content costing an
audience more to dismiss than it cost to produce. That is why, of all the ideas for
distributed systems bouncing around in my head, each with varying rules and
dynamics, I chose to implement this one as my first AI-assisted project: This is the
system which most crucially anchors trust and attention in the ACTUAL scarce
resource: Human attention and human social relations.

~ A. Marcus Zuech,
Aug. 2026

---

**Status:** Design, with a reference implementation under way.

**Specified.** Topology and transactions; the archive, its genesis rule and its
merge semantics; proof of presence, including selection by recognition; addressing, resolution and routing; session establishment, failover and the
transport handshake; the trust model; the resource layer — object, permission
scopes, catalog, abuse reporting, credential, and request framing; group
operations. Encoding for all of it is in
`wire-format.md`.

**Not specified.** Nothing currently blocks a subsystem (§22.1). End-to-end payload encryption is the split seal
(§14.2.4), composed from standard hybrid encapsulation rather than a new
primitive. **Nine parameters
remain unset** (§21.1), sorted by how provisional they actually are in §21.1.1, and
none of them currently hardens on first deployment. **The test vectors are
canonical** (§23.4): regenerated under the specification pins whenever the
encoding changes, and what an implementation is held to byte for byte.

**Everything currently open is consolidated at §22**, classified by what it
blocks.

**Reading order.** §1 for what this is and what privacy level it targets, then §2 for
the vocabulary everything after it assumes. §3 and §6 for the shape; §7–9 for proof of
presence, which is the scarcity mechanism everything else rests on; §10 for the
archive; §11 for resources, which is what the network is *for*. §17–19 record what is
known to be weak, and §20 what the design rests on that is not established here (read
that before trusting any quantitative claim). **Appendix A** carries the conventions
the rest of the document is written to: normative vocabulary, where invariants live,
and what a client does without asking.

## Document set

| Document | Authoritative on |
|---|---|
| **`network-design.md`** (this file) | **What must be true.** Protocol, topology, trust, security and privacy analysis. Wins over the others on any disagreement |
| `wire-format.md` | Encoding: bytes, schemas, canonical form |
| `light-client-requirements.md` | What a participant's client must do |
| `infra-client-requirements.md` | What an operator's software must do, including package hosting |
| `resource-requirements.md` | What a resource must do to conform, and the credential and request framing it receives |
| `change-log.md` | History. How the design reached its current form |
| `test-vectors/` | Canonical vectors: encodings, hashes, signatures, selection arithmetic. Spec-derived, reproduced by an independent harness, regenerated under the specification pins; a disagreement with the specifications is a finding against one of them (§23.4, `wire-format.md` §13) |

**Requirements documents contain no protocol facts.** They cite sections here
rather than restating them, because a restated fact is one that will drift.

**Appendix B** records alternatives considered and declined; read it before
re-proposing anything. The chronological history is in **`change-log.md`**, and is
not needed to understand the design as it stands.

---

## 1. Thesis

*Four terms appear in this chapter before §2 defines them: a **patron** adopts
**subordinates** into a tree-shaped **subnet**, and a **trust horizon** (the
introductory chapters say **Dunbar Org**) is the two-edge neighbourhood around
a node. §2 is the vocabulary everything else assumes.*

**Anchor trust and attention in the resource that is actually scarce: human
attention and human social relations.**

Every system that allocates credibility has to meter it against something costly,
or it gets flooded. Proof-of-work meters against electricity. Platform reputation
meters against account age and engagement, both of which are cheap to manufacture.
This design meters against **time spent in another person's physical presence**,
which is the one input that does not scale with capital, automation or generated
content. A person has a fixed number of hours and can spend them in one place at a
time.

Respect for the autonomy of individuals and the self-determination of human
communities requires that they be free to form their own views and assemble their
own networks of trust. A system that decides centrally who is credible has taken
that away, whatever else it provides. So:

**Build a peer-to-peer network that requires no global trust and no globally shared
state**, so that multiple graphs of any size can coexist, partition and merge
arbitrarily over time.

The metering choice and the autonomy commitment reinforce each other. Because the
meter is a physical meeting, evidence is produced by the people who were there
rather than by an authority observing them, and there is no one standing above the
participants to appeal to even if someone wanted one.

Our security and privacy model aims to track that of physical-world affiliation:
people belong to subnets roughly as they belong to companies, clubs, churches and
families — public but not centrally registered. Someone determined enough can
profile your physical-world affiliations, and it is expensive, manual, per-target
work that no single breach short-circuits. That is the level being aimed at. Not
anonymity, which §4 rejects outright, and not the stronger guarantees a network for
evading a state would need.

We see this as a security win rather than a compromise. It lets people affiliate in
digitally legible ways, and so to get the benefits of modern computing, without a
central platform operator existing as both attack surface and potential attacker.
Moving your affiliations and services off commercial platforms makes you a
materially harder target even if the replacement is only as private as the physical
world, because the replacement has no honeypot.

We see this as a win for democracy and self-determination because centralized
platforms capture margin in most cases by displacing more local and accountable
intermediaries (small businesses, local institutions, families, friend groups,
third places, civil society) and retaining value that used to sit there. Rebuilding
intermediating institutions in a post-internet era requires a network whose
structure follows human relationships and physical proximity while supporting
services competitive with centralized alternatives.

The guiding idea: *strong interfaces can replace shared truth*. Any number of
incompatible interpretations of reality can coexist productively so long as the
data model through which they communicate is well-specified. Cooperation does
not require agreement on a universal ledger. It requires a well-specified boundary
object. (Cf. Star & Griesemer on boundary objects; Masnick,
"Protocols, Not Platforms"; the end-to-end argument.)

### 1.1 Visibility replaces enforcement

**A network can only enforce where there is shared state.** Enforcement needs a
party with authority over both the actor and the observer; that party is exactly
what a design refusing global state does not have. Giving disparate groups the freedom
to self-organise therefore means giving up the ability to bind them, and
**visibility becomes the answer to divergent policy.** You cannot make anyone
behave. You can make behaviour legible, and let every party decide independently
what to do about it.

**The diagnostic, for implementers:** *is there shared state between the party who
would enforce and the party who would be bound?*

- **Yes** → enforcement works. A patron (§2) countersigns, so a patron can refuse.
  Within a subnet there is enough shared state to make rules bite.
- **No** → stop trying. Put the distinction in the evidence schema so it is
  visible, and let policy weight it.

**This is why the evidence schema is the one thing that cannot be pluggable**
(§6). The schema is the interface; policy is the interpretation. A distinction
the schema cannot express is one no policy can act on, so "make the difference
visible" is a *schema* requirement rather than a documentation one.

The pattern has been the answer four times over, each arrived at separately
before the principle was stated:

| Cannot be enforced | Made visible instead |
|---|---|
| Peering, since a node may simply not peer | Peering transactions are public; a node without peers is observable and policy-discountable (§12.7.5) |
| Retention promises, since local storage is beyond reach | Retention is committed in the record, and §7.5.2 converts the commitment into a structural consequence for compliant clients, so an honest client's obligation is public. **Against a hostile client this is neither enforceable nor detectable.** See P13 and §13.7.1. An honest example of the limit of visibility-in-place-of-enforcement |
| Client integrity, since attestation would mean trusting a manufacturer | Carried as a record attribute for policies to weight, not a requirement (§7.8) |
| **What an adoption's evidence is worth**, since no object can show that a meeting really happened or that a countersigner really was the patron | §6.1.1 requires one of three named alternatives and they are **different objects** (`wire-format.md` §4.1 fields 6, 8 and 9), so an observer sees which was offered and weighs it (§16.1). *That some evidence is present is enforced; which, and how good, is made visible* |

The network is intended to **formalize real-world relationships**, not replace
them. It assumes and depends on a significant face-to-face human component.

> **We do not produce trust. We capture and formalize it, so it can be leveraged
> as a computational input.**

That sentence settles a whole class of scope questions before they are asked. The
network is not a governance layer, a reputation bureau, or an adjudicator of
conduct. It memorialises and operationalises relationships **as they occur in the
real world**. Where a proposed feature would have the network *decide* something
about people rather than *record* something they did, it is out of scope by
construction. §6.2.2 shows how it disposes of an apparent gap.

A useful one-line framing for engineers: **a reconfigurable PKI**. X.509 already
builds hierarchical certification paths, each certificate's issuer being the
subject of the next (RFC 5280); the innovation here is that
subjects can unilaterally defect from their authority and reattach elsewhere,
and nobody is obligated to accept any given root.

A useful framing for everyone else: **each Dunbar Org is a team you have
joined** (§2), and membership in one is not exclusive of others.

> **Vignette V1 — The teams you're on.**
> You belong to a company, a bowling league, a family, and an open-source
> project. Each grants you local access and privileges. Each forms its own view
> of you, and being respected in one does not automatically make you respected in
> another; your bowling league has no opinion on your code review. But the
> memberships overlap in people, and that overlap is how reputation actually
> travels: someone from work who also bowls can vouch across the gap. Nobody
> maintains a global registry of who you are; each team knows what it knows.
>
> *Illustrative. The formal version is flow across shared vertices (§16.2).*

**Two distinct axes, easily conflated:**
- *Membership plurality*, meaning presence in several subnets at once. Ordinary;
  the protocol names the subnets and models nothing across them (§3.1.1). The
  teams analogy explains it.
- *Key forking*, meaning one archive with two live keys. Orthogonal to plurality,
  and
  closer to using the same password on two mutually non-interacting sites, then
  changing it on one. See §9.0.2.

### 1.2 Security Expectation Tiers

| Layer | Target |
|---|---|
| **Resources** (§11) | Where strong security belongs. An application knows what it is protecting and can implement whatever it needs |
| **Transactions visible within a subnet** | Moderately secure, protected principally by **disaggregation** rather than by cryptography |
| **The global network** | **No more secure than the internet itself.** Nothing here assumes the wire is private |

Security expectations follow physical-world affiliations as described in §1.

#### 1.2.1 Three properties the design relies on and does not otherwise state

Load-bearing and emergent rather than mechanisms: nothing enforces them, and
several arguments elsewhere assume them.

**Cheap fabrication is a privacy feature, not only a weakness.** Because fully
convincing fictitious subnets are possible, even a solidly documented package of
correlated evidence remains deniable: Sybil attackers inadvertently contribute to
the deniability of every record. The boundary that keeps this from contradicting
§17.3: **forging evidence about a specific real person is hard**; it needs their
signature, and the ceremony machinery exists to keep it hard, while **fabricating
a whole fictitious graph is easy.** The deniability therefore lies in the graph,
not in any signature: a package showing that someone met fifty people is
indistinguishable from one where forty-nine are fictitious, unless the evaluator
can reach those people independently. A distant evaluator cannot; a local one can —
the same asymmetry §16.1 builds trust on.

**Trust emanates from the user, so a subject's confidence in their own evidence is
better founded than an attacker's, even when both hold the same information.** A
participant knows which meetings happened; a holder of identical records knows only
what the records say, with no way to separate real from fabricated without
independent reach into the graph. This is why trust is per-observer (§16.1) rather
than a global score: the same evidence genuinely supports different conclusions for
differently-placed parties, and a global number would have to discard that
difference. **This is a primordial design parameter, not an empirical claim the
document defends**: the network concept was created to reify a model of
observer-relative trust [author, 2026-09-02].

**A user's baseline exposure to surveillance is the floor of their overall
security.** The design does not aim at absolute confidentiality. It treats the
exposure a person already accepts as the level to beat, and attempts to be at least
marginally more secure along each vector of attack than a non-user's equivalent
activity:

| Attack | Conventional cost | Here |
|---|---|---|
| Read someone's photographs | Take their unlocked phone | Take their phone, defeat archive encryption, **and obtain a capture key from each person depicted** (§7.5.2) |
| Log someone's whereabouts | Follow them and photograph them in public | Gain enough trust to be admitted to their subnet, then attend a ceremony |
| Learn who someone associates with | Read their social platforms | Reach inside their horizon, or compromise a party who already holds it |

**This is what makes the privacy findings sortable.** "An attacker with the device
sees everything" reads as a defect against a hypothetical zero-disclosure system;
against the floor, the question is whether that attacker sees more than they would
from any other phone, and mostly they do not. §19's register should be read
against this floor.

#### 1.2.2 Whom the floor protects against, and where it does not

Surveillance is not one activity, and a design that treats it as one will defend
the wrong thing. Three classes are worth separating, because the network stands
differently against each and because the difference is not a matter of degree.

**Indiscriminate and untargeted.** Bulk collection for research, advertising,
sentiment analysis or market intelligence. Nobody here is looking for a particular
person; the value is in volume. This is the class the network resists most
naturally, because there is no store to collect from. The possibility of
synthesised subnets further devalues whatever is gathered, since the collector
cannot tell fabricated activity from real.

**Indiscriminate but targeted.** Intelligence services, secret police, immigration
officers, employment screeners. This class wants information about a **specific
subject**, and whatever standard it answers to is **not one the subject can
invoke at the moment of decision**. An officer will
refuse you entry because your device holds photographs of you somewhere
compromising, and will refuse you exactly as readily whether or not those
photographs are signed and witnessed. **To this class, cryptographic attestation
adds nothing**; on-device encryption is a real defence and attestation is not an
enhancement.

**Discriminate.** A police department or investigator building a case that must
survive examination under rules of evidence, with some standard of due process.
This is the only class for whom attestation adds value, and it is also the class
that suffers from the reduced epistemic value of network data, since the same
fabricability that devalues bulk collection is available to a defence.

**The design's exposure differs sharply across them:**

| Class | Who | What defends | Does attestation help them? |
|---|---|---|---|
| **Indiscriminate, untargeted** | Bulk collection for research, advertising, sentiment or market intelligence | **Disaggregation.** There is no store to walk (§19.1.1), and the fabricability discount further devalues whatever is collected | **No.** Bulk collectors do not verify signatures |
| **Indiscriminate, targeted** | Intelligence services, secret police, immigration officers, employment screeners — wanting a specific subject, accountable to no evidentiary standard | **On-device encryption**, and nothing else. The decision is not evidentiary | **No.** An officer refuses entry over unsigned photographs exactly as readily as over signed ones |
| **Discriminate** | Police, investigators, litigants — needing a conclusion that withstands examination under rules of evidence | Disaggregation, plus the **fabricability discount** (§1.2.1), which is a defence that operates *inside* their standard | **Yes, and only here** |

**So the evidentiary-weight cost is narrower than it first appears.** An archive is
durable and non-repudiable where a camera roll is not, and that is a real
difference, but one **only the third class can spend**. Against the
second, which is where most people's realistic fear lies, a signature adds nothing
an unsigned photograph did not already supply, and encryption is the whole defence
either way.

**The discount also applies to the classes least able to defeat it.** A signature
proves a key signed, not that a person exists, so a subject can say a subnet was
synthesised, and a **remote** examiner cannot distinguish that from a real one.
Classes one and two are remote from the subject's graph almost by definition. Class
three can reach counterparties and defeat the discount, and is also the only class
bound by rules that constrain what it may do with the result.

**Where the cost is real and unoffset**: an attacker in class three who obtains an
archive gets **signed assertions about who someone met**, which no camera roll
provides, and who can afford to check them. §1.2.4's concession stands for that
case and should not be read more broadly.

#### 1.2.3 Not a platform for evading the state

This is not built for crime or insurgency, so the threat model of an anonymity
network does not apply. Someone committing crimes on this network would not be
doing it at the layer this document specifies; it would be inside a resource,
which can implement whatever additional obfuscation its authors choose. **The
network layer's job is identity and trust, at a cost the design aims to keep low
enough that resources can build strong security on top of it.**

#### 1.2.4 Four honest limits on that target

**Where affiliation is itself the incriminating fact, this design offers no more
protection than the physical world, and no less.** The attacker who punishes
affiliation alone is §1.2.2's second class, indiscriminate-but-targeted, and to that
class cryptographic attestation adds nothing. What such a user's exposure turns on
is *discoverability*, and the network makes subnet membership discoverable roughly
as a church or club is: visible to members and neighbours, enumerable by no
stranger (§12.4). The regulator is therefore the same one the physical world
offers: circumspection about which subnets you visibly join. Users needing more
than circumspection need anonymity, which §4 rejects; this is not a cryptoanarchy
platform. The residual delta — signed records are durable and machine-readable once
obtained — is the third limit below, and it is spendable only by §1.2.2's third
class.

**Strong security lives at the resource layer.** Network- and resource-layer
security protects the interests of organisations that run resources, and is less
provable from the perspective of an individual who reaches the network and its
hosted services through someone else's infrastructure. The middle tier is the
weakest, and so a user's security posture is managed primarily by their own
behavior: which subnets they choose to join, and which activities they trust to
each subnet.

**Physical affiliation is discoverable but deniable; this is discoverable and
signed.** The security of a user's affiliations then reduces back to the security
of their key and their disclosure choices. The benchmark is therefore not quite
met, insofar as a disclosed record or a compromised key means the network
reproduces the discoverability of physical affiliation while removing its
deniability. Non-repudiation is accepted as a cost separately (§19.7), and
§1.2.2 narrows this: the cost lands on the classes least able to exploit it.

**Disaggregation defeats bulk collection, not targeted assembly.** Physical-world
profiling is expensive both in bulk and per target. This design is expensive in
bulk and comparatively cheap per target once an observer is inside the relevant
horizon, which is what C4 and C7 in §19.8 describe. The per-target cost is real;
the per-record processing cost — a parse and a signature check — is assumed small
beside it. An adversary who solves acquisition
solves everything downstream, but the compromise extends only to the compromised
user's activity within the subnets the adversary can see into.

### 1.3 The adoption path is cheaper than it looks

Consuming subnet membership as a credential is **structurally identical to
enterprise single sign-on**: an identity provider asserts a user with roles or
groups, and a service consumes the assertion. **Any SaaS supporting enterprise SSO
is most of the way to being usable here**, with the infra node as an unusual IdP.

**The identity-provider package is written largely once rather than once per
vendor**, covering the standard federation surface. It does not reduce per-vendor
work to zero. Vendors differ in claim mappings, tenant configuration, provisioning
expectations and occasionally in which identity providers they will federate with
at all. The claim is that **standard federation support turns an integration
project into a configuration task**, not that one adaptor works unchanged
everywhere (`resource-requirements.md` §5).

The burden still falls mostly off the vendor, which is what makes this among the
cheapest cases to reach. *"Vendors must build for us"* and *"vendors need only the
SSO they already support"* are very different propositions, and the adoption
argument should not be made without saying which one applies.

### 1.4 Primary use case

Most traffic is expected to be **non-logged activity within a user's two-edge
"Dunbar Org"**, using the network as a **DNS and SSL replacement** for naming and
authentication grounded in social attestation rather than in certificate
authorities. Protocol-defined high-importance transactions should be far less
frequent than one per 100 seconds per user.

This framing matters for engineering: the metric to optimize is **resolution
latency for a stranger's key**, not bandwidth.

> **Vignette V2 — An ordinary week.**
> Priya's phone spends most of its week talking to about a dozen people: her
> five direct reports, her patron, a couple of siblings she coordinates with, her
> brother's household two tiers over. None of that leaves her serving infra
> node's neighbourhood; it never climbs toward a root and never touches an
> anchor. Twice this month she reached someone she had met weeks before, and both
> times the brief wait was the only moment she noticed the network existed at all.
>
> *Note what does not happen here: there is no lookup from a name or a key alone.
> Reaching someone new means having been introduced, since the locator travels
> with the
> key, out of band (§12.3). That is a deliberate limit, not an omission.*
>
> *Illustrates assumption **A2** (Appendix B.2), which is unvalidated. If Priya's week
> looks nothing like this, and most traffic is long-range, then the control /
> payload split (§12.6.3), the f=10 cap (§3.2), anchor lookup rarity (§12.2) and
> store-and-forward sufficiency (§14.1.4) all fail together.*

---

## 2. Vocabulary

| Term | Meaning |
|---|---|
| **Node** | A participant identified by a persistent keypair |
| **Patron** | A node's immediate upstream node |
| **Subordinate / down-line** | Nodes beneath a node in the hierarchy |
| **Sibling** | A node sharing the same direct patron |
| **Infra node** | A node running the server software on a statically routed device |
| **Light client** | The participant-facing client software, and by extension a node with no infrastructure of its own (§3.3). **Every user runs the client software, infra operators included**; it is where user actions happen, so the term names software, or a node's lack of a static device. It is never a tier and never a class of person |
| **Peer** | A user joined to this one by a peering record (§6.3): voluntary, cross-tree, carrying an encrypted backup and, where both run instances, a topology edge |
| **Anchor** | An ancestor a node names in its locator so a recipient can route to it, or itself: **a root self-anchors**, with an empty path (`wire-format.md` §2.1). Not a status a node holds — relative to whoever is resolving, and subject to that party's caching policy (§12.2, §12.7.3) |
| **Subnet** | The tree of authority under one root (§3.1), named by its **subnet id**: its root's scope id, the txid of the first adoption that gave the root a subordinate (§13.8). A locator carries the id of the subnet its position is in (§12.1), so one key bound in several subnets holds several positions that nothing confuses [author, 2026-10-15] |
| **Scope** | A patron's own subtree, wherever the patron sits: named by its **scope id**, the txid of the first adoption that gave that patron a subordinate in that subnet, latent while the patron has a patron and the subnet's own id once it stands alone (§13.8) |
| **Alias** | A display name a participant chooses for itself in one subnet, and a root chooses for the subnet; carried with the locator in a self-signed profile, hosted by serving infrastructure, never in a transaction, and never matched by anything (§12.8) |
| **Trust horizon** | Every node within a **two-edge walk** over adoption and sibling edges, centred on the observer. At f = 10, **221** (§15.1). Not a subtree, not a tier band, and not a fixed set — every user's horizon is different and centred on themselves. **The operative term in mechanical text** [author, 2026-09-01]; *Dunbar Org* names the same set where the thesis and theory chapters speak of it as a team |
| **Dunbar Org** | The introductory and theory name for a trust horizon — the framing *a team you have joined* (§1.4). Same set, same walk |
| **Witness** | A node nominated by the *counterparty* to notarise a presence ceremony (§7.1) |
| **Verifier** | A prior counterparty queried to confirm a subject's identity (§7.3) |
| **Presence record** | The signed artifact of a face-to-face ceremony (§8.1) |
| **Node identity** | A keypair, and for hybrid identities the pair of components bound together by the keyhash (§5.1). Swapping a component produces a *different* node identity |
| **Lineage** | The history an archive carries across rotations. A lineage may be claimed by more than one node identity at once (§9.0.2), which is why "an identity has one current key" is false, the *lineage* may have several claimants, though each *node identity* is exactly one keypair |
| **Resource** | A service, data store or application owned by a node, addressed relative to it, with access adjudicated by the requester's position (§11) |
| **Agent** | A resource with permission to act with respect to users and other resources; borrows all standing from its owner (§11.3) |
| **Contact** | A party a client holds (`light-client-requirements.md` §4.3): met, introduced, nominated, queried, serving it, declined or provisioned — by keyhash, with the alias it published where one has reached that client |
| **Line** | A patron relationship as the subordinate holds it: the patron, the series it runs on, and where it puts the subordinate. The subordinate's word for what the patron holds as an adoption it granted |
| **Instance** | An infra node as a client holds it: its keyhash and the addresses it answers at. *The instances you run* (`light-client-requirements.md` §10) are the ones this operator enrolled |
| **Meeting** | A presence ceremony (§7.1) as a client names it to the person standing in it; the same event, the client's word |
| **Rank** | What a key is in one subnet, read off the records it holds: the subnet's root, an operator in it, a patron in it and of how many direct lines, or none of these — in that order, which is how a client draws it. Not *standing*, which is a party's score under a policy (§16) |

---

## 3. Topology

### 3.1 Structure
- Persistent identities; **reconfigurable hierarchy**.
- **Within a subnet the authority relation is a tree.** Every **non-root** node
  has exactly one patron, and every node has at most **f = 10** subordinates.
  Roots have none, which is an ordinary state rather than an error (§12.7). Directedness and acyclicity are
  enforced within a subtree.
- **The ten are slots, and a path's last hop names which one.** A subordinate's
  index under its patron is the final nibble of its path
  (`wire-format.md` §2.1), so the fanout bound and the index range are one bound
  stated twice: ten values, ten subordinates, **one occupant each**. A patron
  issuing an adoption picks an index none of its open subordinates holds.
  **What enforces that is storage, not scrutiny** (§1.1): a holder keeps a row
  per patron slot and has nowhere to put a second occupant, so an adoption
  naming a filled one is refused by the shape of the table rather than by a rule
  someone has to remember to apply. Slots are counted per subnet, since §3.1.1
  leaves no cross-subnet fanout accounting to do.
- **Acyclicity is a property of the patron relation, not of connectivity.** The
  operational graph is a tree *with elaboration around replication, caching and
  failover*, and several of those edges are not parent-child:
  - **Sibling replication** (§3.4): lateral, authorised implicitly by the
    patron's adoption transaction.
  - **Cross-tree peering** (§6.3), which deliberately creates cycles in the
    connectivity graph. That is the entire point: a subtree hanging off one
    vertex has cut 1, and peering is what raises it (§3.4, §16.3). "Acyclic" would
    be a defect here, not a guarantee.
  So: **acyclic authority, deliberately cyclic connectivity.** Any statement that
  the structure "is a tree" refers to the first.
- Root nodes are **emergent, not a special class**. Today's root may sign on to
  a larger tree tomorrow.

#### 3.1.1 Subnet plurality is a power, not a right

A user can be bound into several subnets at once, and neither the protocol nor
any patron can prevent it. **This is an accidental consequence of other design
choices** (network partitionability, permissionless infrastructure and free
exit) rather than an intended feature. **The protocol names subnets and models
nothing across them** [author, 2026-10-15]: every subnet has an id (§13.8) and
every locator says which subnet its position is in (§12.1), so a client bound
in several holds several positions it can tell apart, label and address its
infrastructure under — and that is the whole of what is modelled. Nothing
compares, ranks or reconciles a user's bindings against one another, which is
what the deletions below protect.

> **Vignette V7 — A power, not a right.**
> Juries can refuse to convict against the evidence. Statutes do not generally
> grant this and judges do not instruct juries about it; it exists because juries
> are supreme on the facts and cannot be punished for their verdict. Lawyers
> therefore call nullification a *power* of jurors rather than a *right*, a
> consequence of other rules rather than a feature anyone wrote.
>
> Belonging to several subnets at once has the same shape. Nothing here grants it,
> nothing models it, and legislating it away would mean discarding the
> independence that produces it.
>
> *Illustrative. Implementers should build adoption; there is no "add second
> patron" command to build.*

**There is no DAG inside the network.** The graph is not globally continuous:
**the edge connecting a user's presence in two subnets passes outside the
network**, through local storage and the user's physical person. A DAG appears
only to an observer standing outside and looking at the human, a position no
node occupies.

**Addressing follows the postal model.**

> **Vignette V8 — Where the post office has no opinion.**
> You might have a home address, a work address, a place at the coast and a
> registered agent for your business. Each institution keeps its own address for
> you, under its own rules, with its own change-of-address form, and none of them
> arbitrates which is really yours.
> The post office has no view about which is really yours. It delivers what is
> posted to an address, to that address, and it will not redirect between them
> unless you file a change.
>
> You also do not hand someone all four when they ask where to send something. You
> give the one that fits.

**Each binding of a key to a subnet is an address**, its patron is privileged for
actions under that binding, and no node adjudicates which of a user's names and
addresses are legitimate.

**Consequences, all of them deletions:**
- There is no soft-fork transaction. Being adopted in another subnet is ordinary
  adoption (§6.1).
- Locators carry one `{anchor, path, subnet}` (§12.1); a protocol-defined
  transaction presents one name and one address, in one subnet. Mixing several
  would be a malformed introduction.
- No cross-subnet fanout accounting, no patron-privilege tiebreak, no down-line
  credit reconciliation.
- **Key rotation is per-subnet** (§13.6).

Applications may demand more. A security-clearance-style review might require
disclosure of every binding and past address within a look-back period. That is
**local application policy**, processed like any other application concern, never
adjudicated at the transport or network layer.

### 3.2 Why f = 10 (social, not technical)
Span of control in human organisations is often quoted near 7±2 for
interdependent work, though the management literature does not establish a
universal figure, and suitable spans range from 2–3 to 20+ with the nature of the
work. Treat ~8 as a **design heuristic, not an empirical constant**. 10 allows
an 8-person team with headroom so a new addition doesn't force a contemporaneous
exit. It also puts the two-edge neighbourhood at **Dunbar scale**: 221 at f = 10
(§15.1), against the canonical estimate of about 150 — Dunbar's original
95% interval ran roughly 100–230.

**The name is a heuristic anchor, not a bound**, and 221 overshooting 150 does not
weaken it — it still sits inside the original interval. What it fixes is the
**order of magnitude**: the population of a small village, or the students in an elementary school. Bigger than a household or an
extended family, smaller than a town or a nation state. Of the anchors available for
a social graph at this scale, Dunbar's is close enough, and the alternative is a
number with no intuition attached to it at all. **The cap applies to infrastructure nodes as well**, preserving the
property that an infra node is a *person's* node rather than a capacity pool.

This is affordable only because the tree carries control and attestation, not
payload, so apex load scales with churn and introductions, not with usage.

### 3.3 The infrastructure tier
- **An infra node's subtree holds at most L = 2 levels of non-infra nodes** —
  10 + 100 = **110** users. The levels are counted from the
  infra node and **do not compose**: a node one level down may hold subordinates, and
  *its* subordinates may not, since a third level would sit outside every infra
  node's horizon; nothing could acknowledge it, serve it, or connect it to the
  network. To go deeper, a node in that chain must associate its key with at least
  one statically routed device running the server software. The reason
  for the bound is below.
- **Each server corresponds to a user.** Infra operators are people.
- Expected deployment: container or VM image, mostly in cloud datacentres, each
  instance requiring a unique static IP. **No centralised operator.**
- **An instance serves one subnet, and an operator may run several** [author,
  2026-10-15]. A node's position is in one subnet (§12.1) and so is everything
  it serves, holds and forwards for its subordinates; a person bound in two
  subnets who wants to serve both runs two instances, each priced as above,
  rather than one node partitioned between them. Their client administers every
  instance they run and **assumes nothing from the fact**: holding a position
  in a subnet says nothing about running infrastructure there, and an operator
  in one subnet is an ordinary light client in the next
  (`light-client-requirements.md` §10).

> **Why there can be only 110 light client users under an infra node.**
> I will admit to having a particular social agenda with this project, and it involves
> scaffolding people to form meaningful working relationships they feel invested in.
> It's true that the ratio of paying to non-paying users implied by a 2 tier limit of
> non-infra subordinates will likely hurt the prospect for rapid uptake. But the social
> formation process I'm aiming for is actually helped by this in several ways:
>
> - More infra users means that memberships aren't cheap to give away. You have to
>   think about who your ten people ought to be and you have to consider whether those
>   people are likely to attract useful subs of their own. This creates a social
>   incentive to develop leadership and judgement and to reward it in others.
> - The smaller the fanout before someone has to pay real money discourages a
>   "celebrity" or "influencer" type culture. Even if you're good at earning attention
>   from the general public, you can't build a base of thousands of low-investment
>   consumers without building an organization of trusted subordinates and investing in
>   promoting those subordinates in turn. This rewards virtue and steadiness over
>   virality and genuine social relations over parasocial relations.
> - With fewer free memberships to give away, trees will tend to become more saturated
>   and opportunities to lead more distributed for those willing to invest in the
>   network. My hope is that this ultimately makes organizations who adopt this network
>   stronger as they'll not be able to grow on only a very few charismatic organizers
>   and so will be less likely to fall apart over any one departure.
> - A network that grows slowly but selectively and which filters for the steadiest and
>   most virtuous people will hopefully develop a reputation of exclusivity, making
>   people more willing to invest their best efforts and resources to obtain entry.

### 3.4 Replication
- **Siblings** replicate each other's topology and trust-bearing transaction
  history (up to f−1 = 9). Authorised implicitly by the patron's adoption
  transaction, with no separate agreement.
- Sibling replication provides **locality and latency, not fault independence**.
  Every replica set contained within a subtree has a vertex cut of 1 (the
  subtree root). Cousins share a grandparent; same problem one level up.
- **Depth beyond the floor is the operator's, and freely tunable** [author,
  2026-10-16]. The floor is what this section argues for; how much further a
  node replicates trades resilience against resource use, and no figure here
  would survive contact with a real deployment. **The reference client ships
  the floor plus one** and leaves it adjustable, to be refined by
  measurement rather than by argument (§21.1.1's freely-tunable class).
- Therefore **genuine redundancy requires at least 2 cross-tree peers** (§6.3):
  replicas reachable without traversing one's own ancestors. **This is a statement
  about what redundancy costs, not a participation requirement**: peering is
  voluntary (§6.3), zero peers is a supported configuration, and a node with none
  simply does not have the property. §21 records the same figure as a
  recommendation for that reason.
- **The peering record carries the ASN and the zone for each endpoint that runs an instance** (§6.3), so an
  observer can see whether two peers are *concentrated*, not whether they are
  independent, which neither can show (§17.3). **The pair is the unit, and the
  ASN alone would not be** [author, 2026-11-06]: an ASN names a company, and a
  company is not a set of distinct facilities — cloud regions are not
  necessarily separate places, and data centres cluster geographically for
  reasons of power, fibre and land. Dispersal by ASN alone remediates the
  **provider**: one legal order, one account, one firm's outage. Dispersal by
  ASN *and zone* also remediates **war, disaster, the power grid, the physical
  backbone and local government**, which attach to the place rather than to
  the company. **Independence is
  adversarial, not only operational**: a party with legal compulsion over one
  provider reaches every node hosted there at once, so concentration bears on
  metadata confidentiality and local-state integrity as much as on fault
  tolerance. Two nodes in
  different subtrees but the same availability zone are not, and most infra will
  live in a handful of clouds. The *selection process* of a foreign operator
  cannot be compelled; the resulting *concentration*, where it exists, is visible.
  The reference client prefers peers differing in ASN and region, and surfaces it
  when they do not, **but a difference is not a demonstration.** ASN and region are
  routing and geography, so peers differing in both may still sit under one provider
  and one legal order (§17.3). The check finds concentration it can see; it does not
  establish independence.
- Replication depth (how far up/down metadata propagates) should be computed
  from expected traffic. Floor: every user's topology and trust-bearing
  transaction history replicates on their nearest infra node and that node's
  siblings. **Payload queues do not replicate**: the mailbox is one node
  (§14.1.6), and siblings hold no queue state.

---

## 4. Scope

### In scope for v1
- Client software (light, end-user devices)
- Server software (always-up infrastructure nodes)
- Transaction types: **adoption**, which subsumes key rotation and transfer
  between patrons (§9.0, §6.2); **departure**, **disavowal**,
  peering, **proof of presence**, **series reissue** (§6.2.1,
  `wire-format.md` §4.6)
- **End-to-end payload encryption** to the addressed endpoint (§14.2). The
  endpoint may be another leaf, the patron, or a resource. Requirements sketched
  §14.2.4 specifies the split seal
- **Resources** (§11): object, permission scopes, service catalog, abuse
  reporting and the interaction protocol specified (§22.1, `wire-format.md` §11);
  the owner-movement rule stated (§11.2)
- **Self-chained transaction archive** (§10). Each transaction carries a hash
  of the subject's previous one, making sequence position tamper-evident
- Addressing, resolution, and routing
- Reference trust metric (flow-based)

**See also §23**, which lists areas the design does not yet address at all:
distinct from §22's open questions about mechanisms that *are* specified.

### Explicitly deferred
- **IPv6 endpoints, and prefix-based reputation with them.** v1 demands IPv4
  (§17.3): routable IPv4 is genuinely scarce and metered, which is the second leg
  of Sybil cost, and a 16-byte address in a `NetworkPoint` is malformed. IPv6
  dissolves per-address scarcity — a /64 holds 2^64 addresses, so admitting it
  means counting infrastructure by **delegated prefix** rather than address.
  **The package to adopt when revisiting**: the reputation unit is the /64 — the
  smallest end-site assignment RFC 6177 contemplates (it declines to fix a formal
  size and expects most sites to receive more), and standing anti-abuse practice (Spamhaus lists IPv6 at /64; M3AAWG recommends
  rate-limiting a range rather than an address, naming /64 as the typical
  smallest allocation), with larger delegations a per-observer policy
  choice (§16.1); the encoding is BGP NLRI form (RFC 4271, section 4.3) — `[length_bits,
  truncated address bytes]` — with trailing bits zero as this document's
  canonical-form rule (RFC 4271 leaves trailing-bit values irrelevant), one
  logical prefix one encoding;
  the assertion is self-made and weighed, not verified (§1.1), checkable against
  public routing data (RouteViews, RIPE RIS).
- **Hard-fork departure and forwarding.** A departing node tells its former patron
  where it went, and the patron forwards traffic still arriving for it — a courtesy
  stub with a bounded lifetime, so contacts *outside* the departing node's horizon
  keep reaching it across a move instead of failing. **Not in v1.** Building it
  needs a delivery message that does not exist — departure (`wire-format.md` §4.2)
  carries no locator and cannot, since departure and adoption are independent
  (§6.2), so a separate post-adoption notice would be required. It is unenforceable
  either way — a former patron may simply not forward, and a departing node may
  never send it (§1.1), and it costs a standing pointer to where a departed
  subordinate went, answerable to anyone who asks for the record's lifetime, which
  is the opposite of what departure is for.
  **Inside the horizon nothing is lost**: departure and adoption propagate as
  topology (§15), so a neighbourhood already holds the new position. The cost falls
  on distant contacts, who re-resolve from a higher ancestor (§12.3 Case 3) or are
  re-introduced, which is where §12.4 puts discovery anyway. *Revisit only with a
  delivery message and an accepted linkability window.*
- Transaction types beyond those listed above
- ~~Multiple identities per client~~ — **no longer deferred: built 2026-11-07**
  [author]. The protocol always permitted them (§13.7); what was deferred was
  the key management and the interface, and both exist — a device holds several
  identities with storage of its own for each, one of them acting for a meeting
  or an operator action and every one of them reading and acting inside its own
  subnets (`light-client-requirements.md` §2). A single-identity client
  correlates across subnets; a multi-identity one does not, with no wire
  difference between them
- **Autonomous-AI participation** (§23.2, *Autonomous participation*). Note this is
  deferred *participation*,
  not a deferred mechanism: an autonomous participant that bears its own costs and
  attends ceremonies is an ordinary node, so what is deferred is whether to admit
  one, not how (§11.3)

### Non-goals
- No tradable token. No asset to steal.
- No global ledger, no consensus, no canonical version of truth.
- No cold lookup of an identity by public key alone (§12.4; this is a
  deliberate property, not a gap).
- No anonymity. A user's real-world identity and physical presence is the token
  by which they buy trust. **This is not the cryptoanarchy platform it
  superficially resembles.** It shares the decentralisation and refuses the
  pseudonymity.
- Not a universal architecture. It deliberately favours in-person, long-running
  relationships, and serves weak-tie-only participants worse (§9.3).

---

## 5. Cryptography

Post-quantum from the start, tiered by how long authenticity must hold.

| Layer | Choice | Why |
|---|---|---|
| Transport (hop) | **QUIC + TLS 1.3, group `X25519MLKEM768`.** Peer authentication by raw public key (RFC 7250); where the presenting device holds no seed, that key is a delegated one bound to its identity by the attach (§23.3, `wire-format.md` §8.2) | "Harvest now, decrypt later" is a real threat to confidentiality. The hybrid group survives either primitive failing. Identities here are keyhashes and there is no CA, so X.509 has nothing to validate against, which is also why a delegation is carried in the attach rather than in the handshake, raw public keys having nowhere to put one |
| Payload (end-to-end) | **The split seal: hybrid encapsulation to the recipient's key and to its serving node's** (§14.2.4) | Each half is the transport's own hybrid; the node's half rotates daily and is deleted with the message, so a recorded ciphertext outlives every key that opens it |
| Identity keys | Hybrid classical + PQ (§5.1) | Long validity window justifies the cost |
| **Every transaction retained in the archive** | Post-quantum | §5.1 |
| Evidence embedded inside a signed body | Classical | §5.1 |
| Session-layer traffic, never retained | Classical | Nothing relies on these signatures once the session ends |

**Sizing.** ML-DSA signatures run 2,420 / 3,309 / 4,627 bytes for ML-DSA-44/65/87
against Ed25519's 64 — 38× / 52× / 72×. **A hybrid signer costs the sum, not
double the post-quantum figure**: 3,373 bytes at ML-DSA-65, since only one of its
two entries is post-quantum (§5.1). A presence record with ~10 signers is
**~35 KB at ML-DSA-65**, ranging roughly 26–48 KB across parameter sets. At a few
hundred records per user per decade that is under 10 MB lifetime, against local
stores already holding the photo archive (§7.5). A transaction envelope is
roughly 8 KB.

**Consequence for the anchor table (§12.2):** it stores *key hashes*, not full
public keys. Full material — 1,984 B per anchor, ML-DSA-65 beside its classical
member — runs to ~238 MB for 120,000 anchors: ~9.5× the 25 MB budget, and
~40× the keyhash-only index.

### 5.1 Hybrid identity, and what must be signed with both components

An identity's keypair has **two components, classical and post-quantum**, and the
**keyhash covers both.** So neither can be swapped without producing a different
identity. Naming a category is not enough to implement: without this, two
implementations disagree about which key's hash *is* the identity.

**The rule:** any signed object whose authenticity must remain security-relevant on
the post-quantum timescale requires both components, as does any operation that
changes the identity being authenticated. Objects whose relevance expires before
that horizon may use the classical component alone.

**A signed object requires both components whenever its authenticity must survive
for as long as it can be presented as evidence.** In this design that is every
transaction, because the archive makes any of them presentable indefinitely. The reason is §10's chain: **verifying a history means verifying the
signatures on its records**, so an evaluator checking a five-year prefix relies on
five-year-old signatures. **Reliance does not expire while an archive is
presentable**, which is the identity's lifetime — signatures here are not
short-lived merely because the transaction was routine.

The property this protects: once classical signatures are forgeable, §10's
guarantee that a record's *position* cannot be altered fails, because fabricating a
record requires only forging its counterparty's signature. **A PQ-signed archive
head does not rescue it.** That proves the holder asserts a chain, not that the
counterparties signed its records.

**Evidence embedded inside a signed body stays classical**, and this is a
deliberate limit. Verifier responses and subject countersignatures sit *inside* a
body the envelope signature covers, so substituting either breaks that signature.

**An old-key proof is not in this class.** It is the prior identity
**authorising a change to itself.** The operation
§5.1's rule names explicitly, rather than evidence supporting someone else's
decision, so it carries both components like any other identity operation
(`wire-format.md` §4.1). Their authenticity is protected transitively and need hold
only until the receiving party decides; afterwards what an evaluator relies on is
*"the patron accepted this"*, attested by the patron's own hybrid signature.

**That justification fails where the decision is a permanent identity change.** A patron's hybrid signature preserves *that the patron
decided*, not *that the evidence was true*. Once the classical primitive is
forgeable, an attacker forges the one `match` a rotation structurally requires,
induces a patron to accept it, and **the forgery is sealed inside an authentic
post-quantum record that outlives the primitive that produced it.** The evidence
expired; the identity change it caused did not.

**So verifier responses inside a `Recovery` block are hybrid**, unlike every other
embedded signature. The cost falls where the argument below assumed it would not:
a rotation is rare, and ~10 responses at 3,373 B is ~34 KB rather than the ~211 KB
that figure was computed against for 32.

**Everywhere else the original rule stands**, because everywhere else the decision
an evaluator relies on can be revisited: a presence record's weight, a resource
grant, a currency attestation. **Only an identity replacement cannot be undone by a
later reader.**

Without that limit the cost is prohibitive rather than acceptable: a rotation
adoption may carry 32 verifier responses, each with two embedded signatures.
Hybridising all 64 costs 64 × (64 + 3,309) ≈ **211 KB** against ≈ **4 KB** as
classical, a fifty-fold increase on a single transaction.

**Degradation is bounded, and bounded where it matters.** Breaking the classical primitive lets an
attacker forge session-layer traffic and embedded evidence in flight, but not
presence records, key rotations, identity changes, or any archived transaction.

### 5.2 Implementation constraint: PQ crate maturity

RustCrypto provides `ml-dsa` (FIPS 204) and `ml-kem` (FIPS 203), both pure-Rust
and `no_std`, so a wasm32 target is viable **for the primitives**. **Both carry
explicit notices that they have not been independently audited**, and the
alternatives (`fips203`/`fips204`) describe themselves as experimental and
use-at-own-risk rather than making the same statement about audit. `aws-lc-rs` now exposes both
ML-KEM and ML-DSA on AWS-LC's FIPS lineage — a production-oriented native
route, but offers no browser-wasm target, which sharpens the split below
rather than closing it [2026-09-02].

**The browser gap is the transport, not the primitives.** Native Rust
plausibly covers the full profile: rustls/quinn expose `X25519MLKEM768`, RFC 7250
raw public keys and 0-RTT, but browser `wasm32-unknown-unknown` today has no
production path for that stack: no UDP sockets for QUIC outside Chrome's
Isolated Web Apps, no ML-KEM-capable pure-wasm TLS provider this survey found,
and entropy through `getrandom`'s documented `wasm_js` wiring. Native and
browser conformance are **separate implementation targets** until that closes;
compiling the arithmetic to wasm is not the constraint.

This constrains the PQ tier rather than defeating it, but it should be stated
plainly: **the design's post-quantum choices depend on unaudited implementations.**
Browser wasm additionally needs `getrandom` / Web Crypto integration for entropy,
which is target-specific work to be tested rather than assumed.

**Constant time is an implementation requirement, not a property assumed of a
crate.** The ceremony keeps a counterparty's camera within arm's length of the
device for minutes and the record is signed before the two part, and IEEE S&P 2024
recovered ECDSA and SIKE keys from ordinary video of a power LED coupled to a
device's supply, from implementations whose running time depended on the key.
Signing, key agreement and capture-key derivation therefore run in constant time
on every target, and a primitive that does not is a regression whatever else it
offers. The coupling a phone display offers is assumed small and is unmeasured,
and the requirement does not wait on measuring it.

### 5.3 The hybrid key is pre-positioned, and what that buys later

**Carrying both components everywhere is provisioning, not only protection**
[author, 2026-09-26]. §5.1 requires both wherever authenticity must outlast the
post-quantum horizon, and permits the classical component alone where relevance
expires before it. The objects taking that permission are the short-lived ones:
a locator, which expires when the node next moves (`wire-format.md` §2.3); an
endpoint record, for the same reason (§7.6); a node key's signature, which
expires on rotation (§14.2.4.3); a subtree acknowledgement, which lapses with the
relationship it acknowledges; a currency attestation, which vouches that a key
is live now (§7.1); an anchor entry; a catalog entry; and the sender's
authentication inside the split seal (§14.2.4.2).

**The version is global and all-or-nothing** [author, 2026-09-26]. None of
those classes migrates on its own, and the list above is not a set of
independent triggers. **The protocol is designed and evaluated for security as
an interlocking system of message types**, so what one class carries is
reasoned about against what the others carry; a construction changed in one
place and not the others has not been analysed at all. Should a version 2 ever
be specified, it states a single version-2 construction of **every** class, and
an implementation speaks version 1 or version 2 and not a chosen mixture of
them.

**What the pre-positioning buys is that such a version costs no
redistribution.** The keyhash covers both components (§5.1), so every party
already holds every counterparty's post-quantum half; the transport already
negotiates `X25519MLKEM768`; and the split seal's encapsulations are already
hybrid. A
version that moved the short-lived classes to the post-quantum component would
therefore be a change of construction alone — not a key rollover, not a new
trust establishment, and not a change of anybody's identity. **That is the
return on hybrid identity that is easy to miss**, and it is the reason to carry
the second component in records that do not yet need it.

**One row would not need moving even then, for a reason that is not about the
horizon.** The verifier and witness signatures inside a presence record are
classical because they are evidence embedded in a hybrid-signed body
(`wire-format.md` §4.5), so forging one means forging the envelope that covers
it. They inherit the envelope's strength whatever the rest of the version
does.

**The migration itself is not designed here, and will not be** [author,
2026-09-26]. The schema version is the instrument (`wire-format.md` §3): an
unknown version is rejected rather than best-efforted, because a verifier that
cannot interpret a structure cannot establish what a signature covers, and
session capabilities are exchanged at the attach so that two peers operate
within what both support (`wire-format.md` §8.1). Parties exchange versions and
work at the earlier one; **carrying compatibility is the later implementation's
obligation, against the later protocol version.** Engineering a migration path
for a profile that does not exist would fix choices for a system nobody has
designed, and the mechanisms above already carry ordinary version skew without
making it a connectivity problem.

---

## 6. Transactions

Policy for evaluating evidence is pluggable. **The evidence schema is not.**
What a transaction contains, what each signature covers, and how history is
canonically serialised must be fixed, or nodes cannot evaluate each other's
evidence regardless of how compatible their policies are.

**Provenance must survive as typed categories.** A peering edge, a countersigned
transaction, and a face-to-face attestation are different kinds of evidence and
must remain distinguishable to any consumer of the schema, the protocol must
never pre-collapse them into a single scalar. This is a protocol requirement,
not a UI requirement: no interface can display provenance the data model has
already discarded, and the intended norm (trust flows from substantial
out-of-network history, not from having peered with a stranger) depends on the
distinction being queryable. What any given client *does* with that
distinction is entirely its own business, the published apps are reference
implementations and any number of alternative UIs should be expected.

### 6.1 Adoption
Patron accepts a new subordinate.

#### 6.1.1 Proof of presence and adoption

**An adoption requires evidence, in exactly one of three forms, and carrying
none makes it malformed** [author, 2026-09-05]:

- **a proof of presence between the two parties** — the patron met the node —
  named by that record's `txid`; or
- **the former patron's countersignature**, where the node is moving from a
  patron it already had to a new patron inside its horizon (§6.2). That
  signature does the job a meeting otherwise does:
  a party who has already vouched for this node vouches again, to a named
  successor; or
- **a rotation's own evidence**, where the adoption is a rotation (§9.1). A
  a rotation carries its presence half *inside* itself: verifier responses from
  a prior counterparty who **met the subject again**, so it neither needs nor
  takes a separate reference. **Rotation is adoption** (§9.0), and this is the
  form its evidence takes.

**The requirement is the point, not a cost the design regrets** [author,
2026-09-05]: *the aim is to incentivise people to meet face to face widely and
frequently*, and every mechanism that creates a trust-bearing relationship is
priced accordingly — rotation (§9.0.1, §9.1) and peering (§6.3)
all require a meeting outright, and adoption requires one unless somebody who
has already met you says otherwise.

**This is checkable by every validator identically**, which is why it can be a
structural rule rather than a policy preference. All three are facts about the
object: field 8 names a presence record, field 9 carries the former patron's
signature, and field 6 carries a rotation's own (`wire-format.md` §4.1). Neither asks a validator to
compute anything from its own topology, so no node rejects an object its
neighbour accepts — the rule `wire-format.md` §6.8 states for scopes and §3.3
for timestamps.

**What the former-patron route does not do is make the voucher's identity
structural.** A validator checks that the *named* party signed; whether that
party really was this node's patron is something an observer holding the
topology can confirm and one without it cannot, and it weighs the edge
accordingly (§16.1). Structural validity stays objective; the strength of the
evidence stays per-observer, as everything else here does.

§13.1 requires a ceremony before the formation adoption, and §9.1's rotation
depends on prior ones.

**Serving node carried at adoption.** An in-person adoption may carry the node
serving the subnet (`wire-format.md` §14.3.2, `light-client-requirements.md` §1)
— or, where a nodeless patron holds no node address for its own patron yet, its
adoption by that patron and that patron's key material alone — so the newly
adopted member learns its serving node or grandpatron key material without a
separate invitation.

### 6.2 Ending a patron relationship

**Formed bilaterally, ended unilaterally by either party.** Adoption (§6.1)
requires both signatures. Ending requires only one, from whichever side wants
out.

**There is no transfer transaction *type*, and there is a transfer** [author,
2026-09-05]. The two are not in tension, because what §6.1.1 adds is not a new
object: a transfer is **an ordinary adoption carrying the former patron's
countersignature** (field 9, `wire-format.md` §4.1), exactly as a rotation is an
ordinary adoption carrying the old key's proof. The former patron's signature
stands where a meeting otherwise would.

**A transfer is strictly in-horizon** [author, 2026-11-28]: the node, its
former patron and its new patron are each inside the others' horizons (§15.1).
The new patron is one such as the node's grandpatron, a sibling of its patron,
or a sibling or nephew of its own; a move further than that is a meeting, or
another step.
**That is what lets a statement stand where a meeting would** [author,
2026-11-28]: every node in a horizon trusts every other and carries its location
and key material, so an adoption agreed asynchronously, each party answering
when next on, carries the assurance of the adoption it succeeds. Each of the
three checks the rule against its own view before it agrees. A verifier
elsewhere checks the statement and not the distance, since no operation the
protocol defines depends on a node's own store of the topology [author,
2026-11-28].

**A transfer is three people's act, and not an automatic operation** like
refreshing a node delegation or countersigning a grandsubordinate's adoption
(Appendix A.3) [author, 2026-11-28]:

1. the old or the new patron's person proposes it;
2. the other patron's person agrees to it;
3. the node's person is presented with the adoption under the new patron, to
   sign or not.

The adoption is recorded as such, carrying the former patron's statement. It
needs no verifiers, because there is no in-person meeting, and no witnesses,
because there is no waiting period or verifier process to witness [author,
2026-11-28].

**Dropping is still not a network operation**, which is what §3.1.1 settles and
what the countersignature does not change: the protocol has no concept of a
node's *set* of patrons, so the transfer says "I vouch for this node moving to
that patron", never "and it has left me". Moving between patrons remains
**adopt at the destination, depart the origin**, in either order, with no
requirement to do both: the countersignature attaches to the first of those
and says nothing about the second.

**So a departure is still unilateral and still needs nobody's permission.**
What the former patron's signature buys is not the right to leave; it is the
right to arrive somewhere without meeting anyone. A node whose patron is
unreachable or unwilling departs exactly as before and is adopted at its
destination on a proof of presence, which is the ordinary path and the one
§6.1.1 exists to encourage.

There is likewise **no soft-fork transaction**. Being adopted in another subnet
while remaining in this one is ordinary adoption in that other subnet, invisible
here (§3.1.1).

#### 6.2.1 Departure (node-initiated)
Single signature: the departing node. Required for a node to become a root **by
its own action.** Without it, a node that adopts elsewhere remains in the old
subtree's view indefinitely, since adoption says nothing about existing bindings.
(Disavowal, §6.2.2, is the patron-initiated route to the same state.)

The old patron does not sign. **This is the escape hatch that makes exit a real
right**, and no rule may condition it on the patron's cooperation.

Each node signs a **sequence number** on every position change — and, for an infra
node, on every endpoint change (`wire-format.md` §2.3, `wire-format.md` §7.6). Not consensus, a
freshness test, letting any observer order a node's own competing claims without a
clock and detect a stale record a revocation failed to reach.

**It is a pair, `{series, counter}`, and only the counter is monotone.** The series is
an arbitrary label that orders nothing; records in different series do not rank
against each other at all. **A counter can be exhausted, and that is why**: whoever
holds a node's key can sign one record at the top of the range, after which no
successor exists and the node can never publish a position or endpoint change again.
Advancing to a fresh series is what repairs it, and a **series reissue is
countersigned by the patron** (`wire-format.md` §4.6), so the key alone cannot make
one, and a thief cannot follow the legitimate holder into a new series. Because the
series is arbitrary and nothing registers it globally, an attacker cannot pre-empt the
move either: it would have to exhaust a 2³² space and deliver every one of those
series to every party it wanted to block.

#### 6.2.2 Disavowal (patron-initiated)
Single signature: the patron. A patron whose reputation is charged for every
countersignature (§6.4) cannot be permanently liable for another party's
conduct. Without this the relationship would be voluntary on one side only.

**The disavowed node becomes a root**, with consequences in §12.7. **Disavowal is
positional**: it ends one patron-subordinate relationship and nothing else. The
node remains in the tree and may be adopted elsewhere within the same subnet —
which for several reason codes is the expected outcome rather than an exception.

**A party issuing a durable negative attestation must express its basis only
through a bounded, machine-interpretable category whose adverse character is
structurally visible, and must not attach arbitrary accusation text.** Free text
on a permanently signed record is a defamation surface with no recourse mechanism,
and a bounded vocabulary keeps the judgement evaluable by policy. Present encoding:
the reason is a code in a 64-value banded space (`wire-format.md` §4.3).

**Disavowal is the network's negative attestation, and the only one.** It is
public, carries a reason code half of whose space is explicitly *with prejudice*
(`wire-format.md` §4.3), and is **costly to the issuer.** A patron who disavows
loses a subordinate and stakes their own standing on the judgement, which makes
it structurally resistant to abuse: each disavowal costs the issuer a subordinate,
so the cost scales with the volume.

**No peer-to-peer equivalent exists, and none is planned.** Per §1, the network
does not produce trust; it captures and formalises it. When Bob defrauds Alice,
Alice stops dealing with him and tells the people she knows, on this network she
does exactly that: cessation, plus **payload** to her contacts. The warning travels
as a message between people, which is what it is. Making it protocol state would
mean the network adjudicating conduct, which is out of scope by construction.

**Loss of standing is already specified.** §16.5's inactivity decay means an
identity nobody transacts with loses derived standing, so cessation is a real loss
channel rather than merely an absence. It is slow and passive where fraud is fast —
but bounded rather than unbounded, since each victim was convinced by standing the
fraudster genuinely accumulated, and burning it is a one-time move.

**The reason code is information for the next patron**, not a broadcast to the
network. That is what determines whether re-adoption elsewhere is unremarkable.

**A disavowal is ordered by the patron's own clock.** It carries no subject
counter (`wire-format.md` §4.3) and needs none: it is the patron's statement about
its own subordinate slot, and every record of that slot — the adoption that filled
it and the disavowal that empties it — was written by the patron from one clock,
which is the one case where a timestamp orders reliably (`wire-format.md`
§10.2.2). The patron's own record of the relationship's status is what it
consults, and a re-adoption of the same node opens a fresh series in the same
way (`wire-format.md` §4.1). Against records other parties sign there is no
order, and §18.5 prices what that costs.

**There is no notice period.** A disavowal takes effect when it is signed. A
notice period could not be enforced: a disavowal is the issuer's own signed
statement and nothing stops them signing it whenever they choose, so an effective-at
date would state the issuer's intentions rather than anything a recipient can check
(§1.1).

**A disavowal that arrives ahead of the adoption it ends is held for it**, and
a holder whose memory for such things is bounded keeps it in preference to
anything gossip or a later locator distribution rebuilds [author, 2026-10-02]:
a reissue or an endpoint record returns on its own, where a disavowal let go
leaves open a relationship its patron closed (`wire-format.md` §10).

#### 6.2.3 Lateral and vertical shifts
Moving to a grandpatron or a patron's sibling is an **ordinary adoption whose
counterparty happens to be nearby.** Still no separate type: it is a transfer
in §6.2's sense, an adoption carrying the former patron's countersignature
(§6.1.1), which is the evidence the move offers in place of a meeting. The new
patron lies inside the old patron's horizon, as a transfer's always does (§6.2),
so it already holds the node's history through sibling replication (§3.4):
**no archive presentation is needed and trust history is preserved**. A new patron may still
run a fresh ceremony if they want one; that is their choice, not a requirement
the move imposes, and the reference client does not prompt for it.

**The countersignature is what makes this case cheap, and it is not free.** The
former patron has to be reachable and willing. Each ask waits at the serving
node of the person it is for, who answers when next on (`wire-format.md`
§7.10.4), so being offline delays a move rather than preventing it. Where it is neither, the move is
an ordinary adoption on a proof of presence like any other; nothing about being
nearby exempts a node whose old patron will not sign.

Derivable, not declared: an observer holding the relevant topology computes the
distance itself, and a self-asserted flag would only be something to lie about.

> **Vignette V3 — Onboarding a new hire.**
> A new engineer joins. One person on the team meets her in person, does the
> ceremony, and adopts her. That is the only face-to-face step anyone has to
> arrange. Over the next week the team shuffles her into the right place in the
> reporting structure: up a tier to sit under the team lead, or across to the
> group she'll actually work with. Because every one of those moves stays inside
> the replication horizon, her history comes with her and nobody has to meet her
> again to re-establish it. The network has no opinion about the org chart; the
> company does.
>
> *Illustrative. The trust-preserving property is derivable from topology, not
> declared (see below). The vignette assumes a fresh adoption carries a proof of
> presence, which §6.1.1 states as the expected default rather than leaving
> implicit.*

Expected uses are application-level: teams rebalancing, or onboarding by having
one member perform an adoption with proof of presence and then redistributing.
**The network is deliberately opinion-free about structure; applications built on
it will not be.** Reporting paths and org shape will matter to them even though
they matter to no protocol rule.

#### 6.2.4 Stranding
A departed or disavowed node cannot unilaterally reattach — adoption needs a
patron's signature, so someone must accept it. A node nobody will take is
stranded. Recorded rather than solved; same shape as §9.3 and the same answer.

#### 6.2.5 Cycle prevention
§3.1 requires a tree within each subnet. At bootstrap, mutual adoption is a
**likely accident** rather than an attack — two
friends setting up at the same time will each reasonably try to add the other,
making each simultaneously the other's patron and subordinate. Detection needs only local
state: check whether the proposed patron sits in one's own down-line, which is
inside the horizon (§15.1) for any realistic case and therefore already stored. The reference client must handle this as a normal
disambiguation prompt ("one of you must be the patron"), not as an error.

**Rejection is on positive knowledge only**: reject where local topology
establishes that the proposed patron is at or below the node, and never for absence
of knowledge. Beyond the horizon a node cannot know, and treating uncertainty as a
cycle would refuse legitimate adoptions.

**The partial-information case is answered by the rootward memo** (§15.2), and the
two mechanisms layer cheapest first. The check above catches the bootstrap accident
inside `h_store` at no traffic cost, and the disambiguation prompt resolves it
socially while both parties are present. The memo catches what neither reaches: a
cycle formed at a distance, where neither party holds the other in view.

**The memo makes the check local rather than global.** A general procedure looked
impossible because detecting a cycle appeared to need topology beyond one's horizon,
which is §1.1's *no* branch. It does not: a memo names the patron it speaks for, so a
node that **receives a memo naming itself, from below** is its own ancestor. The node
reads what it was handed rather than querying anyone.

**The failure-mode ordering is preserved, and it is why a memo is a hint rather than
evidence.** A memo is unsigned and derived, so acting on one directly would let a
fabricated memo sever a legitimate adoption — the false positive this section ranks
as the worse failure. **Detection is therefore confirmed against the detector's own
records**: the check fires only on the party the memo names, who signed the
transaction behind it and holds the slot it describes, so a fabricated memo fails
without asking anyone anything (`wire-format.md` §10.2).

**Residual, stated rather than hidden:** cycles are detected within a subnet and
nothing detects one spanning two, because §3.1.1 says nothing may. That is a
consequence of subnet plurality, not a gap in this mechanism.

### 6.3 Peering (cross-tree)
- **Voluntary and ad-hoc.** Unlike adoption, not required to participate.
- **The record carries each endpoint's network point.** Address, and where
  available the ASN and the zone, so **concentration** is observable rather
  than asserted (§3.4, §17.3). Independence is not: ASN is routing, not legal
  control, and a zone is a provider's own label for a place. **The two
  together are the unit** [author, 2026-11-06]: the ASN disperses the company
  and the zone disperses the place, and the risks that attach to a place —
  war, disaster, the grid, the backbone, a local government — do not stop at
  a company's boundary.
- **Two signatures, between two users in different subtrees** [author,
  2026-09-29]. Peering is a condition between users on the social graph, and
  what it carries depends on what each runs: where one or both are light
  clients it carries the backup below and the trust distance the required
  meeting already gives; where both run instances it carries a network
  topology function as well — the endpoints, and the concentration
  observability above. **The record names each peer by its network point
  where it runs an instance and by its locator otherwise** (`wire-format.md`
  §4.4): the one is how to reach a server directly, the other how to reach a
  light client through resolution, and each is what that peer has.
- **A peer's endpoint changes without the peering changing** [author,
  2026-09-29]. The peering record memorialises consent to peer; the address
  it carried is a snapshot, and static addresses move with hosting migrations
  and after disruptions. Peers therefore keep each other's *current* endpoint
  by exchanging `wire-format.md` §7.6's endpoint record directly — a light
  client its signed locator, held one per subnet since a user is bound into
  several at once (§3.1.1) — and no peering transaction is reissued for it.
  **When a user adds an instance, its endpoint goes to their peers**, and
  once both peers run instances they route to each other directly.
- **Peers reach for each other on a clock and when the network comes
  back** [author, 2026-10-24]. A peer that cannot be reached is no use as
  one, so a client dials each peer it holds no path to at the address it
  last offered, hands its own current address back over the path that
  opens, and on every contact exchanges what `wire-format.md` §7.10.3
  states: its locator, the peering record itself, a request for what the
  peer holds of it, and a fresh deposit where its dataset has moved.
  **The record goes with the greeting so that a peer which lost
  everything can be reached** [author, 2026-10-30]: a client restored from
  its phrase holds no record and takes nothing of a peer's from a party it
  holds no peering with; the record, signed by the two of them, is what it
  takes the sender as a peer by, the sender's material having come with
  its first message, and from then the rest of its dataset comes back
  from the blob the peer holds. **No node is needed for the restore**
  [author, 2026-10-30]: the peer dials the last address it held, presents
  its introduction first on the connection so a client that knows nobody
  can take it as a cold call, and speaks on that connection, whose
  transport is end to end between the two; the greeting, the record, the
  request and the return all travel direct. A node is needed only where
  the address moved, and a meeting with the peer serves the same.
  **The deposit and its return
  travel on the direct path only** [author, 2026-10-25]: a blob is larger
  than a relay's request frame (`wire-format.md` §9.2), the serving node's
  mailbox is for mail (§14.1.6), and a peer that cannot be reached
  directly is no use as one; where no path is held the deposit waits for
  the next contact that holds one, and the relay never carries it. **The
  interval is the client's own** (§21.1.1's freely-tunable class), and it
  is to be set low [author, 2026-10-25]: peering is not a bandwidth-
  intensive feature, restoring contacts is not time-sensitive, and a
  dataset that dribbles back from one's peers over a day after a device
  loses its storage is restored well enough. A user with several peers
  costs the network several rounds and restores several times as fast.
  The reference client's figure is a placeholder to be de-rated before
  release; the field-test build runs a minute, for the reason the
  witness window runs thirty seconds (§7.1): a test cycle at production
  values would be prohibitively slow.
- **It requires a proof of presence between the two peers** [author,
  2026-09-05], named in the record as an adoption names one (§6.1.1,
  `wire-format.md` §4.4). **No alternative applies**: §6.1.1's former-patron
  route exists for a node moving between patrons it already had, and peers
  have no such prior relationship to draw on: a peering edge joins parties
  who by construction share no position. **So peering is always priced in a
  meeting**, which is also what closes the question §16.3 once left open: a
  peering edge and a proof-of-presence edge now cost the same thing to
  acquire, and there is no asymmetry left for anything to price.
- **An audit is advisory, and never a trust input** [author, 2026-10-16]. A
  peer may challenge what it replicates for another and record the outcome
  (`wire-format.md` §4.4 field 7), and that is the whole of what an audit
  is: nothing in the metric consumes it, as nothing consumes concentration
  (§3.4). **Latency-bounded challenge-response cannot be made into
  evidence of storage.** The peer being audited controls the timing of
  anything routed through it, so it can inflate the baseline a challenge is
  judged against; and another replica holder can serve the block
  challenged, so what the audit shows is availability rather than storage.
  Run them **unannounced and randomised, indistinguishable from routine
  traffic, and calibrated over paths that do not traverse the auditee** —
  which makes an audit worth running and still not worth trusting. §1.1 is
  the whole reason: storage by a party you share no state with is not a
  thing this protocol can enforce.
- Attests investment in the network. **What it contributes to trust is the
  meeting it required, not a second edge beside it** (§16.2.1's collapse rule):
  the pair is joined once however many relationships join them. **At what
  capacity is §16.2.1's landscape question, not an edge-kind one**
  [author, 2026-09-04]: inside the two-edge horizon hierarchical edges are
  unthrottled, and beyond it trust flows equally over the hierarchical and
  the proof-of-presence/peering graphs, so a peering edge is worth what any
  other edge at its distance is worth (see §16.3).
- Carries a real cost: persisting the peer's data — **as an encrypted
  backup** [author, 2026-09-04]. What a peer holds is ciphertext, so the
  entrustment is of durability and not of readable content, and it is the
  one thing a peer gets that an ordinary acquaintance does not. **What a
  peer holds is the contacts and the transaction records, not the captures
  and never a secret** [author, 2026-09-29]: the sealed captures go to a
  desktop or third-party backup with the archive (§23.3), and the seeds go
  nowhere — they sit only on the devices their holder put them on
  (§23.3). **The blob is §13.7.1's envelope under the owner's own
  identity** [author, 2026-10-24], the same blob a desktop would hold, so
  a peer holds what it cannot open and the owner opens it wherever the
  identity is. **And it is a mirror the owner reconciles with on every
  contact**: the peer returns the blob it holds on request, and the owner
  takes from it whatever it holds and the owner no longer does — a record
  that verifies, a contact — replacing nothing it already has. A device
  that lost something between two contacts has it back at the next, and
  a device that lost everything has its history back once its identity is
  put on it (§23.3; `wire-format.md` §7.10.3).
- **It confers no scope, and does not extend the horizon.** A peering edge is
  **ungoverned**: permissionless, outside the tree, requiring nobody's authority and
  therefore carrying none of the subnet's. A peer is not in your trust horizon by virtue
  of peering, no scope reaches them (§11.2), and the region in §15.1 is built from
  adoption and sibling edges only. **Contributing to trust and conferring scope are
  different things**; this is the edge where they separate, and it is the reason the
  two are described in different sections.
- **A peer is a persistent trusted acquaintance from outside the subnet, and
  gains nothing beyond the node it peers with** [author, 2026-09-04]. Its
  trust status toward subnet state and resource access is a proof-of-presence
  counterparty's: none by virtue of the relationship. **The peering graph is
  orthogonal to the routing and authority hierarchy, exactly as the
  proof-of-presence graph is**, and to any third party the two kinds of edge
  carry trust by the same rules (§16.2.1). The relationship is special only
  between the two peers, and what makes it special is the backup above.

### 6.4 Countersigning
First-level patrons countersign their subordinates' **subnet-scoped**
transactions, except departures.

**A party with authority over a participant must not authenticate or gate evidence
of an event it did not observe and that occurred outside its authority**, where
doing so would let it suppress evidence the participant may later present under a
different authority.

Present encoding: **patrons do not countersign proof-of-presence records.**
Three reasons, any one sufficient:

- **The patron was not there.** A signature adds no evidence about a physical
  event the signer did not observe. §6.4's rationale — staking patron reputation
  and rate-limiting — is coherent for subnet-internal transactions and empty
  here. PoP is already rate-limited by human time (§7.1), which is a tighter
  constraint than a patron could impose.
- **PoP happens outside any subnet boundary** (§8.1.2). It memorialises a fact
  about the world, not an action within the patron's authority.
- **PoP history must survive a node's tenure under any patron** (§16.7). A patron
  able to gate PoP creation would shape what *later* patrons see, which is an
  attack surface on portability itself. This is why patrons do not countersign
  presence records (§6.4) rather than why they cannot block them: **no party can
  block another's client** (§9.2).

The case that decides it: Alice is patron to Bob, who is friends with Charlie.
Alice dislikes Charlie. **Bob being unable to memorialise a friendship he
actually has is not intended behaviour under any reading of this design.**

**This makes the eclipse attack permeable for the case that matters.** §18.4's
accepted risk is eclipse of a **new joiner**, whose view is controlled from day
one. A new joiner has no prior counterparties, so `min(floor(n/2), 10, |candidates|)`
is zero (§8.1)
and a **witnessless, verifierless ceremony is valid** — a formation record at
genesis, a normal record with its witness field absent any time after
[author, 2026-10-19] (`wire-format.md` §3.2). The formation path of
§13.2. They can therefore memorialise a meeting with anyone they physically
encounter, and the eclipsing patron cannot suppress it. **The false social
universe is permeable wherever the victim meets a human being.**

**This does not extend to an established user — from the third encounter.**
`min(floor(n/2), 10, |candidates|)` is zero at *n* = 0 **and at *n* = 1**, because
`floor(1/2)` is zero: a subject with exactly one prior meeting is **asked of that
one and required of nobody** [author, 2026-10-30] — the counterparty queries the
one prior counterparty wherever it is offered, and the record is valid with or
without the answer; the threshold first bites at *n* = 2. **The second encounter
of any identity therefore has a continuity check only where its one prior
counterparty answers**, and rests on liveness and proximity alone where they do
not — which establish that *someone* is present, not that they are who the
existing identity represents. Accepted: the case requires an attacker holding both the key and
the archive, and buying one clean false-continuity edge before the identity has a
history is worth less than the ceremony costs. From *n* = 2 the sample is non-empty, so
verifier responses are sought and their absence is something an evaluator weighs
(§8.1.2), and reaching those verifiers may run through the very
patron doing the eclipsing. An
established user who becomes eclipsed has a harder escape, though they also have
existing standing and relationships that a new joiner does not, which is why
§18.4 scopes the accepted risk to new joiners in the first place. This makes a spammer's volume chargeable against their **patron's**
reputation, so patrons become natural rate limiters — self-enforcing rather than
protocol-enforced.

## 7. The presence ceremony

The face-to-face ceremony, the record it produces, how that record moves, and what
happens when a key is lost. This is the design's scarcity mechanism (§1) and its
largest subsystem.

Deliberately costly transactions attesting that two users met in person.

**A presence record upgrades any relationship it attaches to**, not only peering:

- **Peering** (§6.3), turns a pragmatic arrangement between two users into a
  trust-bearing one.
- **Adoption** (§6.1.1), distinguishes a patron who has met their subordinate
  from one who took the former patron's countersignature instead. Both are
  required alternatives rather than a floor and a nicety, so the distinction
  is no longer between attested and unattested adoptions; there are none of
  the latter, but between an edge grounded in a meeting of *these two* and
  one grounded in somebody else's earlier meeting. Observers can see which
  kind they are looking at and weigh them differently (§16.1).

**The ceremony's first product is not the record.** Two people met. Each can now
recognise the other, and each has grown their own graph by a party they trust on
their own account — §1.2.1's second property already says a participant knows which
meetings happened where a holder of identical records does not. **The record is the
residue a ceremony leaves for people who were not there**, and everything spent on
witnesses and verifiers is spent on that residue rather than
on the meeting.

**So a thin ceremony is weaker evidence, not a weaker meeting.** Fewer witnesses, or
a candidate pool in which the counterparty recognises nobody, cost the record its
weight with third parties and cost the counterparty its assurance about
**continuity** — whether the person present is the one this key's history belongs to.
Neither touches what both parties actually acquired: a face they will know again. A
subject may therefore disclose narrowly and accept a record that persuades fewer
people, and a counterparty may accept a thin one because the meeting is worth having
on its own terms.

**What this primitive is.** Bilateral collusion is unpreventable, two parties
who both want to fake a meeting hold both key sets and can simulate every step,
and no witness can distinguish that. So this is **not an unforgeable primitive**
and must not be designed as one. It is a **cost imposed on acquiring edges into
territory the attacker does not already control**, and it is complementary to
the flow metric (§16.2): presence proofs do not bound the size of a fake region,
the min-cut does; presence proofs make each honest-to-attacker edge expensive.
Neither works alone.

Trust does not emanate from these transactions. It is deduced outward by each
end node, starting from its own local records of people it has met.

### 7.1 Ceremony (summary)
1. Participants announce intent, and each participant **engages up to eight
   witnesses drawn from its own contacts** [author, 2026-10-19] — the acting
   subnet's trust horizon, held as contacts it can reach directly, and the
   parties it has met in person anywhere; its horizons in other subnets and
   any other node it has ever learned of — scraped in a lookup included — join
   the pool by its choice (§7.1.1, §19.2). The nominees observe from here, before the counterparty
   has accepted anything: the intent, and then the exchange as it runs. A
   party choosing its own witnesses was once this design's named failure mode;
   what replaces the cross-nomination it feared is the counterparty's prune at
   step 4, which makes the surviving set **nominated by one side and selected
   by the other** (§7.1.1). **Either party may begin** [author, 2026-10-02]:
   one device shows an invite and the other reads it, and which did has no
   bearing on the ceremony's outcome or on the polarity of any adoption that
   follows, beyond that the one who began proposes the body for signature
   (§8.1.2).
2. Route-latency plausibility check (§7.6), weak evidence, modest weight.
3. Optical channel: 2D codes exchanged screen-to-camera. Carries key exchange
   and the transcript hash. Inherently short-range and line-of-sight. **Each
   party streams the exchange's shape to its nominees as it happens** [author,
   2026-10-19]: the number of blocks it has to transmit, the number the
   counterparty declares, then the index of each inbound block as it lands and
   of each outbound block as the counterparty's display acknowledges it — and
   never the content, since one side's contribution is half of what keys the
   local session (§7.5.2.6; `wire-format.md` §14.3.2). A witness watching
   block indices land at screen-and-camera pace, from a party it knows, is
   observing the one thing a replay cannot cheaply counterfeit: **the
   transaction happening**. When the transcript confirmation fixes the
   ceremony-id, each nominee receives it, bound to the engagement it has been
   watching; the local duplex channel bootstraps off the exchange and carries
   the rest of what the pair must fix between themselves.
4. **The witness sets cross, and each party prunes the other's** [author,
   2026-10-19]. The sets travel by locator over the local channel; each party
   keeps `min(3, offered)` of the *counterparty's* nominees and dismisses the
   rest, each nominator relaying survival or dismissal to its own. Three
   survive a side so that **two signing at the end** — the reference target —
   tolerates one going offline across the window; all who remain live sign,
   the third being margin and not a role (§7.1.1). **The four-minute window
   opens here**, with the witness request that carries the ceremony-id, and
   from this point the surviving witnesses receive every leg of the
   conversation as it is sent.
5. **Guided face capture**, locally on each device (§7.2, §7.5), run across
   the window concurrently with the verification below. Each party
   retains 3–5 images of the counterparty, taken **under randomised prompts
   spread through the capture, which runs for the ceremony's enforced duration**
   [author, 2026-10-06] — turn slightly, change expression, which supplies both
   the angle and lighting *diversity* that defeats correlated within-session
   failure, and the motion and parallax that constitute the **liveness check**
   against a printed photo, a screen replay or generated video. The loop behind
   those prompts runs throughout, because the same camera is holding the
   counterparty present (§7.5); most of what it takes is never retained. **Each party also hands the other a
   per-ceremony capture key — derived from a seed only the *subject* holds —
   and seals its captures under the key that subject supplied, discarding it
   once sealed** (§7.5.2), so a compliant client holds no decryptable
   likeness of anyone but itself. Images stay on the device **for the declared
   retention period** (§7.5.1) and are then deleted; nothing biometric enters the
   record at any point.
6. **Verifier queries**, run automatically by the client (§7.3), inside the
   same window: selection starts when the bundle is handed over, the first
   query fires as soon as a captured frame yields a template, and responses
   land while the capture continues — each leg reaching the surviving
   witnesses as it is sent. Each party
   hands the other a bundle of introductions to its prior counterparties —
   each one's key with the most recent locator held for them (§8.1.2,
   `wire-format.md` §5.4) — and each party's client sends a fuzzed profile of
   the person in front of it to the sample of those counterparties it
   selected from that bundle.
   **The subject sends each selected verifier the capture key** for that verifier's
   stored images, directly and in parallel, so the verifier can decrypt what it
   holds (§7.5.2). The queries ask whether it matches what they hold.
   Responses (match, no-match, inconclusive, unavailable) are signed by the
   verifier and carried in the record; a verifier that does not answer within
   the ceremony simply does not appear, and the record's response count against
   the `min(floor(n/2), 10, |candidates|)` criterion is part of what any
   evaluator reads (§8.1). **Selection is by recognition** (§8.1.2): each party
   picks the other's verifiers from the handed bundle, preferring people they
   have met or share a trust horizon with, going fishing for common
   acquaintances where the bundles surface none, and filling the remainder at
   their own discretion — each response carrying the selector's claim of which
   it was.
7. **Each party reviews the other's selection before signing.** Because A selects
   B's verifiers and B selects A's, a participant who signs without looking may be
   left holding a record whose responders they cannot stand behind. And cannot
   repair it, since the record is immutable. This is one of the ceremony's checks that
   protect a signer **against their counterparty** rather than against outsiders
   or against the pair colluding; `light-client-requirements.md` §1.4 counts
   them.
8. Witnesses attest only to what they observed: that the protocol ran, both
   parties were live and responsive, **and that the sequence arrived on the
   witness's own clock as a live run would deliver it** — the engagement, the
   optical trace at screen-and-camera pace, the channels, the queries and the
   responses, in order, across the window, from two origins [author,
   2026-10-19]. They **cannot** attest that two humans were in a room, and the
   record must not claim they did. **A witness shown only finished records
   would add no friction to a replay**; the arrival pattern is the evidence,
   which is why the witnesses are engaged before the counterparty has even
   accepted and kept in the stream to the end.

**A witness's operator is not involved and need not know it happened.** The witness *client* observes the procedure, tests the evidence at each
point, checks what it receives against the enforced timing, and signs — without
asking the person who owns it, who is very likely unaware of the ceremony or of who
was in it. **Witnessing resembles a human act and is not one** (Appendix A): what a witness
attests is what its client observed, and a client that stopped to ask would be
asking its operator about something the operator did not see.

**Two carriages, by what has to be agreed in the room** [author, 2026-10-02].
What the two devices must fix between themselves while facing each other — the
optical anchor, the intent, traversal candidates, the
capture key and each other's cards — crosses the local interface
between them (§14.1.0, `wire-format.md` §14).

**And so does the conversation between the two participants** [author,
2026-10-05]. Kinds 9 to 18 of `wire-format.md` §7.10.1 travel by **who the
recipient is, not by which phase the ceremony is in**: a participant's leg
goes to the counterparty over the local interface, because the counterparty
is co-present by definition; a witness's or a verifier's leg goes over the
end-to-end payload path, reached through that party's own locator and
therefore through that party's own upstream node.

**The property this preserves, which is why it is written this way.**
Neither participant's own patron is required for a meeting. A witness's
patron is as randomly selected as the witness, and a verifier's is covered
by the adversarial selection that chose the verifier, so putting either in
the message stream costs the ceremony nothing. **What would cost it
everything is needing your own patron's cooperation to meet somebody**, and
§6.4 depends on that not being so, by the formation path §13.2 defines: a
witnessless record — a formation at
genesis, a normal record with its witness field absent any time after
[author, 2026-10-19] — is how a
party inside a false social universe memorialises a meeting with anyone they
physically encounter, and an eclipsing patron that was merely absent would
otherwise suppress it.

The conversation's content is unchanged by any of this. It is the consent
each query needs, which also tells the subject who was selected, the fishing
proposals, the witness request and the witness's answer, the responses one
party gathered for the proposer, each signer's back-pointers, the proposed
body, each signer's signature entry and the finalised record. Each one a
participant sends goes to the counterparty and to every surviving witness
either party engaged, the consent request alone excepted: the fuzzed profile it carries reaches the
subject and the one verifier the query names, and nobody who holds no capture
to compare it against (`wire-format.md` §5.6). **The engagement precedes the
ceremony-id itself** [author, 2026-10-19]: a nominee is watching before the
counterparty has accepted anything, under a handle the engagement mints, and
the witness request that opens the window carries the ceremony-id against that
handle — so a witness holds the ceremony before the rest of it arrives, and
then watches the rest of it arrive. **The request also carries both
participants' introductions** [author, 2026-11-15]: a witness answers both
participants and holds a locator for the one that nominated it alone, and
nothing before the request reaches it from the other side
(`wire-format.md` §7.10.2). That is what a witness observes: the
sequence as it ran, on its own clock, proposals that did not land
included, which is what lets it attest that the protocol ran and both parties
were responsive, and nothing beyond that.

Ceremony duration is deliberately minutes, not seconds. It meters human time,
which is the scarce resource the attack must consume; a per-identity cooldown
would not, since an attacker holds many identities.

**The floor is four minutes, and the witnesses are what enforce it** [author,
2026-10-06]. A witness does not sign before four minutes have passed **on its
own clock, from the moment the request to witness reached it**, whatever the
participants, the other witnesses or the verifiers say and however early the
conversation completes (`light-client-requirements.md` §1.2) — nor before it
has seen the by-products of the steps it was sent (`wire-format.md` §7.10.1). **It withholds
rather than refuses** [author, 2026-10-08]: its answer to the request
acknowledged the ceremony, its signature once its clock has matured is its
readiness, and nothing on the wire names waiting; the proposer's wait on an
unanswered signer is what covers the interval. **Local receipt
against the local clock, with no fudge factor** [author, 2026-10-06]: the
arrival is the only instant of the ceremony the witness's own clock witnessed,
where the `started_at` the request carries is a claim the parties made. The
request that starts this clock is the one that opens the window (step 4), so
the witnesses' four minutes and the participants' window now largely coincide:
the channels, the capture and the verification run **inside** the interval the
witnesses are timing, which is what makes the interval observable rather than
merely asserted [author, 2026-10-19]. A ceremony still runs longer than four
minutes from where the participants stand — the engagement and the optical
exchange precede the request — **and that is the intended shape** and not a
cost to tune away. A duration the parties assert is a
duration an automated pair asserts in a second; the witnesses' clocks are the
only ones at a ceremony that the parties do not hold, which is the same reason
§1.2 already has them police the claimed start. **Unverifiable from the record
and stated as a commitment**: no later reader can tell that a witness waited,
as no reader can tell what tolerance it applied, and what stops an eager
witness is that neither participant chose it (§7.1.1).

> **Vignette V4 — Why it takes a few minutes.**
> At a conference you could collect two hundred LinkedIn connections in an
> afternoon without looking up from your badge. Here you'll manage perhaps a
> dozen: each one is a few minutes standing across from someone, phones facing
> each other, turning your head when prompted. That is annoying, and it is
> supposed to be. The friction is the product, a connection here says *we met*,
> and that is a claim nobody makes two hundred times in an afternoon. A warehouse
> of handsets buys nothing, because what the ceremony costs is somebody else's
> minutes.
>
> *Two limits on that, both real. The record does not prove two people shared a
> room — witnesses attest that the protocol ran and both parties were live, not
> what they saw (§7.1). And two people who both want to fake a meeting can:
> collusion between willing parties is unpreventable (§7). The cost lands on
> edges to people who did not agree, which is where it needs to.*
>
> *Illustrates assumptions **A1** and **A8** (Appendix B.2), both unvalidated. If human
> attention can be bought cheaply enough at scale, the friction meters a resource
> the attacker has, and the strongest leg of the Sybil defence (§17.3) weakens
> considerably.*

> **Vignette V5 — A new ritual.**
> By the late 2010s people all over the world were doing something they had
> never done before. Partway through talking to a customer service rep or filling
> in a form, they would be told to open their phone, check for a code, and read it
> back. Almost nobody outside the industry knew or cared why every institution
> adopted this at roughly the same moment. But the ritual arrived alongside the
> automation of things that used to involve a person, and alongside working from
> home, which had been rare. "Sign in with Google", which had been available
> for years by then, settled into the same repertoire.
>
> If this protocol is broadly adopted, most users will never know most of what is
> in this document. What they will know is another new ritual: meeting someone
> face to face, talking for a few minutes until the screen goes green, then
> holding the phone out, not in front of your face, while it tells you to turn
> your head this way, then that way.
>
> It is a little strange, particularly the first few times. But where the other
> rituals the industry taught us arrived with more automation and more isolation,
> this one runs the other way. It is the point at which human faces, human
> voices, and knowing someone personally start to carry weight in your dealings
> with the wider world.
>
> *Illustrates assumption **A11** (Appendix B.2): that ordinary users will tolerate the
> friction rather than route around it. Unvalidated, and the whole Sybil defence
> depends on the mechanism actually being used. The claim that culture would
> coalesce around the ceremony is speculation, included because the ceremony is
> the most novel thing a user will encounter and is the natural anchor for
> interface and identity work.*

#### 7.1.1 Nominating witnesses

**What a witness is for** [author, 2026-10-19]. A witness's value is that it
observed the transaction *happen*: the intent before acceptance, the optical
exchange's blocks landing at screen-and-camera pace, the channels, the queries
and the responses, in order, across the window, from two origins, on a clock
the participants do not hold. **A witness shown only finished records adds no
friction to a replay.** The earlier design selected witnesses adversarially —
each party nominating from the *counterparty's* neighbourhood — to make the
witness set price a fabricated region. That optimised the record for a reader
who could score the counterparty's region: a global reader this network
refuses to have (§16.1). Under per-observer trust, the readers a record
actually has are each party's own region, and a witness is worth what the
reader's own graph says it is — so witnesses are now drawn where they are
**reachable by their nominator and legible to the record's readers**, and the
anti-fabrication duty sits where it always fit better: the verifier queries,
which test the counterparty's claimed history against the evaluator's own
graph (§8.1.2), and the capture, which holds a face (§7.5).

**The pool is the nominator's own contacts** [author, 2026-10-19]: the acting
subnet's trust horizon, which the client holds as contacts it reaches
*directly* (§15.1.1; `light-client-requirements.md` §4.2), and the parties it
has met in person anywhere. Its horizons in its other subnets, and any other
node it has ever learned of — a locator scraped in a prior lookup included —
widen the pool at its choice. **A witness's appearance in a set is therefore
not evidence that the nominator belongs to that witness's subnet** [author,
2026-10-19]: anyone a node ever resolved is nominable, including parties with
no knowledge of the nominator at all, and that breadth is itself what blunts
the membership inference a locator-named set invites. What survives of the
leak is statistical — across many records a nominator's sets sample where its
attention and standing live — and the reference client's default pool, the
acting subnet's horizon plus met parties, is hygiene against feeding that
sample more than the meeting needs (§19.2, P42). **An eclipsing patron
cannot filter this pool, only have populated it**: the horizon is held as
direct routes that do not transit the patron, the met-parties list is history
the patron never mediated, and the other subnets' horizons are other patrons'
work. The node whose entire pool is one adversary's sockpuppets is the node
with one subnet, one patron and no history — see the residual below.

**Two things the reference client optimises when nominating.** A **random
element**, so nobody — the nominator's own habits included — can predict which
contacts will be asked; and **spread across as many independent branches of
the pool as possible**, so that no one well-placed node sits in every
nomination. Branch spread is read from the locators, which is also what lets
the counterparty read it (below).

**Availability is discovered by the nominator, not advertised by the
candidate.** A large fraction of the nodes a party would like to nominate are
inactive, or light-client-only and not running at the time of the ceremony, so
the client probes its selections and keeps those able to serve. The filter
comes *after* selection and is a property the nominator finds; a node making
itself conspicuously available to be nominated is self-selecting, and the
prune below is what blunts self-selection now that nomination is local.

**The filter is not uptime-neutral, and cannot be** [author, 2026-09-03]: a
witness that is not there cannot be nominated, so any selection of live
witnesses weights by availability intrinsically — what probing-after-draw
removes is *advertisement*, not the weight. A high-uptime attacker among a
party's contacts therefore raises its conditional share of the final set above
its share of the draw. The standing defences are branch spread, the attacker's
inability to choose which ceremonies draw it, and the counterparty's prune.

**Each party engages up to eight, and the counterparty keeps three** [author,
2026-10-19]. The eight observe the opening — the intent and the optical
trace — and after the sets cross, each party dismisses all but
`min(3, offered)` of the *other's* nominees, each nominator relaying survival
or dismissal to its own. **Every surviving witness was therefore nominated by
one side and selected by the other**, which is the old cross-nomination
property rebuilt on a reachable pool: a party curating its set no longer needs
three friendly witnesses but most of eight, since the counterparty, blind to
which are friendly, picks the survivors — three corrupt nominees of eight
survive intact once in fifty-six draws, and even five of eight fail four times
in five. The prune also gives the diversity reading teeth without a rule: the
counterparty holds the locators and can simply keep the spread.

**Three survive so that two can sign.** The reference target is **two of each
party's witnesses signing at the end**; the third is margin against one going
offline across the window, not a role — all who remain live sign, and nothing
promotes anybody. **The margin is honest about what it absorbs**: to a later
evaluator, a witness that refused looks like a witness that dropped, so a pair
of corrupt survivors plus one silent honest one reads clean *after the fact*.
What covers that case is the live half of this design — a refusal is a leg,
and legs reach the counterparty and the counterparty's witnesses as they
happen, so an in-ceremony refusal is loud to everyone honest in the circuit.
The only reader it stays mute to is the post-hoc evaluator of a record both
participants wanted, which is bilateral collusion and out of scope (§7).

**The residual: a node with nothing nominates nobody, and that is the correct
value** [author, 2026-10-19]. A fresh node with one subnet, one patron and no
met history offers a thin set or none; the meeting is still legitimate, the
counterparty's survivors still observe it live, and the record finalises
visibly thin on one side. **The depth of witness selection scales with the
pool of users who have an interest in the party being witnessed** — a witness
set is a reading of its nominator's standing, and a node with no history has
none to read. **And no floor enforces a count** [author, 2026-10-19]: a
normal record with no witnesses is valid, the absent field permanently
readable in the signed body (§13.2; `wire-format.md` §3.2). A meeting between
a new user and one with two contacts must not fail because a witness went
offline at minute three, or be unable to start because no particular witness
was awake — the record's consumers are the participants and the patrons who
later review their archives, and **a witnessless meeting after a period of
claimed activity is itself suspicious** without the software preventing the
meeting.

**Balance is visible, not mandatory**, as before and for §6.1.1's reason:
`nominated_by` names each witness's side, the record shows what each party's
pool produced and what the counterparty kept, and a party whose own side is
absent should see that before signing — but a meeting where only one side
could field witnesses is a real case a hard rule would invalidate. The split
reads directly from the record, and an evaluator prices it with everything
else it reads (§8.1).

### 7.2 Local face storage, no biometrics in network state

**Biometric templates never enter network state.** Reasons, ascending: they are
rooted in something that cannot be reissued (keys rotate, faces do not), so a
template scheme built for revocation still leaves the face it derives from
unchanged; fuzzing does not survive combination
with timestamp, location and graph position in the same record; and a global
replicated log of who physically met whom with biometrics attached inverts the
network's own metadata-resistance property.

**Holding identifiable biometric data also creates legal exposure**, and it varies
by jurisdiction in who may sue, how repeated collection is counted, and what
destruction obligations attach. **This document does not attempt to survey that**:
the rules change, they differ by where an operator sits and where their
counterparties sit, and a summary here would be stale before it was useful. **An
operator holding such data should get advice about their own jurisdiction and
their own role.**

*(This is the first statement of what §19.1 generalises into a design-wide
invariant: privacy properties must be assessed under composition of everything an
observer can obtain, never artifact by artifact.)*

#### 7.2.1 Keystream encryption changes this position

**A compliant client holds no decryptable biometric data at rest** (§7.5.2).
Captures are sealed under keys derived from a seed the *depicted person* supplied, and cannot
be opened without that person handing it over again in a later ceremony.

**Ciphertext a holder cannot open is a different thing from a stored likeness**,
and the difference is likely to matter wherever the obligation attaches to holding
material in usable form. **Whether it matters in any particular jurisdiction is not
this document's judgement to make**, and no jurisdiction surveyed here has
settled it.

**Two things it does not do.** A non-compliant client retains plaintext and its
operator is exactly where they were. And the relief, whatever it amounts to, does
not reach decryptable images, unencrypted derived templates, or anyone who obtains
a capture key and keeps it.

Instead:

- Each participant retains, **locally, and sealed under keys derived from the seed
  that counterparty supplied** (§7.5.2), a full photo record of the counterparty. The
  holder cannot open it unaided.
- Retaining the *photo* rather than only a derived template is deliberate: face
  recognition models improve, and a template is not comparable across versions
  unless the newer model was trained for backward compatibility — which exists
  in the literature and which no record can assume of its successor. Holding the
  source image allows re-derivation under future template versions.
- The published record carries only a signed assertion of the form *"I observed
  a live human face; it matched / did not match / no prior record for this
  identity."*

### 7.3 Verification by query

Threat addressed: several physical humans sharing one keypair, attending events
in many cities to build an unnaturally rich meeting history, then exploiting the
resulting standing.

Protocol: C, having just met someone claiming to be B, sends a **fuzzed
biometric profile** point-to-point to A, a prior counterparty of B — on the
end-to-end payload path, direct or relayed as any payload is (§12.6.3). A replies
`match` / `no-match` / `inconclusive` / `unavailable`. Full photos never transit
the network; fuzzed profiles travel point-to-point only, never broadcast.

**Invariant:** *whenever a participant asks others to rely on a newly asserted
face-to-face encounter as evidence of identity continuity, its client must
automatically ask a sample of that claimed identity's prior counterparties
whether the person now present matches the person they previously encountered.*

**Answering is automatic too, and the notification runs the other way.** A's client compares the presented profile against what it already holds
and replies — the machine analogue of recognising a face, and no more a human act
than the witness's signature above (Appendix A). **A's operator is not asked and is not
told**: they know B exists, having met them, and are not informed that a ceremony
involving B took place or that they were sampled for it. The notification obligation
below runs to **the subject's client**, which is the only party able to see probing
spread across verifiers; the verifier's operator has nothing to do with the answer,
and learning of each query would tell them only who is meeting whom.

**A verifier receives no part of the record.** The query carries a fuzzed profile
and a query id; the record does not exist yet, and none of §8.1.1's disclosable fields
reaches the verifier at any point.

**This is detection, not prevention, and only works if querying is routine** —
which is why it is a client obligation rather than a user action. Present
encoding: query by default on every presence transaction, against several prior
counterparties. If querying is exceptional,
the shared-identity attack succeeds most of the time.

**Sizing the query count.** Write **q** for the number of queries made, *not*
to be confused with **n**, the subject's prior-meeting count used in §8.1's
reasonableness criterion. Against k humans sharing one identity, detection
turns on querying counterparties who met a *different* confederate than the one
standing here, and with selection by recognition (§8.1.2), which
counterparties get queried is the **selector's** choice from its own
acquaintance, not the subject's to steer and not a random draw whose odds can
be quoted. The confederates can curate the bundle toward counterparties who have
met today's human, but they cannot curate the selector's acquaintances into it:
a bundle emptied of everyone the selector knows is exactly the pool of
strangers §16.1 prices at nothing.

**The arithmetic assumes the sampled counterparties are honest and independent of
the subject, and nothing structural makes them so.** Candidates are the subject's
*own* prior counterparties, drawn from the subject's own archive, and eligibility is
structural rather than weighed (§16.1). Against a subject whose candidate population
is itself fabricated, detection is not reduced but **absent**, and no q repairs it —
every query lands on the attacker. This is the same threat this section opens with,
since the confederates sharing the key are exactly who would answer.

**The check that survives is the one the querier makes while selecting.** C
enumerates B's candidates in order to sample them, so C sees the population before
it sees any answer. Recognising none of it is the signal; a `match` returned by
strangers establishes nothing for C, whatever q was. This protects C rather than any
later evaluator, which is the right party — C is the one being asked to accept the
person in front of them as continuous with a history.

### 7.4 Required hardening

#### 7.4.1 Oracle leakage

- **Oracle leakage.** Any match/no-match oracle leaks the template under
  repeated probing (hill-climbing / template reconstruction). Published attacks
  against binary-output matchers need thousands to tens of thousands of queries,
  so the defence is to make queries expensive rather than merely categorical.
  Required, in ascending order of strength:
  - **Categorical responses, never scores.** A score converges far faster.
  - **Rate limits per querier AND per subject.** No querier legitimately queries
    more often than the enforced ceremony duration, and no subject is legitimately
    queried about more often than that either. Both limits are needed: a
    per-querier limit alone is parallelisable through sock-puppet queriers, and a
    per-subject limit alone is parallelisable across many subjects.
  - **Per-subject limits must be enforced BY THE SUBJECT.** A verifier can only
    rate-limit the queries *it* receives. A subject with 50 prior counterparties
    can be probed 50-fold in parallel, one query each, with no verifier seeing an
    anomaly, and coordinating limits across verifiers would require global state,
    which this design refuses. The subject is the only party with both a complete
    view and the incentive to act on it, **and the only party holding what a
    verifier needs.** A verifier's captures of the subject are
    sealed under keys only the subject can derive (§7.5.2), so **it can evaluate
    nothing until the subject's client sends a `KeyGrant` bound to that query**
    (`wire-format.md` §7.3). The limit is therefore **structural rather than
    vigilant**: not a standing permission the subject must notice they should
    withdraw, but a key their client declines to send. Fifty parallel probes need
    fifty grants. **That is not global state; it is one node holding what everyone
    else needs.**

    **The aggregate is a lock, not a log.** What the subject holds
    is a counter per requester and per ceremony window, kept **only for the
    enforced ceremony duration** — a few minutes. It exists to refuse the next
    query, not to record that a previous one happened.

    **Retaining a queryable history would be a separate feature, and a costly
    one.** A durable record of who probed whom is an auxiliary timeline of ceremony
    attempts including ones abandoned before any record existed — events the
    network never learned about, sitting on a device that can be seized. The
    defence needs none of it: rate limiting works from a counter that expires with
    the window it enforces.

    As with every client-side rule here, a non-conforming client may retain more
    and nothing detects it (Appendix A).
  - **Bind every query to a witnessed encounter.** *A verifier must answer an
    identity-comparison request only when the requester proves it is currently
    engaged in a witnessed encounter with someone claiming to be that subject,
    and the proof must bind the request to that encounter.* A legitimate query
    exists for no other reason. **The proof is the subject's own consent**: every query carries the subject's signature over its `query_id`
    (`wire-format.md` §5.6), minted by the subject's client during the ceremony
    (§7.3's automatic querying), so each probe requires the subject's live
    cooperation **from whoever holds that key**. The ceremony pre-commitment travels
    with it and pins the fuzzed profile — one profile per subject, or the verifier
    rejects. Witness countersignatures are deliberately not
    carried: a distant verifier could not tell real witnesses from an attacker's
    keys, while the subject's signature is checkable from the identity the query
    itself names. This prices probing
    in *ceremonies* rather than in packets: at ~10 queries per ceremony and
    minutes per ceremony, a reconstruction attack costs weeks of continuously
    staged meetings under witness observation.

    **The binding is to the subject's key, not to a witnessed encounter**, and the two
    are the same thing only for an attacker who lacks that key. **A thief holding the
    subject's device holds both halves of the price**: it mints fresh commitments,
    signs every query, releases every seed, and receives the notifications below —
    every subject-side limit here sits on the stolen device. What survives is
    verifier-side: the per-requester and per-subject counters each verifier keeps
    locally, which no attacker can reach and which bound probing per counterparty
    rather than per ceremony. **Witness countersignatures would not repair it** for the
    reason already given — a distant verifier cannot tell real witnesses from an
    attacker's keys, so the price against a thief is set by the verifiers' own limits
    and by how many prior counterparties the victim has (§18.3's stolen-device entry).
  - **Surface each query to the subject's client as it arrives**, independent of the
    limits above, so probing is visible even when it stays under them.
    **Notification, not a log**: the client sees the query, and what persists
    afterwards is the ceremony-window counter and nothing else (the aggregate above). A retained
    history would rebuild the timeline the counter exists to avoid.

    **This is client-to-client and the subject is not interrupted**. A ceremony runs several verifiers per participant, with witnesses
    exchanging their own messages at the same time, while both humans stand facing
    each other with their screens turned away (Appendix A). **What reaches a person is the
    conclusion, not the traffic**: probing detected, grants refused. A design
    that popped up each step would be asking someone mid-ceremony to adjudicate
    dozens of exchanges they cannot evaluate and did not initiate.

  Selection by recognition (§8.1.2) changes the *reference* side of this attack,
  and nothing else. **One profile per subject is unchanged**: the
  pre-commitment pins it, the subject countersigns that one profile or none,
  and every verifier rejects a profile differing from another *that subject*
  countersigned under the same pre-commitment, so a hostile counterparty can
  never probe with multiple schemas in one ceremony, under any selection rule.

  **The limit is per subject, and a ceremony has two of them** [author,
  2026-10-13]. Two participants of one ceremony querying the same verifier are
  two subjects, and are treated exactly as two subjects querying from separate
  ceremonies; what a verifier holds against is **one ceremony asking about a
  given subject at a time**, never a count of the calls one ceremony makes.
  Concurrent pre-commitments probing one subject are the leakage the rule is
  for, so a query is refused while another ceremony's question about that
  subject is open, and released when that question is answered either way —
  successive ceremonies are untouched, each paying a full ceremony for its one
  probe. What the
  selector's choice permits is aiming **successive ceremonies'** single probes
  at the *same* verifier's stored captures, where the seed used to scatter
  them — a cleaner gradient against one reference set, still priced at a full
  witnessed ceremony per probe. Three controls answer it: **the subject's
  per-query grant** — each capture key is released per selected verifier
  (§7.5.2), so the subject sees exactly who is being probed, and the same
  counterparty selecting the same verifier ceremony after ceremony is
  precisely the pattern the surfacing rule above exists to show them; the
  per-subject and per-requester counters; and **bundle curation** — a subject
  can leave a verifier out of the bundle entirely, and nobody can be queried
  through a record the subject declines to show.

#### 7.4.2 Consent

- **Consent: the subject countersigns every query about themselves.** *No
  verifier may answer an identity-comparison request unless the subject of that
  request has signed it.* Checkable from the query itself, so an unauthorised
  disclosure cannot be laundered into the trust graph.

  **The subject is already present, which is what makes this workable.** The subject is
  **physically present at the ceremony** that the query is bound to (§7.4.1), so
  countersigning happens in real time at no cost. Almost no other consent
  mechanism has that property.

  **It also closes a hill-climbing vector that rate limiting does not.** A querier
  can send **different fuzzed profiles to different verifiers.** One probe each,
  no verifier seeing a pattern, and the subject seeing only a count. Because the
  subject signs each request, they see the profile in each and **can require that
  all queries from one ceremony carry the identical profile**. That turns
  detection-by-counting into prevention: one probe point per ceremony rather than
  *n*, and identical probes yield no gradient.

  **An impostor gains nothing, where the counterparty is honest.** The profile is
  generated by that counterparty from what they captured, so signing it means signing
  a profile of *oneself*, which is precisely what produces `no_match`. Refusing to
  sign leaves the record with fewer responses than its own claim suggests (§8.1),
  so refusal is legible.

  **The premise is the honest counterparty, and it excludes the malicious one.**
  A client performing the capture can send a **substituted** profile: synthetic, or
  taken from someone else, and the subject cannot tell: countersigning binds the
  bytes and the template version, not their provenance, and the subject's own device
  captured the counterparty rather than itself. What that buys is **one probe point
  per ceremony** against the subject's prior counterparties' stored captures, which
  the anti-oracle rule above already caps, and it produces no record: finalization
  needs the subject's envelope signature, and a subject seeing `no_match` returned
  about themselves will withhold it. **The subject sees it because the verifier
  delivers it** [author, 2026-09-03]: a verifier answering a query about subject
  S sends a copy of its signed response to S as well as to the querier — the
  verifier already holds a point-to-point association with S for the capture-key
  grant (§7.5.2), so S is identifiable and reachable, and returning the verdict
  adds one message to an exchange that exists anyway. S consented to the query,
  so the copy disclosed nothing. Without this leg the sentence above was an
  assumption: responses returned only to the querier, and a substituting querier
  could omit the `no_match` and present a merely thin body for signature.
  Registered rather than closed — binding a profile
  to the live subject needs an attestation the capture device does not have (§7.8).

  **This supersedes the standing disclosure policy.** All queries are
  ceremony-bound and the subject is present at every ceremony about themselves, so
  per-query consent covers everything the policy field expressed, more precisely
  and without a stale-policy problem. The **retention commitment remains.** It
  governs storage rather than disclosure and has no per-query equivalent.

  **Off-protocol disclosure still cannot be prevented.** A holder who simply tells
  someone what they know is beyond any protocol rule. What the design ensures is
  that disclosure *presented as network evidence* carries its authorisation. B never
  consented to A becoming a biometric verification service merely by meeting, and
  the per-query countersignature above is what makes that consent explicit rather
  than presumed.

#### 7.4.3 Availability, and what silence is worth

- **"Unavailable" must not be free.** *A participant who undertakes to retain
  identity-verification material about another must publicly commit, at the time
  of collection, to how long that material will remain available for
  verification.* Otherwise attackers exploit a non-prejudicial "no record"
  response. Present encoding: the record **commits to a retention period at
  meeting time**, so a later "unavailable" is checkable against a declared
  policy rather than being an unfalsifiable excuse. A high rate of unavailable
  responses across an identity's history is itself a signal. **An evaluator
  reads that signal as a tally, on the reliability axis alone** [author,
  2026-09-30]: per verifier identity, across the records it holds, responses
  answered against `unavailable`. The unavailable share enters the
  reliability channel (§16.6) and never the social one; it falls away with
  the records that carry it, the tally being derived standing and the
  records facts (§16.5); silence from an identity with an instance weighs
  fully and from a light client lightly, on the distinction below; and a
  late reply reaches the querier privately, outside the record, so it is not
  counted. Magnitude is the observer's own policy, published nowhere
  (§16.4). **A response names no prior record, by decision** [author,
  2026-09-30]: the subject already knows which meeting the verifier should
  be able to reference, having chosen the grant, and the counterparty cannot
  know it without the whole prior record — so a reference in the response
  would leak to no benefit. Whether a verifier honoured the retention it
  declared is therefore the **subject's private signal**, read from the copy
  it receives (§7.4.2), and the subject alone can attribute it.
- **Light clients vs infrastructure nodes are judged differently on
  availability.** Light clients have legitimately unstable uptime, so silence
  from them carries little weight; infrastructure nodes have none of that
  excuse — **the operator's instance holds their key too** (§23.3), so the party
  being queried has a device that is up whether or not they are. A consequence is that a presence record with an infrastructure
  participant is **more reliable as evidence.** That party can be expected to
  answer verification queries years later. Note this is a statement about the
  *record's* evidentiary durability, **not** about the participant's
  trustworthiness. Reliability and social trust are **separately typed channels in
  the evidence schema** (§16.6), that separation is enforceable. Whether a given
  policy keeps them separate is not; the reference policy does.
  - **But silence should not be free for light clients either.** Queries to an
    offline light client **queue at its patron**, resolving when the client next
    connects, and a reply that misses the ceremony reaches the querier
    **privately**: late replies are the participants' information, not part of
    the record, which simply carries no response from that verifier
    (`wire-format.md` §5.5). **How
    long to keep listening is the querier's own patience parameter** (§21.1) —
    nothing transmits a deadline, and a promise inside a permanently archived
    response would be stale noise the moment it passed. The missing response
    preserves the distinction without handing light clients an unfalsifiable
    excuse.
  - **Watch for hub concentration.** Weighting infra participation more heavily
    on the reliability axis creates a gradient toward meeting infra operators,
    which will make the presence graph hub-structured around infra operators. (Note
    that the users-per-infra-node figures — 110 for one node's span, 99
    asymptotically (Appendix B.2) — are *packing ratios*, how many non-infra
    nodes the structure places under one infra node, **not** a forecast of how
    many users will choose to run one. Actual operator density is unknown.) Those become high-capacity on the **reliability** axis only —
    §16.6 forbids the same weighting on the social-trust axis, and if an
    implementation collapses the two scalars this becomes a genuine
    re-privileging of a paying class. Check the metric against that.

#### 7.4.4 Matching, templates, and local storage

- **False rejection is the practical hazard, not false acceptance.** Cross-device
  matching under uncontrolled lighting, angle, ageing and occlusion produces a
  few percent false-reject rate; across q=5 queries the chance of at least one
  spurious `no-match` on an honest user is material. **A single negative must
  never be treated as damning by the reference policy.** The protocol's job is to
  expose the count and
  the `inconclusive` rate, and let policy set the threshold. A generous
  `inconclusive` band is also privacy-protective, since it blunts hill-climbing.
- **Template format must be canonical and versioned, and the version travels with
  the query.** Cross-client comparison requires a common extractor and fuzzing
  scheme. This is the one part of the presence layer that cannot be pluggable;
  everything above it can be. **The requirement is only checkable because the version
  is carried** (`wire-format.md` §4.5, query field 5): a verifier that cannot compare
  under it answers *unavailable* and asserts no basis, where a verifier left to guess
  would compare under its own scheme and sign a `no-match` indistinguishable from an
  identity mismatch. The subject's consent covers the version, so it is the terms of
  the comparison they countersigned and not merely the fact of one.
- **Local photo stores are themselves a hazard.** Device compromise or seizure
  exposes photos of everyone the user has met. Encrypt at rest under a key not
  held in normal working state; honour declared retention with automatic
  deletion.

### 7.5 Capture, fuzzing, and modality versioning

**Fuzzing target (query channel only).** Specific enough to discriminate from
~99% of humans; below the confidence level that would serve as court evidence.
This bound protects the *query channel* only. It provides little protection in
a record that also carries timestamp, location and graph position, which is why
the biometric stays local.

**Multiple images per capture.** Correct instinct for the false-negative
problem, but a burst of frames does not deliver it: failures within one session
are strongly correlated (same lighting, same angle, same glasses, same day), so
m near-duplicate frames give far less than the p^m improvement independence
would imply. The gain comes from **diversity, not count.** A guided
capture with varied angle and expression. **m = 3–5 retained** (chosen; §21),
taken **across the ceremony's enforced duration rather than ten or fifteen
seconds** [author, 2026-10-06]: what was never a requirement was the short
window — the prompted motion and parallax were, and the paragraphs below say
where in the four minutes the retained images come from.

**Bonus: the guided capture doubles as a liveness check.** Randomised prompts
producing motion and parallax are what distinguish a live face from a printed
photo, a screen replay, or a generated video. Presentation-attack resistance is
required regardless, so the capture should be designed for both purposes at
once.

**And the same camera holds the counterparty present for the whole enforced
duration** [author, 2026-10-06]. Deciding that a face is in front of the lens
rather than a blank wall is a capability the capture needs anyway; pointed at
the four minutes above it is what each party's own device uses to establish
that it met one person continuously. The device probes for a face throughout,
samples the frames where one is there, compares the samples for the **same**
face, and abandons the meeting on a gap longer than the maximum, on a
different face appearing while the one it was holding is absent, or on the gaps
summing past the allowed ratio by the end. The archived captures are then taken
from across that window rather than in one burst: **the prompts fall at random
through it and the retained images are the ones taken at them** [author,
2026-10-06], so the randomness that spreads the archive and the prompts that
make it a liveness check are one mechanism rather than two.

**What is not retained does not survive the ceremony.** Most of what the loop
takes is a continuity sample and nothing else: it is compared, and it is gone
when the ceremony closes. §7.5.2's commitment holds throughout — a compliant
client ends a ceremony holding no decryptable likeness of the counterparty —
so the samples are compared in memory, never stored unsealed, and the ones
selected are sealed under the subject's capture key like any other.

**The same-face test is the matcher verification already needs, at its easiest
point** [author, 2026-10-06]. Nothing new has to be chosen for it: the profile
and the algorithm a verifier uses to compare what it was sent against what it
holds (§7.3) are what compares two local samples taken seconds apart, and that
comparison is **strictly easier than the one the protocol already rests on** —
same device, same camera, same lighting, same minute, against §7.4.4's
cross-device matching across months at a few percent false reject (A9). A
matcher that cannot hold a face across twenty seconds of one meeting was never
going to carry verification, so the continuity check imposes no accuracy
requirement of its own and adds no second algorithm to pin (CAP-015).

**This is each party enforcing their own interest, and no part of the record.**
Nothing about the continuity check enters a transaction, no counterparty or
witness can tell that it ran, and a client that skips it weakens only the
standing of the user who ran it — which is why it is a commitment in
`light-client-requirements.md` §1.3 and not a rule anybody issues. The
reference parameters are a **ninety per cent presence ratio** and a
**twenty-second maximum gap** over the four minutes (§21), and they are the
reference client's to adjust, not the protocol's [author, 2026-10-06].

**Storage is not the constraint.** A face crop at modest resolution runs roughly
30–80 KB; five images is ~250–400 KB per meeting, and 200 meetings over 730 days
is under 100 MB. Capture *time* is the binding cost, not disk. **The continuity
loop does not change that, because what it holds is a lookback and not a
window**: a client that keeps every sample of four minutes is holding megabytes
of somebody else's face for no purpose the rule states, where a lookback longer
than the maximum gap is all that establishing continuity needs
(`light-client-requirements.md` §1.3).

**Template version 2 is the registry's first real entry**
[author, 2026-10-16]: `face/sface-int8-v1`, the extractor and matcher §22.2
chose, over a YuNet detection aligned to 112×112. **Version 1 is the
reference stand-in's** and names no modality: it recognises nobody, exists so
the ceremony runs end to end, and interoperates with nothing — a client met
under it answers *unavailable*. The entry fixes two lengths, because the
profile and the template are not the same object:

| | What it is | Length |
|---|---|---|
| **The profile** | 128 dimensions quantised to `int8`, fuzzed (§7.5) — what a query carries and what another client's matcher must read | 128 bytes |
| **The template** | the same 128 dimensions as `f32`, little-endian — what the holder's sealed store keeps and compares against | 512 bytes |

The comparison is **cosine** between the two, the template read directly and
the profile dequantised. **The number is what travels and the entry is what
it names** (`wire-format.md` §4.5, query field 5): a verifier whose engine is
not this one answers *unavailable* rather than comparing under its own
(§7.4.4), and the entry is what tells it which it holds. The template's fixed
length is also what §7.5.2.7's layout depends on — a holder reading its own
sealed store knows from the version how many bytes in front of the images are
the template.

**Modality versioning.** Retaining source photographs rather than templates
means any future still-image algorithm can be applied to old records. A break
occurs only at a generational change in capture modality — stereoscopic, depth,
LiDAR, which the still-image algorithms in use cannot match against a still.
Purpose-built cross-modal matchers exist in the research literature; a legacy
record cannot assume one. Policy for that turnover:
continue using still-image algorithms for verification against legacy records
while storing the new modality going forward. The
record therefore carries a **capture-modality field** now, so a future client knows
what comparison is possible without fetching the image itself.

**Default retention: 2 years**, declared in the record per §7.4.3. A *default*
rather than a limit: the subject enforces it by choosing whether to release the
capture key at all (§7.5.2).

#### 7.5.1 Retention rationale and the ageing/detection tension

**Nothing but a sealed capture has a retention window** [author,
2026-11-10]. The window below is the only one in this design, and it exists
because a likeness is the one thing a holder keeps that it cannot open: the
mechanism is the subject's refusal to release a capture key, which is
available for nothing else. Everything else a party holds it holds for as
long as it holds the thing itself — a contact and what travelled with it
until the contact goes, a record for good (§13.7.1, and
`light-client-requirements.md` §2 forbids pruning one). **Three things that
are not retention windows, so that none is mistaken for one**: a statement
of when something outside this network stops working, such as the expiry a
client declares with a doorbell endpoint (§14.1.5), which is a fact about
that endpoint and not a policy about data; a cache lifetime; and a store
bounded by count rather than by time. A timeout is not one either.

**The retention window is a default the subject enforces, not a commitment the
holder makes.** Captures are sealed under the subject's keys (§7.5.2), so a
holder retains nothing it can open, and the window is enforced by declining to
release a capture key. Two years is the value both parties can expect without it
needing to bind anyone. *(Breach surface, once the leading argument for a short
window, mostly dissolved with the same change: a seized store is ciphertext.)*

Two justifications carry the value:

1. **A Schelling point for excusable non-retention.** With a universal default,
   "older than the retention window" is a coordinated and checkable excuse rather
   than an idiosyncratic claim, and deviation becomes conspicuous. An identity
   whose counterparties all declare unusually short windows is visibly anomalous.
   With no default, every policy is idiosyncratic and nothing stands out, which is
   precisely the cover a shared-identity scheme needs.
2. **Limiting damage from subject ageing.** Face-recognition accuracy degrades
   with time between enrolment and probe: modest for adults over a few years,
   severe for minors, whose faces change substantially in 24 months.

**These pull against each other.** Longer retention improves detection of
slow-burn shared-identity schemes; shorter retention reduces false rejection from
ageing, and false rejection is the more common failure (§7.4.4). Two years is a
**compromise, not an optimum on any axis**, and is recorded as chosen, not derived
(§21).

**A retention year is 365 days**: 365 × 86,400 seconds, the same fixed-day
arithmetic as the 730-day pruning window (§13), and for the same reason:
calendar arithmetic differs across implementations and two clients would release
keys at different instants near expiry.

**A hard expiry is a cliff**: meetings older than the window become permanently
unverifiable, which is the regime a patient attacker would target. **The cliff is
accepted rather than softened.** A second, longer window for derived templates would
buy detection at the cost of keeping biometric material — smaller and less harmful on
breach, but still biometric and still irrevocable — for years after the images were
deleted, and it doubles every declaration, every key and every grant. **Recognition
is what a rotation rests on** (§9.1), not a stored template, so the longer window
had no second consumer to justify it.

**Re-enrolment defuses most of the ageing concern.** Parties who meet again
refresh each other's stored reference, so ageing degrades verification only for
identities met exactly once and never again — the low-value case. The reference
client refreshes on every subsequent meeting.

**Minors.** The ageing argument is strongest for young subjects and their
`inconclusive` rate will be higher under any policy. Rather than storing age —
more PII — rely on §7.4.3's subject-set retention policy and expect elevated
`inconclusive` responses in this population.

#### 7.5.2 Keystream-encrypted captures: the subject holds the key

**Each participant derives a per-ceremony capture key from a seed only they hold,
and hands the other that key at capture time; each seals its captures of the
other party under the key that party supplied, discarding it once the capture is
sealed.** The handover crosses the local interface between the two devices as
an anchored object of its own (`wire-format.md` §14.3.2) [author, 2026-10-02].
**Which verifier the counterparty selected** reaches the subject on the
end-to-end path between the two devices, as every other part of the
ceremony's conversation does (§7.1); the key-release step and the client's
review duty both need it.

So A's images sit on B's device sealed under keys **only A can derive**. B
stores ciphertext. A stores nothing for it — the key is derived from A's own
identity and the ceremony's id when A wants it (§7.5.2.6). B can decrypt only
when A releases a capture key and hands it over directly, which happens during
a subsequent ceremony involving A.

**Retention stops being a promise and becomes a consequence of meeting cadence.**
If A never releases the key again — no further ceremony with B, and no later
ceremony of A's that selects B as a verifier — B's copies are permanently
inaccessible without anyone deleting anything. Compare §7.5.1, where the two-year window is a commitment
nobody can verify.

**The subject holds the key to their own likeness on someone else's device.** Every
other mitigation here protects a holder's data from third parties; this is the only
one protecting the depicted person's data from the holder.

##### 7.5.2.1 What it does not do

**A non-compliant client defeats it entirely**, and nothing detects the difference.
Such a client can decline to seal its captures, retain the capture key it was
handed at sealing time, retain a released key after a ceremony, or keep plaintext
alongside the ciphertext. The capture-time handover adds no new trust class: a
compliant holder is already trusted to discard a released key after answering as
a verifier, and discarding the sealing key is the same obligation at an earlier
moment. §1.1's diagnostic returns *no enforcement
available*, as it does for every other client-side obligation.

**The honest claim is therefore narrower than it first appears: this changes what a
well-behaved holder is capable of, not what a hostile one is capable of.** What
makes it worth more than an ordinary retention promise is that compliance produces
a **structural** consequence rather than a continuing intention. A compliant holder
**cannot** decrypt afterwards even if they later want to, because they never held
the seed. The commitment moves from *"I will delete this"* to *"I run a client that
never gave me the ability"*, which is easier both to keep and to mean.

##### 7.5.2.2 Why this matters for who can participate

§7.2 makes biometric custody a real cost of hosting: an operator holding
identifiable face data acquires custody obligations they may have no way to
discharge. **A compliant client holds no decryptable biometric data at
rest**, which is a materially different position from holding a stored likeness,
though what follows from it depends on a jurisdiction this document does not
attempt to assess (§7.2).

Data held in memory only for the ceremony that displayed it is not a stored
likeness either. **But no regime surveyed here exempts transient memory as
such** — the GDPR's definition of processing reaches collection, consultation
and use rather than storage alone — so whether retention provisions reach it is
the same jurisdictional question §7.2.1 declines to answer, and is declined here
on the same ground.

##### 7.5.2.3 Retention becomes enforceable by the subject

**A enforces their own retention horizon by declining to release a capture key.**
No detection, no cooperation, nothing to audit: B's copy simply stays inert.

This inverts who holds the retention policy. §7.5.1's window was a commitment
**B** made about material B controlled; it is now a decision **A** takes about
material A holds the key to. A can enforce the declared period, enforce a shorter
one, or extend by continuing to supply.

**And A can make it irrevocable, at the price of the records** [author,
2026-10-17]. Declining is a standing decision A may reverse; deleting the
archive behind a series reissue is not, because the capture keys for that
window derive from pre-commitments A no longer holds (§7.5.2.6). So A has both
a reversible control and a final one, and the final one costs A the whole
window's history rather than the captures alone.

**So the declared window is a default rather than a rule.** Two years is what a
compliant client does absent instruction from the subject, and the value of a
common number is coordination rather than constraint, an evaluator reading a
record knows what to expect without needing it to be binding.

**Two consequences a client should surface rather than bury.**

**Withholding is now a deliberate act, and it looks like unavailability.**
`wire-format.md` §5.5 admits an `unavailable` response as a filled slot, which was right when
unavailability meant a verifier was offline or had deleted in good faith. It now
also covers a subject who chose not to help, and an evaluator cannot tell the
difference. That is the correct treatment, the alternative is asking evaluators to
infer motive from an absence, but it means a refusal is invisible rather than
recorded.

**A subject who withholds broadly degrades their own recoverability.** Every
counterparty A cuts off is one that can no longer answer `photo_match` if A later
needs a rotation (§9), leaving `personal_knowledge` as the basis. An aggressive
retention policy is therefore a trade against A's own ability to rotate, and a
client should say so at the moment the user sets it.

**The same reservation applies as everywhere else in this section: none of it binds
a non-compliant client.** A client that kept a released key, kept plaintext, or
never encrypted is unaffected by A's refusal, and nothing detects the difference.
What sealing changes is that a **compliant** holder has no way to defeat the
subject's decision, rather than merely an obligation not to.

##### 7.5.2.4 Interaction with verifier queries

**None, because the subject is always present.** §7.4.2 requires the subject's
countersignature on every verification query, so there is no case where B is asked
about A while A is absent. The sequence:

1. A and C perform a ceremony. C selects B as a verifier for A.
2. A signs C's query to B, carrying C's current template of A.
3. **In parallel, A sends B the capture key** for B's stored images of A, directly,
   bypassing C and every witness.
4. B decrypts, compares, and answers C.

**A side effect worth having: A learns which counterparties were selected.**
Verifier privacy is currently one-sided — P18 records that a verifier learns a
ceremony is under way while the subject learns nothing about who was asked. The
key-release channel makes it symmetric without a new message type.

##### 7.5.2.5 Interaction with key rotation

**Absent a restored backup, seeds die with the device — consistent rather than a new fragility.**
A rotated key inherits only local standing (§9); rotation never
carries state forward from beyond the local trust horizon. So a participant who
loses their device and its backup loses the ability to unlock their likeness on
every counterparty's device, in the same way and for the same reason they lose portable
standing (§10.2).

The practical consequence is that a post-loss rotation ceremony rests on
`personal_knowledge` rather than `photo_match`, which §7.4.4 already treats as the
weaker basis. **The scheme adds no dependency here; it makes an existing one
visible.**

##### 7.5.2.6 Construction: one sealed capture, one derived key

**The store is a sealed capture under a key derived from the subject's seed, not a
keystream the subject hands over in pieces.** Describing it as *N bytes of
keystream* left three things unspecified and one of them dangerous.

```
seed            the SUBJECT's own, derived from their identity key material
ceremony_id     the ceremony pre-commitment both parties countersign (§7.1)
k_capture   =   HKDF(seed, "rhtn/1:capture" || subject || holder || ceremony_id)
```

**The derivation is HKDF-SHA-256, exactly** [2026-09-02]: salt empty, IKM the
seed, info the ASCII tag `rhtn/1:capture` followed by the raw 32-byte subject
and holder keyhashes and the raw 32-byte ceremony pre-commitment, output
length 32. Stated to the byte because any divergence derives a different key
and the holder cannot decrypt what it sealed.

**The seed is the subject's identity seed and not a per-ceremony random**
[author, 2026-10-17]. It was 32 random bytes drawn per ceremony, which made
every capture key a piece of state that had to be kept, replicated to the
subject's other devices and survive a restore. Deriving it from the identity
instead means **a subject who can sign can release**: the key comes back
wherever the identity comes back, by the same act and with nothing else to
carry. The seed is pinned to the byte for the same reason the rest of the
construction is — two clients of one subject that disagreed on it would derive
different keys and neither could release what the other's counterparty holds —
and it is **SHA-256 of the ASCII tag `rhtn/1:identity-root` followed by the
identity's two algorithm seeds, the classical one then the post-quantum**
(§5.1). That it is a function of key material every client of the identity
already holds is the point: how a person carries their identity to a device is
the client's (§13.7.1), and pinning the phrase instead would have made the
client's business into the protocol's.

**What this costs is the per-capture erasure, not the final form** [author,
2026-10-17]. A subject could previously put one capture beyond their own recall
by deleting its seed. **Sequestration survives, priced in periods rather than
captures.** The derivation needs the ceremony pre-commitment, and no
transaction carries one — a record holds the capture's modality, count and
liveness (`wire-format.md` §4.5) and never the ceremony's id, which is why
§7.5.2.6 had to say where the subject keeps it — so a subject who takes a
series reissue and then deletes the archive behind it loses those
pre-commitments with the records, and every capture sealed in that window goes
permanently inert on every counterparty's device. Nothing in the protocol
serves a pre-commitment back: `wire-format.md` §7.9's fetch returns records,
and the subject has disarmed itself.

**The price is the records**, which is the point. It is all-or-nothing across
the window, it caps every future disclosure in that window rather than the
captures alone (`light-client-requirements.md` §2), and it is exactly the price
of putting any other history beyond reach — where the deletable seed made old
captures the one class a subject could sequester for free, one at a time, while
keeping the record that referred to them. **Within what the subject still
holds, their control is withholding** (§7.5.2.3): revocable in either
direction, as often as they like, and never a thing a counterparty can tell
from unavailability.

The exposure is unchanged by any of it: the per-ceremony seeds were ordinary
device state in the same backup as the keys (§7.5.2.9), so anyone who held the
one already held the other.

**Bound to the ceremony, not the transaction.** **Deriving it from `txid` would
be circular**: `txid` hashes the finalized
body **including verifier responses**, and sealing happens at capture, before either
exists. The pre-commitment is fixed before capture begins, is countersigned by both
parties and the witnesses, and is unique per ceremony: everything the binding
needed, available when the binding is made.

**Its construction is contributory** [2026-09-02]: each participant contributes
16 random bytes across the optical exchange (`wire-format.md` §14.3.1), and the pre-commitment is the SHA-256
of the ASCII tag `rhtn/1:ceremony` followed by the two contributions in
ascending participant-keyhash order.

**Those same two contributions key the local session** [author,
2026-10-05], under a label of their own (`wire-format.md` §14.3.2), so the
handover that carries this key across is confidential in flight. **The
protection is the session's and is not a second encryption of the key**:
the `CaptureKeyHandover` is the object `wire-format.md` §14.3.2 specifies, unchanged, and it
is protected because it rides an encrypted session. Before that ruling its
confidentiality in flight rested on co-presence alone. Either party's honest randomness makes
the value unique, so **neither party can force a repeat**, and a forced repeat
is the one thing worth forcing, since consents and capture keys bind to this
value. Stated exactly because both clients must compute the same 32 bytes.

The capture is sealed under an AEAD. **The subject grants access by releasing the
key, and withholds it by not**: there is nothing partial to grant.

**The AEAD is XChaCha20-Poly1305, exactly** [author, 2026-10-16]: a 24-byte
nonce drawn at random per sealing and stored beside the ciphertext rather than
derived, associated data the 32-byte ceremony pre-commitment followed by the
ASCII label of the slot being sealed, and the stored framing one version byte,
then the nonce, then the ciphertext. The extended nonce is what lets the draw be
random: 24 bytes do not collide at any capture count a device reaches, where a
96-bit nonce would want a counter and a counter wants durable state the holder
has no other reason to keep. **The associated data binds a slot to its ceremony
and to its place in the layout** (§7.5.2.7), so a slot lifted from another
ceremony and a template presented as a source image both fail to verify; the
labels are `template` and `image` followed by the index from one.

**Three problems this fixes.**

**Encryption is now authenticated.** A raw keystream is XOR, and XOR is malleable —
anyone holding the ciphertext and knowing the plaintext can produce a chosen
plaintext. A device thief could tamper with a stored capture and have it decrypt,
later and legitimately, to something the subject never presented. An AEAD refuses.

**A released key is useless to anyone but its holder.** The derivation binds
`subject`, `holder` and `ceremony_id`, so a key given to B does not open C's copy of the
same face, and cannot be replayed against a later ceremony. Without that binding a
subject releasing a key to one counterparty would silently release every copy in
existence.

**And the transfer problem disappears.** The subject sends a **32-byte derived key**, not megabytes of expanded
keystream. §7.5.2's earlier note about
radio throughput was chasing a problem that only existed because the
mechanism was described in terms of the expanded stream rather than what generates
it. **Any channel carries 32 bytes.**

##### 7.5.2.7 Layout: the template comes first and has a fixed length

**B derives the template at capture time and stores it ahead of the source images**,
under the same key. Each slot is sealed on its own, under its own nonce and its
own label (§7.5.2.6), so the ordering is what a holder reads by and not what
decryption depends on: **one key opens every slot of the capture**, and the
template's fixed length per modality version is what tells a holder where the
images begin.

§7.5.1 sets the retention window at two years and describes it as a commitment a
holder makes. **It is a capability the subject grants**, and the subject can close a
counterparty's access remotely without the counterparty acting or knowing.

**Constraints this imposes:**

- **The derived template is still biometric data** when decrypted, and is sealed
  under the same key as the images it came from. There is no lesser category here
  and no partial grant.
- **Truncated or unauthenticated ciphertext is a decryption failure**, reported as
  such. It is not evidence about the subject and must not be reported as a
  no-match: a verifier reports an identity judgment only where it ran the
  comparison that supports one.

##### 7.5.2.8 One sealed capture per presence record

**A ceremony seals a new capture; it does not replace an earlier one.** Each
presence record has its own sealed store, its own seed and its own retention
windows, ageing independently. **A verifier who has met the subject several times
holds several**, and the subject's grant names which to open (`wire-format.md`
§7.3).

**Querying prefers the most recent eligible capture**, because a stale template
matches worse and says less. Nothing forbids a subject granting against an older
one; that is theirs to choose, and choosing an older capture discloses less recent
appearance.

##### 7.5.2.9 The seed needs no backup of its own

**There is nothing per-ceremony to keep** [author, 2026-10-17]. The seed is
derived from the identity's own key material (§7.5.2.6), so whatever carries the
identity to a device carries the ability to unlock one's likeness on every
counterparty's device with it, and no separate store of seeds exists to be
backed up, replicated or lost on its own.

**Losing the identity still costs it, and that is expected behaviour rather
than a failure mode to engineer around.** A user who loses their key material
and rotates by presence (§9.1) returns under a new key, which derives none of
the old capture keys: it is the same loss, for the same reason, as losing
portable standing, since rotation never carries state forward from
beyond the local trust horizon (§9).

### 7.6 Route latency — what it can and cannot show

**Latency bounds distance from above, never from below.** The direction is easy to
invert and the inverted version is useless, so it is worth stating carefully.

A signal cannot travel faster than light, so a measured RTT *R* implies
distance ≤ (R/2) × v, with v ≈ 200 km/ms in fibre. Latency therefore gives an
**upper bound on distance, never a lower one**. Consequences:

- A **small** RTT constrains the location of the **endpoint answering the
  measurement.** Not necessarily a person, since traffic terminating at or
  tunnelling through a nearby proxy satisfies it equally. A **large** RTT
  **refutes nothing**: congestion, detours and queuing inflate it freely.
- Intersecting upper-bound disks from several witnesses yields a genuine coarse
  region. This is standard constraint-based geolocation (CBG).
- **Witness selection should therefore include nodes geographically near the
  claimed location**, since only a nearby witness can produce a tight bound.

**Resolution is worse than CBG's usual figures, because participants are on
mobile.** Radio access latency alone runs 20–80 ms, and 40 ms of baseline RTT
implies a bound of ~4000 km. Realistic outcome: **continental resolution** —
adequate for the gross impossible-travel checks this is meant to support
(Dayton and Tokyo three hours apart), useless for distinguishing Dayton from
Chicago. Do not design anything that needs city-level verification from this.

**Per-leg analysis.** Witnesses traceroute to participants and examine
individual hop latencies rather than only end-to-end time. This localises
*where* an anomaly sits and catches the characteristic signature of a relaying
proxy, a single hop with a large, otherwise unexplained jump. Caveats: many
routers rate-limit or deprioritise ICMP TTL-expired replies, so per-hop RTTs are
noisier than end-to-end minimums and frequently non-monotonic for reasons that
mean nothing; **some** MPLS configurations hide hops, though RFC 4950 extensions expose
label-stack information on others. Treat per-hop data as diagnostic,
not as added precision.

**Traceroute cannot reach the cell tower.** Mobile architecture does not expose
the radio access network to IP routing: the path a traceroute can see stops at
the carrier's packet gateway (PGW/UPF), tunnelling hiding tower, backhaul and
scheduling below it. Carriers aggregate to a small number of regional gateways, so egress
may be hundreds of km from the subscriber, and CGNAT often means the device IP
is not globally routable. The last visible hop yields carrier and coarse region
— not a tower. RAN latency also cannot be subtracted, because the
gateway-to-device segment bundles distance and radio scheduling with no way to
decompose them. Per-leg analysis therefore does **not** get below the continental
resolution stated above.

#### 7.6.1 Radio-environment co-presence is not used

Comparing local radio environments (Wi-Fi BSSIDs, BLE beacons) via private set
intersection is a natural-looking proximity check and **does not work here**, for
three compounding reasons:

1. **No timing binding, therefore forwardable.** A Wi-Fi scan is not
   instantaneous, so
   no challenge window tighter than a network round trip is achievable. A
   confederate standing in front of the honest party scans the room, ships the
   result to the remote key holder, and the remote party signs it. Overlap
   succeeds. **Radio overlap provides no anti-relay property whatsoever.**
2. **No threat left in the middle.** Under bilateral collusion the parties can
   agree on anything anywhere. Under unilateral fraud the dishonest party is
   physically present by construction and therefore has legitimate access to the
   same radio environment. There is no threat model in between that this catches.
3. **Narrow residual, unavailable where it matters.** The one case it uniquely
   catches is a naive remote relay, two parties on a video call, one pointing a
   phone at the other's feed to capture the codes, which the optical channel alone
   does not catch. The value would be that one case alone, and iOS blocks general
   *nearby*-BSSID enumeration for ordinary apps in its public APIs (an entitled
   app meeting further conditions — precise-location authorization among them —
   can read the **current** network's BSSID, which is not enough for this
   purpose).

Against that: PSI machinery, capability negotiation, BLE MAC rotation, and an
uncalibrated overlap threshold that would silently penalise rural users where
there is simply nothing to scan.

#### 7.6.2 Location evidence: assertion plus corroboration

**No single channel is authoritative.** Location is *asserted* by participants
and *corroborated* by independent channels. The protocol defines **at least two
assertion methods** so the ceremony survives any one being unavailable — a
property of the method registry, not a per-record minimum: **a record may carry
any number of assertions, including none** (`wire-format.md` §4.5), and how much
location evidence a record needs is the evaluator's policy.

| Channel | Type | Resolution | Notes |
|---|---|---|---|
| GNSS | self-reported | metres | Forgeable; weight by client attestation (§7.8) |
| Serving cell ID | self-reported | ~1 km urban, deployment-dependent | Forgeable; **Android only among documented public APIs.** iOS CoreTelephony publishes no serving-cell identifier |
| Witness latency bounds | independent | continental | Upper-bound disks, §7.6 |
| Egress gateway IP geo | independent | carrier region | Coarse; CGNAT-affected |

**The record carries which corroborations succeeded and at what resolution**, so
a later evaluator knows whether a meeting was located to ten metres or four
thousand kilometres.

#### 7.6.3 Co-presence evidence

**Ranging is not used** [author, 2026-10-24]. What this design takes as
evidence that two people stood together is what the ceremony itself produces
between the two devices: the **optical exchange**, screen to camera both ways,
which binds each party's key material and contribution to a ceremony-id that
both screens fix (§7.1); and the **guided capture**, which holds the
counterparty in front of the camera for the window and keeps what it saw
(§7.5). Both are short-range and line-of-sight, and both are relayable in
principle — a confederate's screen shows whatever a remote client instructs,
and a confederate's face is a face — so what they supply is *friction*: an
attacker must put a person and a device in the room, for the whole window,
under prompts chosen at random. No channel this design considered supplies
more than friction. Distance-bounding radio was the candidate that might
have, and deployed implementations have been defeated at the physical layer
without the ranging key; a near-field tap supplies friction of the same kind
as the screen and asks the two people to choreograph their hands for it.
Neither earns a field in the record.

**Consequence: co-presence evidence bounds an attacker's cost; it never
establishes co-presence.** This is consistent with what §7 already says —
proof of presence is **a cost, not an unforgeable primitive**, and bilateral
collusion defeats it regardless. Route latency (§7.6) is a plausibility
filter at continental resolution and is no part of the evidence.

**Self-reported serving cell ID** is available on Android through
`TelephonyManager` under location permission, and **is not available on iOS** —
CoreTelephony has never published a serving-cell identifier, and its carrier
properties are deprecated and return static values on current releases. It is forgeable by construction. It belongs in the same category as client integrity:
a trust-raising attribute weighted by attestation, never treated as a fact.

**Witnesses notarise; they do not verify proximity.** Under the corrected
physics of §7.6, the co-presence evidence that matters is generated *between
the two devices* and merely reported to witnesses. Witnesses timestamp, make the
event non-repudiable, and — each party's nominees being pruned by the other, so
that every survivor was nominated by one side and selected by the other
[author, 2026-10-19] — are not notaries a party simply chose for itself; what
curating a set past the prune costs is §7.1.1's. That is a
narrower role than the original sketch implied, and the record format must not
imply otherwise.

**Privacy cost:** traceroute exposes each participant's network path — ISP,
corporate network, approximate region, to whichever nodes are witnessing. This
is directed probing at a known moment, correlated to an identity, by nodes each
participant drew from its own contacts and the counterparty kept (§7.1.1),
which differs from ambient exposure.
A disclosure item for the consent surface, not a design constraint.

**What persists.** Witnesses compare their bounds during the ceremony, but **raw
measurements are not written to network state**. What the record carries is the
**per-witness corroboration.** Witness identity, method and bound radius, each
signed (§8.1's `corroborated[]`), so a later evaluator sees which corroborations
succeeded and at what resolution (§7.6.2) rather than a single pre-digested
figure. **There is no single "imputed location" field**, deliberately: one number
would hide which corroborations succeeded and at what resolution, which is what an
evaluator actually needs.

**The radius is witness-relative, and its interpretation is social** [author,
2026-09-03]: witness W's corroboration means *W bounds the participant within R
km of W*, and the record deliberately carries no coordinate for W — an
evaluator who recognises the witness knows where that witness is, and a
stranger correctly gets nothing, which is §16.1's evidentiary model applied to
geometry. A witness signing a falsely tight radius is therefore ordinary
attested-evidence lying, no different in kind from a false `protocol_ran` bit,
and weighed the same way: by the evaluator's recognition of the signer.

**Do not attempt proximity by network timing.** A 0.00001 light-second budget is
3 km, i.e. 10 µs of light travel, against 20–80 ms of mobile radio latency with
tens of milliseconds of jitter, a noise floor roughly 3000× the signal.
Repeated sampling helps less than it appears: minimum-of-many-samples is the
standard constraint-based-geolocation technique for suppressing *queueing*
jitter and does work for that. What it cannot remove is the **systematic
radio-access floor**, which is the dominant term here and does not average out. Proximity
comes from the optical exchange and the capture (§7.1), never from latency.

**Terminating vs relaying proxies.** A relay still traverses the attacker's true
position and loses the tight upper bound, so it is detectable. A *terminating*
proxy, a client genuinely running on a VPS in the claimed city — is
indistinguishable at the network layer. That case is what the optical
exchange and the capture exist for.

### 7.7 Location field
Coarse **geohash at precision 3–4**, not precise coordinates. Standard geohash
cell dimensions at the equator are ~156 × 156 km at precision 3 and
~39 × 19.5 km at precision 4 — **maximum dimensions, at the equator**; east-west
width shrinks with latitude. **Precision 3 is the default.** It satisfies every
intended check below and identifies a region rather than a venue.
Sufficient for the intended checks — impossible travel by rigorous induction
(two places thousands of miles apart within hours) and statistical divergence
from a user's typical patterns, while removing venue-level identification.

### 7.8 Client integrity
Every step depends on a sensor reporting honestly, and a modified client can
fabricate the camera feed and the timing. Hardware
attestation (Play Integrity, App Attest) would reintroduce the manufacturer as a
global trusted party, the same tension as §23.2's autonomous-participation entry raises about attestation. Resolution: attested
client integrity is **carried in the record and is not a requirement**, and
**this design gives hardware attestation no weight either** [author,
2026-09-30] — not as a gate and not as a signal — for the central dependency
on a manufacturer's root it would create and the platform lock-in it would
reward, an attested build on one platform and none on another being a
gradient toward the incumbent rather than evidence of honesty. Users on
unattested or open-source builds are not excluded and not discounted. The
field and its scheme registry remain open for integrity evidence that needs
no global trusted party. A user can only trust their own client's features,
never the presumed features of a counterparty's client.

---

## 8. The presence record

### 8.1 Presence record format

Field-level specification. **`wire-format.md` is authoritative on encoding**; the
shapes here are for reading alongside the rationale and will drift if edited
independently. All signature fields are **COSE structures** (RFC 9052); see
§5.1 and `wire-format.md` §1. `H()` denotes the canonical hash.

**A record carries no participant locator.** Nothing that transmits or evaluates
a presence record reads one (§8.1.1), and a historical position would be stale by
construction — `wire-format.md` §2.3's strictly-greater rule means any later locator
supersedes it. The absence removes the **historical** position series: records do not
trace where a participant sat over time. It does **not** remove position inference —
the keyhashes remain, an observer holding topology can look up where those keys sit
now, and the witness set still discloses a neighbourhood (§7.1).

**They have drifted already, and in a way worth naming**: the shapes below give
witnesses and corroborations their own `COSE_Sign1`, while the wire schema has
witnesses authenticate as **envelope signers** and gives corroborations no
signature of their own (`wire-format.md` §4.5). **Read the encoding document for
signature placement.**

```
PresenceRecord {
  # --- header ---
  type              : "presence"
  subtype           : enum{normal, formation}    # body — structural. §13.2:
                                                 # PERMANENT, never rewritten; a
                                                 # formation record must never age
                                                 # into looking like a normal one
  schema_version    : uint16
  txid              : H(canonical body)          # content-addressed
  started_at        : timestamp                  # body — monotonicity needs it
  finalized_at      : timestamp                  # body — retention and pruning
                                                 # (§13) read it
  disclosure_root   : bstr[32]                   # §8.1.1

  # --- participants (exactly 2) ---
  participants[2] {
    identity        : keyhash                    # permanent
    signature       : COSE_Signature within the envelope's COSE_Sign
    # retention and client_integrity are DISCLOSABLE (§8.1.1) and travel in the
    # disclosure set rather than the body. No locator: see below. Disclosure
    # consent is the per-query subject countersignature (§7.4.2)
  }

  # --- capture evidence (NO biometric data) --- DISCLOSABLE
  capture {
    modality        : enum{still, stereo, depth}  # §7.5, forward-compat
    image_count     : uint8                       # 3-5, guided variation
    liveness        : enum{pass, fail, not_performed}
    liveness_version: uint16
  }

  # --- location --- DISCLOSABLE
  location {
    asserted[]      : { method: enum{gnss, cell_id},
                        geohash: string(3..4),    # ~156 km at p3, ~39x19.5 km at p4; §7.7
                        self_reported: true }
    corroborated[]  : { witness: keyhash,
                        method: enum{latency_bound, egress_geo},
                        bound_radius_km: uint32,
                        signature: COSE_Sign1 }
  }

  # --- witnesses ---
  witnesses[] {
    identity        : keyhash
    nominated_by    : keyhash          # one of the two participants: the
                                       #   side whose own contacts the
                                       #   witness came from, §7.1.1
    attests         : { protocol_ran, both_responsive, latency_bound }
    signature       : COSE_Sign1
  }

  # --- verification queries (§7.3) ---
  verifier_responses[] {
    verifier        : keyhash          # a prior counterparty of the subject
    subject         : keyhash          # which participant was checked
    query_id        : H(query)
    result          : enum{match, no_match, inconclusive, unavailable}
                                       # no pending value: an unreachable
                                       # verifier simply does not appear
    selection_basis : enum{met, in_horizon, reachable, discretionary}
                                       # the SELECTOR's claim of why this
                                       # verifier was picked (§8.1.2) —
                                       # tier-aligned; met and in-horizon
                                       # are distinct facts (§16.2.1)
    basis           : enum{photo_match, personal_knowledge, both}
                                       # absent when result is unavailable —
                                       # no evaluation, no basis
    template_version: uint16           # omitted when basis = personal_knowledge
                                       # or absent
    subject_consent : COSE_Sign1       # BY THE SUBJECT, over the query_id —
                                       # see `wire-format.md` §5.6 (§7.4.1)
    signature       : COSE_Sign1       # BY THE VERIFIER
  }
}
```

**Why `basis` is a separate field.** A verifier who personally knows the subject
does not need a stored photograph, and their memory outlasts any retention
window. But the two bases fail in opposite directions: **human memory is robust
to elapsed time and vulnerable to persuasion** — "it's me, I lost my phone" from
someone who looks roughly right is the classic social-engineering vector, and a
friend under social pressure signs what a matcher would not, while **template
matching is unpersuadable but degrades with time, lighting and ageing**. Neither
dominates, so the record distinguishes them and lets policy weight them
differently. A `personal_knowledge` response from a long-standing high-trust
contact may reasonably outweigh a `photo_match` from a one-time acquaintance.

Note also that a photo match is computed on the verifier's own device and
reported as an assertion — **no third party can check it was performed
honestly**, exactly as with a memory claim. The photograph protects the
*verifier* from being deceived; it adds nothing to third-party verifiability.
Retention therefore matters in proportion to how weakly the verifier knows the
subject: redundant for close friends, essential for someone met once years ago.

**Why verifier responses live in the record rather than going to witnesses.**
If C receives the verification result privately, a C colluding with a fake B
simply suppresses a negative and the record still looks clean, which destroys
the check's value to third parties, who are the people the record is for.
Carrying A's signature in the record means C cannot fabricate it, and **the
dual delivery of §7.4.2 means C cannot suppress it either while B is honest**
[author, 2026-09-03]: A's response reaches B as well as C, and B withholds the
envelope signature from a proposed body omitting a response B holds. What a
*colluding* C and B can still do is finalize thin — omission by agreement —
and a thin record is visible evidence weight (`wire-format.md` §5.2): the pair
buys a record that says little, not a clean one. **The absence of a
verifier response is not itself visible**, and no argument here may lean on
it: selection is not deterministic, so there is no selected set against
which an absence could be expected. This
beats routing through witnesses on integrity, since the attestation persists
rather than living in witness memory.

**It is a trade, not a dominance.** Persisting verifier identities in the record
exposes a sample of the subject's *prior* counterparties to every future
evaluator; §19.2 treats the resulting social-graph leakage as an open finding.

**The verifier sample.** *Newly created encounter evidence should query a
sample of the subject's prior counterparties, sized by a reasonableness
criterion and selected by the counterparty's own recognition.* The sample sizes
the evidence; **it does not gate finalization** [author, 2026-09-01]: the record
finalises with whatever responses arrived, an evaluator reads the count against
the criterion, and late replies reach the participants privately, never
retro-inserted (`wire-format.md` §5.5). Present encoding:

> For a subject naming *n* prior counterparties in its bundle, seek
> **min(floor(n/2), 10, |candidates|)** verifiers,
> where `|candidates|` is the count of **distinct** prior counterparties. The third
> term is necessary because *n* counts transactions while candidates are people:
> twenty meetings with one person would otherwise demand ten verifiers from a pool
> of one. Rounding is **floor**, stated explicitly because an unstated rule differs
> by one query at every odd *n*. ***n* is the subject's own claim**; it counts a
> bundle the subject curates, so this is a **reasonableness criterion**, never a
> security check (§8.1.2).

**The number is a ceiling, and at least one is asked** [author, 2026-10-30]: it is
the most verifiers a party's side of the record carries, ten being the cap that
keeps the record of manageable length and bounds what bystanders learn; and a
selector asks at least one of the offered wherever one is offered, attempting
prior counterparties until the number is reached, so a subject with a single
prior counterparty is asked of that one and the criterion is met with or without
their answer. A brand-new identity has n=0 and queries none; an established one
caps at ten, so the check never scales with history. Non-responsive verifiers are noticed and
de-trusted **separately**, as a fact about the verifier, rather than blocking the
transaction.

#### 8.1.1 Selective disclosure, and what it reaches

**A holder can withhold the fields a given recipient has no use for.** Each disclosable field is committed as a salted digest and the body
commits to the list; the envelope signature covers the body, so a recipient verifies a
partial presentation against the same signature. Encoding: `wire-format.md` §4.5.1.

**Disclosable — six fields:** location evidence, per-participant retention,
client integrity, and capture parameters. *`started_at` and
`subtype` are body fields rather than disclosable ones: the structural rules
consume them, and withholding them would conceal nothing — `finalized_at` already shows the
ceremony's day, and a formation record's
absent evidence arrays announce its subtype regardless.*

**This was scoped by a sweep, not by preference.** Eleven exchanges transmit or
evaluate a presence record, and what each actually reads decides what may be withheld:

| Exchange | Reads | Location? |
|---|---|---|
| Ceremony, at creation (§7.1) | everything | were there |
| Witness signing (§7.1) | its own corroboration | **contributes it** |
| Verification by query (§7.3) | a fuzzed profile and a query id, **not the record**, which does not exist yet | no |
| Verifier selection (§8.1.2) | the handed bundle — the selector's own act, replayed by nobody | no |
| Response accounting (§8.1) | verifier responses | no |
| Structural verification (`wire-format.md` §3) | the body: signatures, back-pointers, timestamps, subtype, participant distinctness | no |
| Adoption's proof-of-presence reference (§6.1.1) | that the record exists and names these two parties | no |
| Archive presentation to a prospective patron (§16.7) | signatures, and counterparties the patron already knows (§10.1) | **benefits** |
| Trust metric (§16.2) | graph edges — adoptions, and the acquaintance edges a presence record or peering establishes (§16.2.1). **That an edge exists, never the record's disclosable contents** | no |
| Presence-anchored key rotation (§9.1) | verifier responses | no |
| Late response, capture key grant (`wire-format.md` §7.3, §7.4) | `txid` | no |

**Ten of eleven have no use for it.** The mechanism exists because a record currently
reaches all of them whole.

##### 8.1.1.1 What it does not reach, and why

**Not the signer set.** `kid` sits in the COSE protected header, on the envelope,
outside the body, so **every participant and witness keyhash is on the record however
little the body discloses.** Worse, `wire-format.md` §3 infers signer role by comparing
each `kid` to the body's fields, so withholding the participant or witness lists would
break role inference: a correctness failure, not a privacy limit. That inference was
itself a deliberate choice, and a signer-role field was rejected as redundant and
forgeable.

**So P2 and C2 are untouched** — the verifier and witness graph is the High finding
this cannot help with. §19.2 records the only direction that would, threshold or
aggregate signatures, and what it costs: the legibility of who answered.

**Nor the record's evidential core.** Chain back-pointers, participant and
witness keyhashes, `finalized_at` and the verifier responses all stay in the
body: they are what an evaluator weighs by recognition (§16.1), and who took
part is the one thing a presence record exists to say.

##### 8.1.1.2 The use and the harm are the same computation

**Location's one legitimate consumer needs a series, and so does the leak.** §7.7
gives the checks as impossible travel by rigorous induction and statistical divergence
from a user's typical patterns — both longitudinal, neither supported by a single
geohash. P21 says the harm is longitudinal for the same reason: a time series of coarse
cells reveals commuting, travel, employment and residence.

**So field-level disclosure cannot separate the use from the harm. It separates
audiences.** The party that legitimately runs impossible travel is a prospective patron
reading an archive prefix — the same party P19 flags for receiving an intelligible
history and C4 flags for reading it against local knowledge. **That is the trade this
mechanism offers and the whole of it**: the one recipient with a use for location is
also the most dangerous holder of it, and everyone else stops receiving it.

##### 8.1.1.3 Withholding is visible

The digest count and labels always travel, so a recipient knows a field exists and was
withheld. Same posture as an unanswered query and an `unavailable` response: absence is
legible and a policy may weight it, rather than being silently indistinguishable from a
field that was never there.

**Over-asking is not available.** A recipient can weight what it receives however it
likes — §16.1 makes policy pluggable, but it cannot make an exchange carry a field the
exchange does not define. §1.1: the evidence schema is the one thing that is not
pluggable, because the schema is the interface and policy is only the interpretation.

**Cost: 16 bytes per disclosable field at rest**, about 112 bytes on a ~35 KB record,
**0.3%**. Presentation size does not otherwise fall — a presence record is ~96%
signatures, so this buys disclosure control and not bandwidth.

#### 8.1.2 Verifier selection

**Selection is by recognition, and determinism is retired** [author,
2026-09-01]. The old rule — a hash-rank sample over committed nonces, so the
parties could not influence which prior counterparties were selected — rested
on a pool the parties do not control. The pool is a bundle the subject curates
(`wire-format.md` §5.4), and a deterministic pick over a curated list is the
curator's pick. It also served the wrong audience: the pick's regularity was
provable only to someone holding the subject's full history as of the
ceremony, which the bundle model and §19's privacy posture both refuse to
grant anyone. What every evaluator actually does: here and everywhere else
(§16.1) — is weigh who answered by whether they recognise them.

**The PoP is a connection between individual users, not between subnets.** Its
most important property is that the participants themselves are confident in
who they met, and can prove that meeting to another person who has met the
same counterparty. Selection now serves exactly that property:

- **Each participant selects the other's verifiers**: the party who performs
  a selection is never the party it is about. Unchanged.
- **The selector picks people it can vouch for**, in descending
  trustworthiness: users it has met; users in any of its trust horizons;
  users someone in any of its trust horizons has met; users in the trust
  horizons of users it has met, where foreign topology is visible at all. Two
  edges over the graph of meetings and horizon-mates is the halting
  condition.
- **Where the bundles leave the criterion unmet, the parties go fishing,
  one candidate at a time, in turns** [author, 2026-10-11]: either proposes
  one further prior counterparty from its own history, as an introduction,
  for the other to test against its own knowledge, and the other answers
  with one of its own — a conversation on the end-to-end path between the
  two devices, seen by the witnesses and recorded nowhere. The bundle is
  meant to be enough on its own: a handful from each side, of which two
  acceptable and available from each would do. One at a time is what keeps
  a party from handing over its whole meeting history in the bundle, or
  having it drawn out in successive bundles: each turn is one disclosure
  decision, and a party that has exposed as many counterparties as it
  cares to accepts the next proposal and moves on. After the bundle,
  acceptance is the rule: every mutually reachable candidate is taken if
  available, quality filtering ended with the initial bundle, and a
  counterparty declining available candidates to extract more names is
  visible to the party being fished.
- **The remainder is discretionary fill**, and marked as such: each response
  carries the selector's claim of its basis (`wire-format.md` §5.5), because
  a later evaluator cannot reconstruct the selector's acquaintance graph and
  should not be invited to guess.

**The number sought is `min(floor(n/2), 10, |candidates|)`: a reasonableness
criterion, not a security check.** *n* counts a bundle the subject curates, so
it is entirely the subject's claim; the formula sizes diligence, and an
evaluator comparing a record's response count against it learns how thorough
the ceremony was, never how complete the history is.

**Recognition ranks the pool and never shortens it** [author, 2026-10-30]: it
is the criterion for choosing among the offered — those the selector has met
before those in its horizon before those one edge beyond — and not a limit on
who may verify. Where the selector recognises nobody it asks strangers, marked
as its discretion, since one verifier who is a stranger is better than none; what
such an answer establishes is the evaluator's to weigh (§7.3).

**What protects each party is their own act, not a recomputation.** The
selector queried people *it* trusts about the counterparty's continuity; the
subject consented to every query about itself (§7.4.2) and released every
capture key (§7.5.2); and a later evaluator weighs the responders by its own
recognition. Nobody owes anyone a proof of how the picking was done, and no
distant audience could have checked one.

### 8.2 Presence transactions at the network layer

- **Propagation class: attestation → pull, not push** (§15). *Whenever evidence is
  delivered in response to an evaluator's request, the delivery MUST
  cryptographically bind that evaluator's challenge*, so solicited and unsolicited
  evidence are locally distinguishable. Present encoding: the delivery carries the
  requesting evaluator's nonce. The reference
  client never floods presence records; a foreign implementation that sends them
  unbidden cannot be prevented, only recognised. Stored by the two participants, their patrons, and the
  witnesses; fetched on demand by evaluators.
- **Signature tier: post-quantum.** This is the one transaction type where the
  §5 tiering argues *for* PQ signatures rather than against — presence records
  are low-volume and must remain verifiable for decades, which is exactly the
  long-validity case. With ~10 envelope signers — 2 participants and ~8 witnesses,
  since **verifier responses are embedded evidence signing classically rather than
  envelope signers** (§5.1), at ML-DSA-65, expect **~35 KB per record** (10 × 3,373 B —
  each signer contributes one classical and one PQ entry, §5.1 — plus body; 26–48
  KB across the three parameter sets). At 200 meetings over 730 days that is ~7 MB
  per user — negligible.
- **Immutable once finalized.** *Once every party required to authenticate a
  piece of historical evidence has finalized it, nobody may alter that evidence
  in place; later assertions must be separately signed and must cryptographically
  refer back to the evidence they supplement.* Present encoding: `LateResponse`
  (`wire-format.md` §7.4), a separately signed response naming the record's `txid`.
- **Rate**: far below the 1-per-100s threshold in §1. Ceremony duration is
  deliberately minutes (§7.1), which caps throughput at the human.

## 9. Key compromise and key rotation

**The threat decay cannot reach.** Inactivity decay (§16.5) is useless here: a
compromised account has *fresh* activity by definition. The danger is not the
acquaintance who disappears for two years and returns. It is an account that
legitimately built standing over years being taken over, with the attacker
cashing out that endowment in a burst of abuse.

### 9.0 Rotation is adoption

**Four words, and they are not interchangeable** [author, 2026-11-05]. This
section is where they are fixed, because three of them were used for each
other's meanings and the confusion reached the code.

| | What it does | What it keeps |
|---|---|---|
| **key rotation** | replaces the key a subnet knows you by, one subnet at a time (§13.6), anchored by presence (§9.1) | local status, permissions and state — the new key is adopted *as* the member the old one was |
| **series reissue** | restarts the sequence your transactions count in, so history can branch per subnet (`wire-format.md` §4.6) | the key **and** the data; nothing is replaced and nothing reloaded |
| **restore** | brings data back to the key that already held it — from a backup (§13.7.1), or an archive a holder kept | the key, the series, and everything but what was lost |
| **`Recovery`** | **a block on the wire and nothing else** (`wire-format.md` §4.1): the old key's signature and a counterparty's recognition, which is how a rotation carries its inheritance | — |

**All three procedures keep local status, permissions and state** [author,
2026-11-05]: none of them is a way to lose standing in a subnet. Where this
document says prior standing is *abandoned*, it means the case below — a key
adopted with no `Recovery` arrives as a genuinely-new user, vouched for
afresh — and never that rotating costs a member what they hold.

**So "recovery" is not an operation here.** A key coming back by presence is
a rotation; data coming back is a restore; the thing called `Recovery` is the
block that carries the first one's inheritance.

**Adoption and key rotation are one operation, not two.** Both instantiate a
keypair on the network with some initial attestation state, and the credibility
of both is bounded by the credibility of the vouching party. Archive ingestion
is already an optional part of adoption (§16.7), so adoption spans the
genuinely-new user *and* the arriving user carrying a decade of history —
rotation is simply the case where the presented archive belongs to a different
key.

**Seal the old line as the old key's last act.** "Evaporates" describes propagation,
not capability: the old key still exists, and nothing so far stops it publishing a
fresh locator to anyone holding a stale one — §12.3 Case 2 guarantees those holders
have no other source of truth, since nothing redirects on the subject's behalf.
**Setting the retired series to its maximum counter forecloses that**
(`wire-format.md` §4.6), at the cost of one self-signed locator, unilateral and
needing no patron. The old key is in hand wherever the rotation carries its
inheritance, since it signs the `Recovery`, so that is the moment to spend it.

**It does not burn the key globally, and cannot.** A seal reaches exactly as far as
the locator carrying it, so parties you never contact and subnets you never enter
never see it. **They are also not the population at risk from it**: redirection needs
a cached locator to redirect, and someone holding none has nothing to be moved. A
thief presenting the old key to them is attempting a *first contact*, which §12.3
Case 0 makes an out-of-band act: a meeting or a referral from a mutual contact, and
which the presence layer answers rather than the routing layer. **Affirmative closure
for the parties you reach, and silence about the rest**, which is the right division
because the two face different attacks.

**Burning a key outright needs no mechanism of its own: rotate, and never reissue.**
A series is continued by a patron-countersigned reissue (`wire-format.md` §4.6), so
declining to take one leaves the sealed line as the last word that key will ever have.
Sealing and continuing is a repair; sealing and stopping is a retirement. **The
difference is entirely in what the subject does next**, and the protocol needs no
revocation object to express either.

**So a rotation evaporates the old identity and instantiates a new one, and whether
the inheritance is carried at all is the subject's choice.** A plain rotation
carries nothing: the upstream sees a disavowal and an adoption in quick succession
and **cannot prove they are the same person** — the arriving node may equally be one
that displaced another from a slot. A **rotation** adoption is the other case and
publishes the link deliberately, `prior_key` plus verifier continuity attestations
(`wire-format.md` §4.1), which is why §19.7 item 3 accepts that a rotation destroys
unlinkability. **That publication reaches the horizon and stops there.**

**Beyond the horizon neither case exposes anything**: the old locator is simply an
address that stopped working, with no explanation offered and none available. This
is why no message anywhere reports that a key was rotated, and why a currency
attestation asserts only that an identity is current in its issuer's subnet
(§12.6.5).

In flow terms they are identical: each admits a vertex whose inbound capacity is
limited by its vouchers, so §16.2's min-cut metric handles both unmodified.

**No separate discount is needed**, and none should be added. A rotated key's
trust reaches an observer only through the attesters
who bound old key to new, so it is capped by *their* capacity, the original
identity had many independent paths accumulated over years, the rotated one has
however many verifiers vouched. The discount is arithmetic, not policy, and
specifying it separately would double-count.

*Caveat:* this is a property of the **reference metric, not the protocol**. A
node running a naive metric that tallies archive transactions directly would
grant the new key full credit. Same tension as §16.4.

**Verification is evidence, not authority.** A verifier supplies a signed
"this is the same person" fact, by photo match or personal knowledge (§8.1's
`basis`), which is an *input* to an adoption performed by a patron. The patron
bears the responsibility, since their countersignature is what is on the line.
This is exactly the shape §7.3 already uses and needs no delegation primitive.

**Verification is bounded by trust reachability, not data visibility.** A
verifier anywhere holds their own presence record of the old key, since
attestations are stored by participants rather than scoped by horizon. What a
distant verifier lacks is *capacity*: under a flow metric there is little or no
path from the returning user's old neighbours to them, so the attestation is
valid and conveys nothing. The constraint is therefore soft, an unusually
well-connected distant verifier could still convey something, but in the
typical case a verifier outside the user's last active trust horizon cannot
substitute a new key for an old one without bringing the user into their own
neighbourhood, which is to say: without adopting them.

**Rotation cost scales with reach, automatically.**

| Rotating through | Topology change | Cost |
|---|---|---|
| Your own patron | None. They re-adopt you under a new key | Minimal; the common case |
| A nearby node in your trust horizon | Local | Modest |
| A distant friend who knows you personally | Transplant into their neighbourhood | Loss of old position and most standing |

No parameter tuning required. It also answers "what if my patron is the
attacker": rotate elsewhere and accept the transplant.

#### 9.0.1 One procedure: key and presence together

**A rotation that carries its inheritance carries both the old key's signature
and a prior counterparty's in-person recognition.** Neither alone is enough, and
there is **no lost-key variant**. A plain rotation carries neither and claims
nothing, which is §9.0's other case and the subject's to choose. **The
recognition requires a meeting, and requires it every time** [author,
2026-09-05] — for a linked rotation, the two names it once had being one thing
procedure (§9.0). `wire-format.md` §4.1's `Recovery` block puts it in the
field's own definition: the presence half is *"a prior counterparty who **met
the subject again** and recognised them."* Past acquaintance is what makes
somebody eligible to recognise you; meeting again is what they do. **§6.1.1's
former-patron route does not reach here**: a rotation is not a node moving
between patrons, and nobody's countersignature substitutes for the human act
§9.1 turns on.

| Half | What it proves | Why the other is still needed |
|---|---|---|
| **The old key signs** | Possession of the identity being rotated from | A thief holds that key too, and could rotate with it |
| **A prior counterparty recognises you, in person** | A human who knows you says you are you | A verifier can be mistaken or lying, and nothing checks it |

**A key you cannot sign with is not recoverable.** You make a new identity and are
re-adopted by people who know you. This is harsher than a rotation mechanism and
cheaper than one: subnet status is a vague thing, and in a network of close personal
acquaintance a team that recognises you reconstitutes your access quickly.

**The residual, accepted.** A patron who steals your key can satisfy both halves in
its own subtree; it holds the key and it can assert the recognition. **That subtree
is effectively its property**: if it wants to stand up a straw man and call it by
your name, the answer is to go elsewhere and make new friends, which the design's
whole exit argument already assumes you can (§6.2.1).

#### 9.0.2 Propagation, and identity forking

Rotation propagates as **the topology transactions it is made of** (§15) — a
disavowal and an adoption — pushed within the horizon and folded into aggregate
state beyond.

**Whether the two can be linked is §9.0's two cases, and they behave
differently.** After a **plain** rotation no message says "rotation" and no
inheritance is carried anywhere: a horizon member sees a disavowal and an
adoption in quick succession and cannot prove they are the same person, which
is the subject's privacy choice and the reason §19.7 item 3 exists. A
**rotation** adoption publishes the link on purpose — `prior_key` and the
successor statement travel inside the adoption itself (`wire-format.md` §4.1
field 6), which is topology class and forwarded byte-for-byte
(`wire-format.md` §10.1).

**A fork needs no notice object, because the path sees it** [author,
2026-10-16]. Fork detection rests on an inquirer who receives divergent
assertions telling both patrons (§9.0.2's rule below), and an inquirer-signed
notice naming the two conflicting assertions was considered as a way to make
that observation durable. **It was not adopted.** The resilience is not one
inquirer's diligence: a rootward memo passes every node on the path (§15), so
**every upstream node sees the same divergence** and the first to act is
whichever acts. A malicious node on the path could withhold the memo and
notify nobody — and a notice object would not compel it either, since nothing
makes a party speak (§1.1). An artefact that changes neither the honest case
nor the dishonest one is machinery for its own sake.

**So within the horizon a rotation adoption replaces the binding, and does not
sit beside it** [author, 2026-09-05]: members holding the old key **remove it
from their records and overwrite it with the new one**. The publication
reaches the horizon and stops there (§9.0), so **beyond it nothing changes**:
those parties never receive the adoption, go on holding the old and new keys
as **separate entities**, and are handled by a **currency-attestation query**
addressed using the anchor and path the introduction already carries
(§12.6.5). What they learn on contact is whether that identity is **currently
attested**, never what became of one that is not.

**Rootward, no message says "rotation" and the inheritance is not carried —
and this is structural, not a convention.** What travels past the horizon is
the memo (§15.2), and its five fields are the patron, the patron's position,
the slot, the transaction's timestamp, and the key now occupying that slot
(`wire-format.md` §10.2). **There is no field for a prior key and none
discriminating a rotation from any other adoption**, so an ancestor sees a
slot emptied and a slot filled and has nothing with which to join them. The
horizon is therefore not merely where the link stops being *sent*; past it
there is no object capable of carrying one. So the gap
§15 appeared to have is **not a further message class**; it is a propagation
*pattern*, "push near, redirect far", available to topology-class messages.

**Forwarding-record authority** cannot come from the old key, which may be
precisely what was compromised. It comes from the adopting patron's signature
and the verifier attestations behind it.

**Identity can fork, and that is correct behaviour, not a defect.** Two
competing rotation claims become two adoptions by different patrons, and since
the two keys are distinct nodes each with their own patron, both can be
simultaneously valid. Observers route
to and trust whichever attester they trust; there is no mechanism to declare a
single heir to an archive, and two keys may carry lineage from the same history
indefinitely.

**A fork costs the old key a second signature; one leaked proof does not make
heirs.** Each successor is authorised by its own statement from the old key
naming *that* successor and *that* patron (`wire-format.md` §4.1), so a party
who merely observes one rotation cannot assemble a competing one from it. Two
claims therefore mean the old key signed twice — the legitimate holder once
and a thief once, each to their own patron, which is the case below, and not
one proof spawning unlimited successors.

**A fork does not give one observer two current keys; it gives it a choice.**
The overwrite above is per identity per observer, so a member receiving two
competing rotation adoptions for the same `prior_key` does not hold both as
current — it resolves to one, by which patron it trusts, which is what
"choosing between X and Y" below means. Both successors remain valid *nodes*
network-wide; what is not global is which of them any given observer treats as
the continuation. §6.2's monotonic sequence number cannot help even in principle,
since a thief holding the key signs a higher counter than the legitimate owner.

The paradigm: **one secret authenticating to mutually non-interacting networks**.
A person's LinkedIn reputation and Twitter reputation are separately persisted
and the platforms neither talk to nor trust each other, yet nothing prevents
using the same password on both, or changing it on one and not the other. The
adversarial case maps too: a stolen password changed on one site loses you that
site and leaves the other intact, restored through that site's own process.

**Implementers assuming an identity has one current key *globally* will build
something subtly wrong.** Within one observer's horizon there is exactly one
current key per identity, because a rotation adoption overwrites the binding.
Across horizons there is no such thing: the same person is one identity to
those who received the adoption and two unrelated ones to everyone else, and
no party holds a view that reconciles them.

**Boundaries are ragged, not clean.** Unlike the SSO picture, a fork can be
*intra-org*: a thief adopted by patron X and the legitimate holder by patron Y,
both inside the same trust horizon, leaves shared neighbours holding two claims and
choosing between X and Y.

Two consequences requiring mitigation:

- **A fork can be invisible to the forked-from.** With a password you notice when
  login fails; here, a thief adopted in a neighbourhood you do not reach leaves
  you operating normally and unaware.

  Mitigation: a node's patron holds a signed **currency attestation** (§12.6.5),
  and this is **pulled, not pushed**. When a node introduces itself to a distant part of
  the network, the anchor and path in its locator (§12.1) tell the recipient which
  patron to query. A thief's patron will answer with a competing assertion —
  which is the point; visible-but-unresolved beats invisible, and this
  architecture tolerates that state everywhere else.

  This is **not a new push obligation**: the currency-attestation query is the pull
  endpoint of the "push near, redirect far" pattern (§15) already specified above.
  The rotation *delta* is pushed within horizon, because the neighbours there need
  it to keep routing; the currency *state* is queried by everyone else on
  contact. Volume therefore scales with introductions rather than with
  population, and the control plane is never flooded with standing assertions
  nobody is asking for.

  - **Divergence notification.** Pull makes a fork visible to *inquirers*, not to
    the forked-from — neither the legitimate holder nor their patron learns of a
    competing claim adopted elsewhere. **A conforming inquirer who receives divergent assertions notifies both patrons.**
    The inquirer is the only party holding both claims at once, is already in
    contact with at least one, and has an obvious interest in the answer, so
    discovery is a byproduct of inquiry rather than a broadcast obligation.

    **Nothing compels this and no patron can detect its absence.** A patron
    receiving no notice cannot distinguish *no divergence was observed* from *an
    inquirer observed it and said nothing* — the inquirer is an arbitrary third
    party sharing state with neither patron (§1.1). **What can be made durable is
    the observation, not the behaviour**: an inquirer-signed notice naming the two
    conflicting assertions would be evidence standing on its own. Unspecified.

    **The disclosure this creates runs in the design's favour.** It reads at first
    as a privacy cost — a stranger's inquiry generating notifications that name
    parties to it, and that reading does not survive inspection. **The
    inquirer's exposure predates the rotation**: a thief holding the key already
    reads everything addressed to it, so whatever the inquirer lost was lost at the
    theft. A rotation only lets the legitimate holder regain one subnet, up from
    none.

    **And a third party who sees a rotation and doubts the un-rotated binding
    elsewhere is doing the right thing.** It devalues the memberships the thief
    still holds. This is the only mechanism here that damages a thief across
    subnets they retain, and it works precisely because the fork is visible.
  - **Patron unavailability.** A leaf node's patron may be a light client with
    unstable uptime. Fall back to the patron's **siblings**, who already
    replicate its data (§3.4). "No answer from patron or siblings" must be
    distinguishable from "answer attests this identity is current".
  - **Staleness.** A cached currency attestation goes stale if the subject's
    identity is superseded afterwards, the same shape as locator staleness and
    given the same treatment: a TTL on the answer, and **nothing that redirects**.
    §12.3 Case 2 is explicit that no party holds a pointer to where a superseded
    identity went — the holder re-resolves from a higher ancestor or re-establishes
    socially, and learns nothing about why.
- **Misconduct must not bleed across an unauthorised fork.** If a thief's key
  commits fraud, an observer might discount anything carrying that archive,
  staining the legitimate holder. Norm for the reference metric: *responsibility for an
  action attaches to the actor that authorised it and to the parties that vouched
  for that actor at the time; shared historical evidence must never transfer
  responsibility between competing successors that did not authorise one
  another.* Present encoding: **attribute misconduct to keys and to vouching
  patrons, never to archives.** Consistent
  with attribution everywhere else in the design, the patron's countersignature
  is what is on the line.

### 9.1 Presence-anchored key rotation

**Physical presence is the half of a rotation a key thief cannot steal**, which is
why every rotation carries it (§9.0.1). Run §7.3 in reverse:

1. A user rotating a key meets, in person, someone they have met before.
2. **That counterparty recognises them** — from memory, as one acquaintance
   recognises another. A stored photo record can support the judgement, but the
   judgement is the person's.
3. On recognition, the counterparty co-signs the **key rotation** binding the old
   identity to a new keypair, alongside the old key's own signature.
4. Further such attestations, from counterparties the observer independently
   trusts, make the rotation more credible, with no global authority adjudicating
   and no consensus required.

**The recognition is a human act, and that is the point.** Recording it as
`basis: personal_knowledge` (§8.1) is the ordinary case rather than the degraded
one: a template match is a machine agreeing that two images resemble each other,
where recognition is somebody who knows you saying so.

**An in-flight rotation takes no second slot** [author, 2026-11-07]. The new
key is adopted into **the address the old one holds**, so a patron whose ten
subordinate slots are all occupied (§3.1, §3.2) can still rotate one of them:
the ten are members, and a rotation does not add a member. A patron that
looked for a free index instead would refuse every rotation at a full subnet,
which is the case this rule exists to answer.

**The departure follows the adoption and does not precede it.** The old key
leaves the subnet that rotated once the new key is adopted into its place, so
the person is never briefly outside the subnet they are rotating inside —
and the record of the leaving is the old key's own act in its own archive
(§6.2), which is where a reader of that key's history finds what became of it.

**Two keys at one address is only safe while nothing has transmitted.** The
new position does not propagate before the rotation concludes: *"so long as
the address doesn't transmit anywhere before it concludes, it should not cause
any conflict"* [author]. What makes a repeated address a conflict is a holder
elsewhere resolving it to two parties, and a position nobody has been told is
held by nobody but the patron and the subject.

**And the new key's archive is its own, started empty** [author, 2026-11-07]:
*"just start a new archive for the new identity … The old archive should show
the old ID leaving the subnet that rotated, but should otherwise remain
unchanged."*  So the inheritance a rotation carries is what the patron's
adoption says about the new key, not a history copied under it: from the
subject's own standpoint it is a new identity that happened to arrive already
holding the roles and state the old one had in that subnet.

**Mechanically, the counterparty is its own querier** [2026-09-02]
(`wire-format.md` §4.1): the subject stands in front of
the party answering, so that party's client generates the verification query
and answers it — §7.3 run in reverse needs no third role. The meeting opens as
a ceremony (§7.5.2 calls a post-loss rotation exactly that), whose countersigned
pre-commitment binds the query; the subject's new key countersigns for the
anti-oracle rule (§7.4.2), and continuity rests on the response's prior-key
binding and the old key's proof, never on the consent. And because a rotation
verifier is by definition a prior counterparty recognising the subject, its
`selection_basis` is *met* — the encoding fixes it (`wire-format.md` §4.1).

**Retention does not gate rotation.** The presence *record* is permanent; only the
photograph expires. A counterparty who personally knows the subject still holds
signed proof of the original meeting, and recognises them without needing a stored
image at all.

**The residual is weak-tie-only participants.** A user whose network presence is
entirely conference contacts in distant cities, with no close friends on the
network, has nobody who would recognise them and nobody within reach to meet, so
they have no rotation path once captures expire, and their verifiers depended on the
stored comparison in the first place. This is the population §9.3 flags.

### 9.2 Supporting mechanisms

**Behavioural anomaly weighting.** A burst is anomalous relative to the
account's own history regardless of accumulated standing. A fiftyfold jump in
transaction rate is computable locally by any observer from data it already
holds, no protocol change, no shared state.

- *Limitation: no baseline for strangers.* Under pull-not-push an observer may
  have no history at all for a subject it is evaluating for the first time, and
  therefore nothing to call anomalous. **That is the correct answer rather than a
  gap**: per-observer trust (§16.1) says an observer who holds no history extends
  no credit. A shortcut around it would be a shortcut around the model.

**No patron publishes activity summaries for a subordinate.** A portable
behavioural figure asserted by one party and consumed by strangers **is a
reputation signal**, which §1 refuses and §16.1 replaces with per-observer
evaluation — the reader cannot verify a count and would be trusting the patron
transitively, the shape the design declines everywhere else. It would buy little
besides: the patron already vouches by countersigning, and **the honest answer to
"I have no history with this person" is that you extend no credit**, not that
someone else's number stands in for the history you lack.

**When a participant under another party's authority authorises an action that
materially changes an authority binding, or establishes a cross-tree infrastructure
relationship, its client makes that action visible to the party currently vouching
for it.** **The notification is observational only**: it must
neither gate nor delay the action.

That criterion, not a list of transaction names, is what determines whether a future
operation notifies. Present encoding: adoption, departure and peering all broadcast,
and a compliant client tells the patron.

**There is no veto, and no delay before an action takes effect.** A challenge
window during which a patron could block fails §1.1's test: **a patron shares no
state with a subordinate's client.**
Nothing stops that client forming a transaction, signing it, replicating it, or
acting on it, and nothing makes it wait. An adoption is signed by node and patron;
a peering by two users. A third party asserting a veto over either has no
mechanism to exercise it.

**What a patron actually holds is refusal and repudiation**, both of which are
real:

- **Refuse resource access.** The patron's node evaluates who may reach the
  resources it hosts (§11), so an unwanted sub-subordinate simply never gets in.
  This is genuine enforcement because the node and the requester share the state
  the decision turns on.
- **Disavow the subordinate** (§6.2.2). Public, costly to the issuer, and the
  network's only negative attestation.

**Rejection produces a fork rather than a block.** A patron who refuses to
recognise a subordinate's adoption does not undo it: the sub-subordinate exists in
both readings, still attached in the subordinate's own record and root of a new
one-node subnet in the patron's. That is §3.1.1's membership plurality reached
through a different door, and it needs no machinery.

**A single keypair per identity is sufficient**, and the reason is not that
anything can be blocked:

- **A thief's natural move destroys most of what they stole.** Relocating the
  identity under a patron they control costs the new patron's acceptance and leaves
  only what is verifiable from a one-sided history as their starting point. The
  attack is self-punishing.
- **Detection is the defence, and response follows detection.** Notification makes
  a compromise visible; disavowal and resource revocation are what happens next.
  A second credential would add a key to steal without adding a power anyone can
  exercise.
- **Departure is not blockable and does not need to be**, for the same reason —
  §6.2's standing rule: an authority relationship is formed bilaterally and ended
  unilaterally, so its holder gets no gate over the act that ends it.

What remains is a thief cashing out **in place**, which notification and
behavioural anomaly weighting surface rather than prevent, with presence-based
rotation (§9.1) as the backstop and disavowal as the response.

**Social revocation is each voucher disavowing for itself** [author,
2026-10-16]. The shape is native to the hierarchy — the parties who vouched can
un-vouch — and it needs no object of its own, because §6.2.2's disavowal
already is one and **the disavowal remains the network's only negative
attestation**. A patron disavows; a member of the down-line that wants to say
the same thing signs its own; and a reader counts what reached it. **Nothing is
co-signed**, so no threshold has to be collected and nothing waits on a quorum
that may never arrive — the same reason issuer role 3 carries one signature
(§12.7.2), and the reason this needs nothing specified alongside the rotation
format. **It remains repudiation and not prevention**: the vouchers withdraw
their support, the repudiated identity's own client is unaffected, and a
disavowal reaches no act of departure, by the exemption above.

### 9.3 Scope boundary: weak-tie-only participants

Rotation requires the user to reach a prior counterparty **in person** (§9.0.1).
That works for someone embedded in a local group and fails for someone whose
meetings were all at conferences in other cities. Such users have real standing and
nobody within reach who would recognise them, and once photographs expire they also
lose template-based verification (§9.1).

**This is intended behaviour, not a gap.** The design is not a universal network
architecture; it deliberately favours in-person, long-running relationships, and
degraded service for participants who have none is the thesis working as
specified rather than a defect to engineer around.

A patron's disavowal (§9.2) partly covers the case anyway, since a patron
is a relationship the user can probably reach, though that places weight on the
patron relationship being geographically local, an assumption the topology makes
nowhere else.

### 9.4 Rotation and history portability

A rotated identity must carry its archive forward, and the archive is signed under
the old key (§16.7).

*When a participant replaces the credential under which earlier parties
authenticated its history, the replacement evidence must cryptographically
connect predecessor to successor strongly enough that those earlier attestations
remain verifiable under the successor claim — without letting a thief perform the
same connection.* Present encoding: rotation records chain old key to new.

## 10. The archive

**Every transaction advances its signers' archives.** Adoption, departure,
disavowal, peering, series reissue and presence alike. The archive is what makes a history
presentable to a party who was not there, and what stops that history being edited
after the fact.

**The criterion is not the list.** An act earns transaction-hood, and with it
the archive — by durably changing who stands where in the topology, or by
constituting portable evidence that two people met; what fails that test stays a
standalone signed object however thoroughly it is signed.

**That list is exhaustive, and the exclusions matter.** A resource
registration (§11.5) and an abuse report (§11.6) are signed, but neither advances an
archive: the first is **current state a host replaces**, the second is a private
complaint held by one owner. **An archive is topology and presence.** Anything that
travelled with it would be presented to every future patron along with the history
it was carried by, which is the wrong audience for what a person runs and the wrong
duration for what they used to run.

It is introduced here rather than under proof of presence because it is not a
presence mechanism: presence records are the largest thing it carries, not its
subject.

### 10.0 The kinds of history, and what each is for

**Five mechanisms are routinely spoken of as though they were one.** They differ in
what they establish, who governs them, and whether they are evidence at all.

| Kind | What it is | What it establishes | Governance and retention |
|---|---|---|---|
| **Transaction archive** | Each signer's own hash chain over the topology and presence transactions it signed | The history presented at an adoption. **Continuity is proven by the chain** | The node's own. Prunable at a checkpoint, floored at the 730-day window (§10.1) |
| **PoP records** | The signed artifact of a face-to-face ceremony (§8.1) | That two people met, and the **witnesses and verifiers available for a later ceremony with anyone**. Potent under any sequence and in any subtree | **Not patron-countersigned** (§6.4). A PoP **is** a transaction and enters the archive like any other, but the chain does not govern its *use*: identifying validators for a later ceremony does not depend on the archive's continuity, and a counterparty is **handed a bundle rather than walking the archive** (§8.1.2). They survive pruning of the chain that carried them |
| **Sequence number** (`counter`) | Freshness for asynchronously updated routing information (`wire-format.md` §2.3) | Which of two locators for one node is current | **Not history, and not an enforcement mechanism.** Neither the archive nor its chain |
| **Seqno series** | A grouping of sequence numbers, generally though not necessarily bound to one subnet or to a run of subnet memberships | That one user has several routing-table entries locating them in different subnets. The series follows the subnet, and address updates use the counter in that same series | Not history. Advanced only by a reissue |
| **Series reissue** (type 7) | Branching a new series off an existing one, patron-countersigned (`wire-format.md` §4.6) | That activity is partitionable by subnet — and, by election, a **checkpoint** for retention and archive look-back | Advances the archive, like any topology transaction |

**The first two answer questions about a person; the middle two answer questions
about an address.** Conflating them is the standing hazard here, and the sequence
number is the one most often mistaken for the chain: it corrects routing state and
enforces nothing.

**The correlation between a series and an archive segment is a design decision, not
a consequence.** A series is routing and an archive is evidence; nothing makes a
reissue a checkpoint except that this design elects it, for simplicity and ease of
administration. Saying so matters because the two can be separated later without
disturbing either mechanism, and because a patron countersigns the reissue, so any
rule that made presence evidence *depend* on that signature would put a patron
astride evidence of events it did not observe, which §6.4 forbids. **A checkpoint
bounds what the chain must retain; it does not reach the PoP records themselves.**

### 10.1 History completeness, the self-chained archive

**History portability is the point, and an explicit commitment rather than an
accident.** Transactions are self-signed and countersigned, so **a node's history
remains independently verifiable after it moves** — leaving costs proximity, not
evidence. That is the difference between an exit right and a real one.

**What makes a portable archive worth carrying** is §16.1's intersection rule: an
evaluator weighs the records naming identities it already knows of, and nothing
else. **The chaining below makes a presented history complete and tamper-evident;
it does not make it interesting.** A complete archive of meetings with strangers
tells an evaluator nothing, which is why fabricating one gains nothing.

**Why the archive must be tamper-evident, and which presentation it defends.**
Two presentations exist and they are different animals [author, 2026-09-01]. A
**ceremony bundle** is deliberately curated: the subject names which prior
counterparties it chooses, as introductions carrying no record at all, no
chaining, no completeness, and what defends the selector there is
recognition, not the chain (§8.1.2, `wire-format.md` §5.4).
An **archive presentation for standing** — the history a prospective patron
walks at adoption (§16.7) — is the opposite claim: *this range is unbroken*,
and that claim is exactly what the chain makes checkable. Trimming a standing
presentation trims apparent standing in the same stroke, which is what keeps
the freedom to curate from being a freedom to launder.

**The archive is therefore a hash chain.**

Each transaction incorporates **a hash of the subject's previous transaction**,
used as the nonce in a challenge the counterparty signs. **This applies to every
transaction type.** Adoption, departure, disavowal, peering and presence all
advance their signers' archives, and each signer carries their own, so a
two-signer transaction carries a back-pointer set for each. A signer normally
supplies one back-pointer; supplying more is a **merge** (§10.3). Sequence position
therefore becomes as trustworthy as the record itself. A record may be entirely
fabricated, but **its position in the sequence cannot be altered after the fact**,
because altering it would require forging the next record's back-pointer, which
its counterparty already signed.

Consequences:

- **Any presented sequence is provably unbroken across the range shown**, even
  though the archive is built and held by the subject. That range is rooted at
  identity genesis, or at a checkpoint attesting that history existed before it
  (§10.2).
- **Excision is impossible.** Only truncation remains, and it cuts at the ends: an
  earlier head drops what is recent, a checkpoint drops what is early. Nothing
  removes a record from the middle and keeps its neighbours.
- **Activity gaps are visible.** You cannot maintain the appearance of a
  long-active user while stripping incriminating records and keeping their
  contemporaries — **a checkpoint takes everything before it or nothing**, so it
  cannot be aimed at a record.

**Why this largely dissolves the attack.** Truncation is **self-defeating**,
because history is precisely what confers standing. Trimming to lower the
threshold trims apparent standing in exact proportion, and trimming all the way is
economically identical to **starting a fresh identity.** An operation already
permitted, already costing everything, and requiring no attack.

**The guarantee is per-evaluation.** Within any one subnet's view of a subject,
truncation is the only available edit, at either end. Presenting different views to
different subnets is **not** an edit to a history. It is two histories, which
§13.7 explicitly permits: *the archive exists to inform new subnets on joining,
not to hold users accountable across subnets.* Cross-subnet accountability is
disclaimed by design and is not a property this chain is protecting.

**Deliberate multi-device forking is not an attack on this.** The "gain" of carrying
pre-fork standing into two subnets is the archive doing its job, and a reviewing
patron already ignores transactions with counterparties it cannot reach. **The
multi-device problem is *accidental* forking** (§23.3).

**A series reissue is also an archive checkpoint, and this is what makes pruning
possible at all.** Because every record commits to its predecessor, verification walks
backward: without a second root a subject can withhold what they did lately and cannot
drop their early life. A reissue countersigned by your patron (`wire-format.md` §4.6)
supplies that root, asserting that history existed across the boundary without carrying
what it contained, so **the chain before it need not be retained or presented** — the
blocks and the dates survive and the details go.

**That the checkpoint is patron-countersigned, and so refusable, is deliberate**
[author, 2026-09-18]. A pruned but continuous history has dropped the hashchain that
would otherwise prove it whole, so what vouches for it across the gap is the social
anchor the reissue carries: a patron, queryable out of band, asserting the history
existed. An owner-only rollup that let a subject checkpoint without that
countersignature would let one keep several self-anchored *sets of books*, branching
and pruning at no social cost, which is exactly the friction the archive exists to
impose. Parallel histories are permitted, but each must anchor to real relationships;
a subject whose patron will not reissue prunes by presenting into a new context with
no history at all (§13.7), never by minting its own rollback point. The cost of a
refusing patron here is one instance of the general §18.5 cost, and is accepted on
the same terms.

**What is released is the chain, not the evidence.** Presence records are a separate
kind of history (§10.0): a PoP is a transaction and sits in the archive, but its use —
identifying validators for a later ceremony, and standing as evidence that two people
met — does not depend on the chain's continuity. Pruning the chain therefore does not
license discarding presence records or sealed captures, and
`light-client-requirements.md` §2 requires they be kept — **the record's own
ceremony id among them**, since that and the identity root are what derive a
capture key (§7.5.2.6).

**Except inside the 730-day window, where they are still required.** What a
subject holds inside the window is its own rotation substrate (§9), and the
evidence behind every counterparty it would name to a verifier-seeking
counterparty (`wire-format.md` §5.4). **Pruning is therefore permitted only
beyond the window**, which costs nothing anyone wants: the storage saving
and the elision of early history concern records whose counterparties have
long had fresher locators than any record carries.

**One chain per key, spanning every binding.** A subject's transactions in every
patron relationship advance the same archive — each signer carries one chain, and
`wire-format.md` §7.9 addresses it by the subject's keyhash, with no binding to
select. What partitions
it by subnet is the seqno series (§10.0): one series per patron relationship
(`wire-format.md` §2.3), opened by the adoption and continued by reissue, and a
reissue is the checkpoint a presentation may root at. No reader is given a way to
enumerate a subject's archive uninvited in any case. Where a
presented history names counterparties a reader cannot reach, a reviewing patron
**ignores them** (§16.7): an unfamiliar counterparty is an opaque entry rather than
an intelligible one, contributing length and nothing else.

**Forking identities is expected and fine.** The archive exists to inform a new
subnet on joining, not to hold users accountable across subnets. Key rotation is
potent only within the subnet where it occurs (§13.6); viewed from anywhere else
a rotation simply creates a new user with a new history.

### 10.2 The archive is a second factor

Nobody designed this; it falls out of the chain.

**A thief holding the key but not the archive cannot exploit accumulated
reputation.** They can act in subnets where that key is current: resource access,
subnet-scoped transactions, but they can join *new* subnets only as a completely
fresh user with no history. And doing so carries risk: if any of the genuine
user's history later becomes visible in that subnet, the impostor is unmasked by
the mismatch.

**Key alone is not identity portability. Key plus archive is.** This narrows the
compromise problem of §12.4, but **only for key-only compromise, which is the
weaker premise.** An adversary holding the device holds both, so the property is
defeated by exactly the case it might have been expected to help with: a stolen
phone yields keys, archive, and often the photo store, and the thief can carry the
victim's history anywhere.

**Nothing here separates the two factors.** They live on one device by
construction. A genuinely separate authorisation factor for high-value operations —
non-exportable, held elsewhere — is what would change that adversary's position; it
is undesigned, and would cost ordinary usability, so it is a trade rather than an
oversight.

**The cost:** archive loss is history loss. Presence-anchored key rotation (§9.1)
restores the *key*, not the archive, so a user who loses their device and rotates
their key returns with standing intact in their existing subnets and **nothing
portable to a new one**. This makes §13.7.1's backup requirements
load-bearing.

**And no protocol path restores the archive** [author, 2026-10-16]. A rotation
returns the key, and any mechanism that returned the history with it would hand
an attacker who completes the same rotation the same history — the archive being
the second factor this section exists to describe. So the archive is restored
from the user's own backup or not at all, and a client says plainly that
a rotation restores **standing, not history**
(`light-client-requirements.md` §6, PRD-09). **The backup opens under the
identity's own key** (§13.7.1) [author, 2026-10-24], which is consistent
with this: a rotation mints a new key and never returns the old seed, so the
blob a peer or a desktop holds stays shut to whoever rotated, and open to
the holder who carried the seed to a new device. The factor the archive adds
is against a key *rotated* without the seed, not against a seed stolen —
§12.4's device-theft case, which this section already concedes.

### 10.3 Merges. The archive is a DAG, not a chain

**Branches can be merged, and merging strengthens completeness.** A transaction
following a fork carries back-pointers to **both** branch heads. That commits to
both: omitting a branch afterwards leaves the merge's back-pointer unsatisfied and
is therefore detectable. Excision within a branch was already impossible; the
merge closes off dropping a whole branch as well.

The structure is properly a **Merkle DAG**, git-shaped, and for the same reason
git is: concurrent authors, no coordination available, reconcile afterwards rather
than prevent divergence.

**What is lost is cross-branch ordering, and it costs nothing.** The archive was
built to prove **no intermediate records are missing**, not to order events. Nothing in
this design consumes a total order, within or across identities. Completeness arguments need reachability;
impossible-travel detection needs comparable timestamps (§7.7); neither needs a
sequence.

**No merge transaction type is required.** The next ordinary transaction carries
two back-pointers instead of one, so the back-pointer field becomes a **list per
signer.** Length one in the common case, longer at a merge.

**The incentive aligns without enforcement.** Merging makes a history more
complete, and completeness is what confers standing, so users want to merge. There
is nothing to compel.

**Asymmetry against a key thief.** If a thief holds one device's branch
and the legitimate user merges theirs, the legitimate history is strictly more
complete, and the thief cannot merge without a branch they do not have. This
sharpens the second-factor property of §10.2 rather than weakening it.

---

## 11. Resources

**A resource is a package running on an infra node, exposing a set of roles, and
accepting that node's credential to access them.** It is the boundary layer
between this network and everything else.

This is the first job the hierarchy has taken on beyond trust evaluation, and it
is what the network is *for* once naming and authentication work: §1 frames the
product as letting people **coordinate** with their social graph rather than
merely communicate with it (V6), and resources are how coordination happens.

**The infra node is the front door; the resource sits behind it.** An
authenticating gateway, a conventional shape — a reverse proxy where the node
carries the resource's traffic, a broker handing off a credential where it does
not (`resource-requirements.md` §3), which is a good sign: the novelty stays
confined to *how the gateway decides*, which is where it belongs.

**The resource never reads network state.** The node evaluates access and presents
the result as a credential; the resource sees an authenticated principal holding
roles, exactly as a SaaS product sees a user arriving through a corporate gateway.
**A compromised resource therefore leaks its own data, not the owner's archive.**

Three categories, one mechanism:

| Category | Example |
|---|---|
| **Local application** | Team datastore or tracker, using the node's own storage and compute |
| **Gateway** | Homeserver bridging to another distributed system, see §11.7 |
| **External service** | Commercial SaaS. **The vendor need not join the network**, or know it exists |

Implementation requirements — package format, hosting, supply chain, the
role-binding interface — are in `infra-client-requirements.md`. Conformance
requirements for a resource are in `resource-requirements.md`.

### 11.0 What the boundary is, and what it is not

Four properties of the resource boundary that the rest of this chapter assumes.

#### 11.0.1 Wider reach is federation, not wider scope

**A resource is neighbourhood-scale; a resource application can be any scale.** A
**resource application** is the wider system a resource is one instance of — the
network hosts the instance and knows nothing of the system. §11.2 bounds a resource
to its owner's trust horizon, and that is not a ceiling on what can be built: a
subnet-wide or cross-subnet service is **many local instances**, each hosted by a
patron, each administering its own team, with the resource application handling
instance-to-instance connection in its own architecture.

**The network never expresses wide-scale access control because it never sees a
wide-scale audience.**

Three properties follow, none of which was designed for:

- **Every user's access is administered by someone they have a real relationship
  with.** No distant operator decides whether you may use the subnet-wide service;
  your patron does. §1's freedom argument appears here as an **architectural
  property** rather than a claim — local accountable intermediaries are structurally
  required, not merely hoped for.
- **The gate holds at every hop.** A wider system cannot reach past a patron to
  that patron's members, and a patron may deny access the wider system would
  grant.
- **It is the same shape as a gateway** (§11.7) at a different scale. One
  mechanism, not two.

**The cost: every patron becomes an operator.** Holding a connection to the wider
system, hosting an instance, administering access, carrying availability. That
lands on exactly the people §3.3 already asks to run infrastructure, and whether
they will do it is **assumption A21** (§20.2).

#### 11.0.2 Principals are identified pairwise

**An identifier disclosed to a relying party must be derived so that identifiers
for the same subject at different parties cannot be correlated, while remaining
stable at each.** Present encoding: a resource sees a per-user identifier derived
from its own identity and the subject's, never the subject's keyhash.

```
principal_id = SHA-256("rhtn/1:pairwise" || resource_keyhash || user_keyhash)
```

**Per-user functionality is unaffected.** The identifier is deterministic and
stable, which is the property ownership, history and preferences depend on — the
same property a raw keyhash would have provided, which matters, because most applications distinguish users who hold
identical roles.

**Two *independent* vendors cannot compare notes.** Different resources derive
different identifiers for the same person, so an external service learns an
identifier meaningful only to itself.

**One vendor running several resources still can**, using ordinary account, device
and network data it holds anyway, the identifier scheme is not what stands between
them (C15). Pairwise derivation addresses cross-*operator* linkage, not
cross-*service* linkage within one operator.

**That is accepted rather than unaddressed** (§19.7 item 11). Resources differ in
what anonymity they offer, and which ones a subnet admits is part of how it sets its
security posture; a user may decline a service their organisation accepts. Handing out the network keyhash instead would let any
two services discover they share a user, which is **P3's cross-context linkage
arriving through a door the network opened** rather than one it merely failed to
close.

**A hosted operator loses nothing.** They know the resource identity and their own
org's keyhashes, so they can compute the mapping and invert it whenever they want
— one hash per member. The scheme withholds nothing from a party who already knows
you; it withholds the network identity from parties who do not.

**Sealed package storage.** An operator may install a hosted package with its
host-kept storage (block, log and held envelopes) sealed under filesystem
encryption keyed from the operator's identity seed and supplied only over an
authenticated attach session (`infra-client-requirements.md` §9.4,
`wire-format.md` §8.2). A disk image or backup of the host then holds only
ciphertext and cannot be replayed at another endpoint; after a machine restart
or restore, the sealed package stays closed until a signing client of the
operator attaches to supply the key. A paired desktop holds no seed and
therefore reopens no sealed package (§23.3).

**Keyed on the resource, so moving a resource between hosts changes nothing.**
Identifiers survive a package migrating from local hosting to a broker or back.
Keying on the hosting model instead would have made every user look new on the day
a resource moved.

**Per resource, not per owner.** An owner running three services gets three
identifier spaces, and may correlate across their own by computing the mapping. The
finer grain is the default because the coarser one cannot be recovered from it.

#### 11.0.3 A resource asserts nothing into the trust graph

**A resource can report to its host, and can message nodes peer-to-peer where
configured to. That is all.** It cannot emit anything the trust metric
consumes, no completion, no attestation, no reputation signal.

**The reason is that the alternative is unbounded.** Letting resources assert into
the trust graph would require **global message types for arbitrary service needs**,
so the protocol would have to grow a definition for every semantic any application
ever wanted. A fixed protocol cannot absorb an open-ended ecosystem's vocabulary.

**It is also the line §11.3 already draws.** *Bears its own costs → node; borrows
authority → resource.* A resource emitting trust signals would be **borrowing
authority in order to create trust**, which is the combination excluded everywhere
else in this design.

**Peer-to-peer messaging needs nothing new.** §14.2 already treats a resource as a
possible payload endpoint, and `CatalogEntry` (§11.5) exists to make one
addressable so it can initiate contact. Such traffic is payload: opaque to the
network, carrying no protocol meaning.

**Consequence: the request path carries no trust**, so how a request is framed is a
plumbing decision rather than a design one (§11.7).

#### 11.0.4 Credentials do not cross the boundary twice

**The node-resource interface is an impenetrable trust boundary, and credentials
never cross it twice.** A credential is **audience-bound.** It names one
resource, and any other MUST reject it. **A resource never passes a user's
credential to another resource.**

Resource-to-resource trust is **configured, not delegated**: if one resource needs
another, that is a relationship between them, carrying the first resource's own
authority rather than a borrowed user's. This removes the confused-deputy problem
by construction, a resource cannot be induced to wield a user's authority
elsewhere, because it never holds any.

**What this forecloses is accepted:** a user cannot authorise one resource to act
on their behalf at another. Such composition is **operator-configured**, so it
happens at organisational rather than individual scale — natural for team tools
(*"our tracker may post to our chat"*), and simply unavailable for user-scoped
delegation. The alternative is delegation with guards, which is what OAuth is, and
most of OAuth's complexity and vulnerability history is the cost of getting those
guards right.

### 11.1 Why this is where enforcement works

§1.1 establishes that the protocol can only compel where shared state exists, and
almost everywhere it does not — hence visibility in place of enforcement. **A
resource is the exception.** The owner and a requester inside the owner's subtree
share topology state, and the owner is *running the service*. So access control
here is genuinely enforceable rather than merely observable: a resource can simply
decline.

This is a proper application of §1.1's diagnostic, not another workaround.

### 11.2 Structural properties

**A participant may hold access only while it remains within the region the
owner's policy can evaluate.** That gate sits behind every scope and grant, and
**nothing reaches outside it**. Present encoding: membership in the owner's trust
horizon, which is the region a node holds topology for (§15.1). Consequences:

- **Departure revokes everything the node controls, uniformly.** No category of
  access survives leaving, but see the establishment/continuation distinction
  below, which bounds what "everything" means.
- **No access accumulates.** A grant to a named individual cannot outlive their
  membership, which is what would otherwise happen: positional access lapsing
  while named access persisted, backwards from what anyone expects.
- **It is enforceable**, evaluated from topology the node already holds.
- **Resources are neighbourhood-scale by construction.** At most the owner's
  two-edge neighbourhood, consistent with §11.4's vocabulary topping out at `dunbar`.

#### 11.2.1 Membership is necessary, not sufficient, above the patron

**A new subordinate reaches its patron's resources on adoption. It reaches
resources higher in the tree only once the grandpatron countersigns.** The countersignature is carried as a `SubtreeAck` (`wire-format.md` §7.5).

Adoption puts a node inside its grandpatron's trust horizon, so the §11.2 gate opens
automatically, and a patron can therefore admit arbitrary strangers to their own
superior's resources without that superior agreeing. **The countersignature is the
grandpatron's own decision about who they let in**, and it is enforceable for the
ordinary reason: the grandpatron's node evaluates access to the resources it hosts,
and shares with the requester exactly the state that decision turns on.

**The decision is a policy, not a prompt.** The grandpatron's node
issues the acknowledgement automatically under a rule its operator set in advance;
the deliberate human act in this sequence was the *patron's* adoption, and
membership propagates within the horizon as a consequence of it. Nobody is
interrupted per arrival, and an operator wanting to acknowledge nobody, or only
certain positions, writes that once.

**It does not gate the adoption.** The adoption is complete and valid with the node
and patron signatures (`wire-format.md` §4.1); it is signed and propagated whether
or not the grandpatron acknowledges it. What waits is access to *their* resources,
and nothing else. So a grandpatron whose node is offline, or whose standing policy
does not reach this position, delays a convenience rather than blocking a
membership.

##### 11.2.1.1 One signature, several acceptors

**Nodes that already trust the grandpatron may accept that `SubtreeAck` instead of
evaluating the new node themselves.** Which nodes is settled by how far the
acknowledgement travels: it is forwarded as far as the acknowledged node's own
adoption (`wire-format.md` §7.5 and `wire-format.md` §10.1.1), so the acceptors
are the nodes within
that reach, in practice the patron's siblings, who hold the new node in their
horizon but have no relationship with it. A node further away, the
grandpatron's sibling or the great-grandpatron, never holds the acknowledgement
and evaluates the new node for itself [author, 2026-09-23].

**The default on receiving one is to allocate roles as to any subordinate in the
same network position.** The new node is treated as its position implies —
nothing special, nothing withheld, so an acknowledged node gets what a node at
that place in the tree gets.

**Two limits on that default, and both matter.**

**It reaches positional grants only.** A resource whose roles are bound to named
individuals (§11.4) is untouched: those were decisions about particular people, and
a node arriving in a position was never one of them. So the default admits a new
member to the team datastore and not to whatever three people were explicitly
listed for.

**It is a default, not an obligation.** The grandpatron cannot bind a sibling's
policy any more than anyone binds anyone's here (§1.1). What the countersignature
offers is **a party they already evaluate, vouching for a party they do not**,
which is cheaper than each forming an independent view of a stranger and is the
same substitution the trust model rests on throughout. An operator wanting a
stricter rule sets one.

##### 11.2.1.2 What it attests, and what it does not

The grandpatron is **not** vouching for identity, the patron's signature on the
adoption does that, backed by whatever presence evidence it carries. The
countersignature says only: *I acknowledge this node as a member of my subtree and
will treat it as one.*

That distinction matters when a grandpatron later disavows the patron. The
countersignature was about the subtree, so it lapses with the relationship it
described, exactly as any positional grant does.

**Membership gates session establishment. Continuation is the resource's
business.**

Where the node hosts the package, it terminates the session and revocation is
immediate. Where the resource is an external service, the node authenticates and
steps out, so access persists on that service's terms, **which is what choosing
that service means.** A team signed up to a third-party product gets that product,
including its session behaviour. The network's job is the bridge: administering who
may reach it, by the teaming logic defined here.

**The reference infra client drops hosted sessions when a principal's roles
change**, so the access ends rather than persisting to the next reconnection
(see `infra-client-requirements.md`). Local behaviour rather than a protocol rule
— the network cannot reach into an operator's node, but it is what makes the
membership gate mean what §11.2 says it means, for the resources where anything
here can.

An operator needing prompt revocation should therefore prefer hosted packages. The
infra client shows which a resource is, since that follows from where it runs.

#### 11.2.2 When an owner moves

**The general rule: there is no grant object for a move to invalidate.** Access
is **a row the node re-derives**, never a durable grant recorded at the moment of
authorisation (`resource-requirements.md` §7.1). A change of the owner's position
changes what the predicates match, so the rows change with it, and the next request
is answered from whatever the row says then. **The request itself is still a lookup**
(§11.4): re-derivation happens when the topology changes, not while a caller waits.
Nothing propagates, nothing is revoked, and no reconciliation runs.

**Three consequences, all of them absences:**

- **Access changes without anyone acting.** A node joining the subtree gains access;
  one departing loses it; one crossing a tenure boundary gains it silently. None of
  it produces an event anyone sees.
- **No stale-grant accumulation.** Individual grants are not exceptions to positional
  access. A departed node cannot hold named roles while its predicate access lapses.
- **In-flight state follows what the network can reach.** For a hosted package the
  node terminates the session, so access ends at once. For a brokered external
  service, membership gates *establishment* only — an existing session continues on
  that service's terms, which is what choosing that service means. §1.1 is why: the
  network can stop new establishment and cannot reach into a session running
  elsewhere.

**Permissions follow the owner's new position**, since predicates are relative to
the owner (§11.4):

| Who | Effect |
|---|---|
| **The old upline and lateral org.** Former patron and its generation, former siblings, and their subordinates | **Lose access.** They are no longer within the owner's trust horizon |
| **The owner's down-line** | **Unaffected.** Subordinates travel with the owner |
| **The new upline and lateral org** | **Gain access**, wherever a predicate matches |

**The third row follows from the operator's own policy.** Accepting a new patron
is a deliberate act, and an upline gains access only where the operator wrote a
predicate that reaches upward. **An operator who does not want their upline seeing
their resources simply does not write upline predicates** — `down(n)` and explicit
lists never match an upline, wherever the owner moves. The client should confirm
the consequence at the point of a move, as a reminder rather than a warning.

**Hosting is the larger consequence.** A light-client owner's resource runs on its
serving infra node (below), so a move that changes the serving node **means the
resource must migrate or become unreachable.** Package, state and data. An infra
owner hosts its own resources and takes them along.

That is a real asymmetry, and an argument for a resource owner to run
infrastructure rather than rely on a patron's.

**Ownership and hosting are separable.** A light client cannot host a service, so
its resource runs on its **serving infra node.** Whose operator may decline to
host it and sees its traffic regardless. Where a resource *executes* is a
deployment fact, not a property of ownership.

- **A resource has an identity but is not a node.** It needs a keypair to sign, but
  **must not consume its owner's f=10 subordinate slots.** The same rule already
  written for agent grants, now general.
- **Addressed relative to its owner**: the owner's locator plus a resource
  identifier. Resources therefore never enter the anchor table (§12.2) and do not
  affect its sizing.
- **A resource can never accumulate social trust directly**, because it cannot
  attend a presence ceremony (§7). Its standing is borrowed from its owner,
  permanently. The agent design had to *assert* this property; here it is
  structural.
- **Permission follows position, so departure revokes access automatically.**
  Elegant, and a hazard: a node that departs or is disavowed silently loses access
  to team resources. **The reference client must warn before a departure that would
  cut the user off from resources they use.**
- **Currency**: a resource's key currency derives from its owner's attestation
  (§12.6.5); it has no independent claim.

### 11.3 This resolves the agent question

Delegated and autonomous agents need no separate treatment. The resource object
supplies one structural line:

> **If it borrows authority, it is a resource. If it bears its own costs, it is a
> node.**

A delegated agent is **a resource with permission to act with respect to users and
other resources.** Owned by a principal, scoped to a region, acting on borrowed
permission, unable to accumulate standing of its own. That is precisely what
"borrows scarcity from a principal" was reaching for, now expressed as a thing the
network has rather than an exception to what it has.

An autonomous participant that pays for its own infrastructure and attends
ceremonies is a node like anyone else, with no special case required.

### 11.4 Permission scopes

**Access is expressed as a region relative to the owner.** A requester's
eligibility is then computable locally from topology the evaluator already holds.

**The horizon bounds the vocabulary, and does so naturally.** A node can only
compute its position relative to an owner within its horizon (§15.1). Beyond that,
relative position is unknown, so **permission does not extend past the horizon at
all, scope or grant alike**: §11.2's gate sits behind both, and a party outside
the region the owner's policy can evaluate holds no access whatever named it.
This is a consequence of the architecture rather than a rule added to it.

```
Scope =
    self                  ; the owner alone
  | down(n)               ; owner's subordinates to depth n
  | up(n)                 ; owner's patron chain to height n
  | siblings              ; the owner's siblings
  | dunbar                ; the owner's whole trust horizon (§15.1). A primitive,
                          ;   NOT a subtree — no subtree has this shape
  | list([keyhash])       ; named members, inside the trust horizon like every
                          ;   other scope (§11.2)
```

`dunbar` is called out because it is expected to be the common case: a team
resource available to the team (§1, V1).

**No scope reaches outside the owner's trust horizon**, `list` included. It escapes
the *positional* predicates, not the membership gate — the owner's node cannot
evaluate a requester whose topology it does not hold, so a named grant to a
stranger would be unenforceable rather than permissive (§11.2).

**Actions are resource-defined, with two reserved.** The protocol does not
enumerate what a resource can do. That is the application's business (`resource-requirements.md` §1). Two
are reserved because the catalog needs them:

- `discover` — the resource appears in the requester's catalog view
- `connect` — the requester may open a session with it

**Neither is ever forwarded to the resource.** Both are consumed by
the owner's node when it evaluates its role table, and a resource's role set carries
**application actions only**.

**They cannot be acted on downstream, which is why.** `discover` is evaluated when
composing a catalog answer, before any request exists — a resource is never present
for that decision. And **a request arriving at the resource is what a `connect` grant
looks like**; restating it in the role set would tell the resource something the
delivery already told it.

Everything beyond those is opaque to the network. A resource may define `read`,
`write`, `admin` or anything else; the protocol carries the strings and does not
interpret them.

**A permission is a (scope, action-set) pair**, and a resource's policy is a list
of them. Policy resides at the owner's node, evaluated against the role table
§11.4 materialises, which is the party that can genuinely enforce.

**Roles are declared by the package, bound by the operator.** The package manifest
says what roles exist; the operator binds predicates to them. A package cannot
invent a role after installation, and an operator cannot grant one the package does
not understand.

**Role assignment is a materialised table, and predicates are a macro over it.**
The node holds, per resource, a row for each member of the owner's
trust horizon and the roles that member has. **Authorisation at request time is a
lookup**, not an evaluation.

**The table is bounded, so materialising it costs nothing.** A trust horizon is 221
nodes at f = 10 (§15.1); one row each, per resource.

**Predicates are evaluated at four moments, none on the request path:**

1. **When an operator configures roles**, interactively — the predicate expands to
   a set of assignments the operator can see and adjust.
2. **When a node enters or leaves the horizon**, in the background: a new member
   is scored against the standing predicates and given rows; a departing one has
   theirs removed.
3. **When evidence about a standing member arrives** — a fresh presence record, a
   disavowal, a change in what the metric reads. The span is narrow enough that
   re-scoring on events is affordable [author, 2026-09-02].
4. **Periodically, for time-dependent values.** Decay moves with time alone, so
   it recalculates in a scheduled whole-table pass rather than continuously;
   between passes the table stands.

**Nothing recalculates on request.** A resource request consults the table as it
stands, which makes authorisation deterministic, fast, and inspectable — an
operator can read who has what, rather than deriving it.

**A table update is enforced at issuance and reconnection, and never against a
request already running** — it neither upgrades nor interrupts one mid-flight.
What it ends is the **resource-facing hosted session**: where the node itself
holds that session — a hosted package, or its own leg of a proxied path —
dropping it on an authorisation change is mandatory
(`infra-client-requirements.md` §10.5), so the caller's next request is evaluated
afresh under a new identifier. The underlying `rhtn/1` transport connection is
untouched, an authorisation change at one resource not being a connectivity
event. Three things, and only the middle one is dropped. A non-intermediated connection, brokered
past the node, cannot be relied on to drop: enforcement there is at
establishment, and an existing session continues on the service's terms (§11.2).

**So the predicate language needs no interoperable specification**, and neither does
the table. **The network never sees a role.** It is internal to the owner's node
throughout:

- **The node** holds the table and consults it.
- **The resource** receives the roles over the hosting path, which is inside the
  owner's own machine or a connection the owner controls (§11.0.1).
- **The user** sees their role only as the resource's own interface reflects it —
  as a menu, a permission, an error. Never as protocol.
- **The network** sees which resources appear in a user's catalog, and that a
  connection was made. Not what it authorises.

**What does travel is `Scope`** (§11.4 above), in a `CatalogEntry`'s
`connect_scope`, which is advisory and tells an asker whether a connection is
likely to be accepted. That
is a closed vocabulary for exactly that reason, and it is a different thing from a
role.

**One interface does need stability, and it is not a network one.** The
node-to-resource contract (principal, roles, audience, session) must be **legible
to any implementation of either client type**, so a package reads the same
credential wherever it runs. **That is portability, not interoperability**: it binds
a node to the packages it hosts, never one node to another.

**Legible everywhere is not runnable everywhere.** A package may need storage,
compute, a GPU, a persistent address, or a device capability the requesting client
lacks, and a node or a user device that cannot meet those requirements **cannot
host or use it, while remaining fully conforming.** Two different failures:

| | |
|---|---|
| **The contract is not understood** | A conformance defect. Must not happen on a conforming node |
| **The requirements are not met** | Ordinary capacity. Expected, and says nothing about either party's conformance |

**A package should declare what it needs** so the second failure is visible before
installation rather than at first request. Nothing in the protocol enforces that;
it is packaging hygiene, and `resource-requirements.md` §8's manifest is where it
belongs.

**Binding is by predicate over data the node already holds.** Topology and archive
within its horizon, so the predicate language needs no new state. It is a query
language over existing data, which bounds what it can express, and for a
security-critical component that is a feature. Named individuals are also bindable,
inside the membership gate (§11.2).

**Trust thresholds are expressed as rank or percentile, never as a raw score.**
A raw threshold is denominated in units meaningful only within one metric
family (§16.1), so switching families silently changes who has access, while the
operator's intent was to change the metric, not the access. Every metric produces an
ordering, so *"top 20% of my Dunbar org"* survives a change that *"score > 0.6"*
does not.

*(Tuning parameters **within** a metric and having access follow is the feature,
not a hazard: the operator changed it because they wanted that effect.)*

### 11.5 Service catalog

Prior art is **DNS-SD (RFC 6763)**, commonly paired with mDNS
(RFC 6762) as "Bonjour" — it maps almost field
for field.

```
CatalogEntry = {
  resource        : keyhash        ; the resource's own identity
  owner           : keyhash
  type            : tstr           ; service type, DNS-SD style
  instance        : tstr           ; human-readable instance name
  connection      : opaque         ; how to reach it; the SRV analogue
  metadata        : ? opaque       ; additional service metadata, the TXT
                                   ;   analogue (`wire-format.md` §6.1)
  discover_scope  : Scope          ; NOT PART OF THE ENTRY, and not encoded in
                                   ;   it. The answering node's rule for which
                                   ;   askers it returns this entry to —
                                   ;   requested at registration, never sent to
                                   ;   an asker (§11.5)
  connect_scope   : ? Scope        ; who may open a session; advisory, and
                                   ;   absent offers no prediction
  data_practice   : ? uint         ; declared logging and retention posture.
                                   ;   OPTIONAL; absent means undeclared, which
                                   ;   is itself informative. Values enumerated
                                   ;   in `wire-format.md` §6.1
  signature       : COSE_Sign1     ; by the OWNER, not the resource
}
```

**Signed by the owner**, because the owner is the party staking standing on the
resource's existence and behaviour.

**`data_practice` is a declaration, not a control**. The protocol
says nothing about what a resource may log; that is the resource's business (§11.0.3)
— which left a user with no way to weigh one resource against another and a deployment
hosting sensitive resources with no guidance (P20). §1.1's answer where enforcement is
unavailable is to make the distinction visible and let policy weight it, which is the
same move as client-integrity attributes (§7.8). Because the field sits inside the
owner's signature, a declaration is a claim the owner staked standing on.

**It arrives before any connection, because the catalog lookup is how a user learns
the resource exists at all.** An entry is served on request to askers the owner's
`discover_scope` admits, and a user must query the catalog to know there is anything
there to address, so the declared posture is in hand at the moment the decision to
connect is made, not after it. `discover_scope` gates the answer; `connect_scope`
gates the session; they are different gates and the first one comes first.

**Its reach is bounded by the catalog's**, which costs nothing: a user the owner does
not admit never sees the entry, and also cannot use the resource, so there is no
evaluation they were denied. It is not a discovery surface across organisations and
does not help anyone deciding whether to *join* one.

**A `CatalogEntry` is optional.** It is a network-layer *registration* that makes a
resource addressable — reachable point-to-point, or able to call out to nodes. A
locally-hosted application may need none, since it is reached by asking the node
directly. Publishing one is a deployment decision, not a property of being a
resource.

**The catalog page is a different object.** Served by the infra node over an
authenticated session, not signed, not propagated, and **personalised: it names the
roles the viewer holds.** For locally-hosted resources it is also the front door to
interaction. A node does not list what the viewer cannot use, which makes
`discover_scope` filtering redundant for the catalog page, but the field remains
load-bearing for the query path below, where the hosting node composes an answer from
entries it holds. **The page lists what the viewer holds a grant on whether or not
an entry was registered for it** [author, 2026-11-23], so a package the node hosts
is on the page of everyone granted it from the moment of the grant
(`wire-format.md` §6.9).

**Role names are visible strings.** A role called `clinical-records-write` says
something about the service and about whoever holds it: P15's shape one level
down, where the resource set fingerprints the owner and the role set fingerprints
the user within it. Not a reason to hide roles; a reason to choose names knowing
they are public to everyone who can see the resource.

**Answered on request, not propagated.** A node asks the infra nodes
within its horizon what they have; each returns the entries it owns and the asker
may see. **A node's catalog view is the union of those answers**: assembled by the
asker at query time rather than replicated toward it.

**"Services within range" therefore means "within horizon"**, and it means so for a
simple reason: those are the nodes you can ask. Composability is free, since the
union is computed where it is used.

**The hosting node answers, and the owner signs.** A light client
cannot answer queries; it is not always reachable and holds no static address, so
a resource owned by a light client is **registered with, and answered by, the infra
node hosting it** (§11.0.1). The entry still carries the owner's signature and the
owner's keyhash: **custody and authorship are separate**, which is the same split
the whole hosting model rests on.

**Consequence worth stating.** The hosting node decides the `discover_scope`
filtering in practice, because it composes the answer, so an owner delegating
hosting delegates that filtering too, and should be told so. The owner **requests** a
scope when it registers and cannot check that the request was honoured, which is the
ordinary shape here: the party that acts is the party that knows.

#### 11.5.1 When a hosting node goes down

**Loss of a host is not a silent failure.** There is no registry outside the host
and the asker's cache, so a client that cannot reach a node **knows that node's
contribution to its catalog view is stale** — the same signal it uses for any
outage, arriving at the moment it matters.

**Whether to provide failover is a per-resource question with three different
answers**, and the protocol specifies none of them:

**Local services disappear with their owner's node, and should.** A resource whose
whole point is that it runs here has no meaningful existence elsewhere. Replicating
to siblings is possible and buys little for the complexity.

**Network-native services will be designed for multiple ingress points.** A resource
used widely across a large subnet **needs an owner every few tiers along each branch
anyway**, or it falls outside some members' horizons — reach and redundancy are the
same problem. Placing one every second tier rather than every fourth gives most
members an alternate path as a side effect. **How densely is a deployment decision**,
driven by a resource's actual use profile, and nothing here should fix it.

**Gateway-fronted external services will mostly not do that**, since a second
gateway may carry a marginal licence cost or the application may assume one instance.
**That is the position a corporate intranet deployment of the same product is
already in**, times the reliability of whoever hosts the gateway — no worse, and
familiar to anyone choosing to deploy that way.

**A client caches its view and refreshes it when the person turns to it.** The
sweep runs at every connection to a node and whenever the person opens a subnet
that node serves [author, 2026-11-23]. **Between sweeps the view is stale and
that is fine.**

**Staleness costs little here because of who is on the network.** Subnet members
are people who have met (§7), so a new resource arrives with a conversation
attached — someone mentions it. **A user going to look for the thing Bob added is
expected behaviour**, not a convergence failure, and opening the subnet, which
sweeps it, is a better answer than a protocol that keeps hundreds of views in sync
for an event that is socially announced anyway.

**This also bounds the session cost.** A sweep holds one session at a time and
closes it; browsing opens nothing (`wire-format.md` §11.1).

**The catalog is answered, not published.** A node asks an infra
node within its horizon what it has; the infra node returns the entries it **owns**
and that the asker may see. **There is no propagation, no relay and no cached
authority**, so the enforcement question does not arise at all. **The owner is the only party that ever discloses an entry**, and filtering
at the source is not a rule imposed on anyone else; it is the only thing that
happens.

**`discover_scope` is therefore local to whoever answers.** It decides which entries
that node returns to which asker, is evaluated where the answer is composed, and
**never reaches an asker** — the same shape as the role table (§11.4). An owner
requests one when it registers and cannot check that the request was honoured; an
asker does not check it either, because **receiving an entry is what qualifying
looks like.**

**Browsing shows what you can plausibly use rather than everything that exists**,
which is a property of who answers rather than of who forwards. This is capability-style cataloguing: §11.2's access
control becomes legible at discovery time rather than only at request time.

**Instructive failure to avoid: UDDI**, the SOAP-era universal registry, which
died of centralisation and of describing services nobody wanted to find. A catalog
is useful at neighbourhood scale and worthless at global scale, which is the
scoping this design already has for other reasons (§12.4).

### 11.6 Abuse reporting

**Abuse detection and response belong to the resource**, which
will typically be a full application with its own notion of misuse. The protocol
contributes exactly one thing: a way to tell the owner.

**The resource reports; the owner receives.** The owner may be the
host or the gateway to the host, and in either case **it is the owner that holds the
interface between the network and the resource**, so the owner's node is where such a
message is both created and consumed. A resource cannot emit one itself: it asserts
nothing into the trust graph (§11.0.3) and reaches the network only through the
gateway.

**Which makes a report closer to a log entry than to a message**, and that is the
right way to read it. It is signed, portable and durable, which is what the word
*transaction* is doing here; it is **not** one of `wire-format.md` §4's typed
envelopes, carries no type number, and has no carriage at all
(`wire-format.md` §6.3).

```
AbuseReport = {
  resource     : keyhash           ; and the signer; there is no separate reporter
  occurred_at  : timestamp
  category     : uint              ; small enumeration, below
  detail       : ? opaque          ; resource-defined, uninterpreted
  signature    : COSE_Sign1        ; by the resource. Its keyhash MUST equal
                                   ;   `resource`
}
```

Categories are deliberately few and structural rather than judgemental:
`0 unavailable`, `1 malfunction`, `2 excessive-load`, `3 unauthorised-access-attempt`,
`4 content` (resource-defined meaning), `5 other`.

**The protocol defines no response.** What happens next is the owner's, decided
against the role table its own node materialises (§11.4).

**There is no separate reporter field.** It named the same party as
`resource`, and the rule that keeps the object honest is that **the signing key's
keyhash MUST equal `resource`** — checkable from the object alone, so a genuine MUST
under §1.1. Without it, an object could attribute a complaint to a party that did not
make one.

**An application wanting to name which of its own users complained puts that in
`detail`, as application data.** There is no user-signed abuse report, because
producing one would require a user's network client to interoperate with arbitrary
third-party applications — a blurring of the network and application layers that the
resource boundary exists to prevent (§11.0.3). The network's contribution stays what
§11.6 says it is: a way for a resource to tell its owner.

**Enforceable at the sender:** *a party submitting a private complaint for action
by a responsible decision-maker MUST address it only to that decision-maker, and
MUST NOT broadcast it as reputation evidence.* The sender controls this completely. Nothing is being asked of
anyone else. Present encoding: the report is addressed to the resource owner, and the
signer is the resource itself.

**Not enforceable, and not attempted:** what an unrelated party does with a copy
it obtains anyway. The owner can hand the signed object to anyone, and no shared
state lets any rule govern a foreign implementation's storage or trust
calculation. §7.4.2 already states this limit for biometric disclosure: *a holder
who simply tells someone what they know is beyond any protocol rule*, and it
applies identically here.

**The visible distinction that substitutes for it:** the report names the
**resource**, hence its owner, so any recipient can determine *"I am not the
authority for this complaint."* An improperly obtained copy is therefore
recognisable as such, and treating it as reputation evidence is a visible choice
by that evaluator rather than something the protocol appears to sanction.

Because the report is never broadcast by a conforming sender, it creates no public
accusation, which keeps it clear of §6.2.2's reasons for having no peer-to-peer
negative attestation.

### 11.7 Gateways re-concentrate what the architecture disaggregates

A gateway relaying to another network **sees that traffic**. Its operator is
socially trusted, a neighbour, a subnet member, but **socially trusted is not
accountable**, and they become the obvious target for anyone wanting that subnet's
external activity. The design spends considerable effort ensuring no patron sees
content (§14.2); a gateway hands a subnet member exactly that, one layer up.

**Broker rather than proxy by default.** A gateway that only authenticates and
hands off leaves the user connecting directly to the external service; one that
carries the traffic becomes a content chokepoint. Proxying also breaks systems that
bind sessions to client credentials or fingerprints — under proxying every user of
a subnet arrives from one address, which reads as exactly the pattern anti-fraud
systems exist to flag, **and gets worse the more successful the subnet is**.

**§11's permission model runs owner-to-user throughout**, and the user's protection is
what the signed `CatalogEntry` carries (§11.5): that **the service they reach is the one
the trusted owner published**, and the owner's declared `data_practice`. Both arrive at
catalog lookup, before any connection, so the user evaluates rather than discovers
afterwards. That is an identity binding plus a staked claim, and it is what the network
owes them.

**Beyond it they are where an employee is with their employer's SaaS vendors.** The
gateway operator sees their external traffic, and the remedy is not to use the
resource. **A user who does not trust a resource in their subnet is free to avoid
it**, and asking the protocol for more would be asking it to adjudicate a vendor
relationship it is not party to (§1.1).

---

## 12. Addressing, resolution, and reachability under change

### 12.1 Locator format
A locator is four fields — a topological position, with no address in it:

```
{ anchor, path, sequence, subnet }
```

- **anchor.** Key hash of the anchor whose subtree contains the node — a
  root names itself, with an empty path
- **subnet.** The id of the subnet the position is in (§13.8): what a client
  bound in several keeps its positions apart by, what its infrastructure in
  each is addressed under, and what a profile is for (§12.8). **Routing never
  reads it** — the anchor and path are the address, as before — and a
  self-anchored locator of a node that has adopted nobody has none, a lone
  identity being in no subnet yet [author, 2026-10-15]
- **path.** Position beneath the anchor; **truncatable** to a prefix
  sufficient to route to the right region (this is where aggregation savings
  come from). Truncation lives in distant nodes' unsigned aggregate state only —
  **a signed locator always carries the complete path**, since the signature
  covers it (`wire-format.md` §2.1)
- **sequence.** The `{series, counter}` pair from §6.2; the counter detects stale
  cache entries within a series, and series do not rank against each other

**Authentication is non-optional, and which form supplies it depends on how the
locator travels.** **Any routing information presented as specifying where a
participant can be reached must be authenticated by that participant**, so an
intermediary cannot substitute itself as the destination; without that, any
relay can silently become that node's mailbox. Inside a transaction the
envelope supplies it and the locator is carried bare; handed over alone at
introduction it carries its own signature, which is what `SignedLocator` is
(`wire-format.md` §2.3). **A currency attestation is not this routing
information and does not stand in for it** [author, 2026-09-18]: it is
issuer-signed and vouches only that a key is live, never binding an identity to a
key on the issuer's authority. Which key a relying party addresses is authored by
the participant, through a `SignedLocator` or a rotation adoption (§9.0.2); the
staple confirms currency of that key and no more (§12.6.5, `wire-format.md` §7.1).

Identity (public key) is permanent; locator is mutable. Standard
identity/locator split (see LISP and HIP for well-mapped potholes).

**A locator discloses the node's patron, depth and subtree to anyone it introduces
itself to, and this is disclosure rather than leakage.** An ancestor line is what a
participant *is* to that subtree: the identity being presented, not something
escaping alongside it. Introducing yourself from a different subtree introduces a
different conceptual person, and the design disclaims accountability across the two
(§13.7). §19.7 item 2 states the position and its two residuals: correlation
across subnets while a participant holds a single identity, and the reconnaissance
value of a complete path to someone sizing independent edges.

### 12.2 Anchor set
**Anchors are defined by subtree size, not by tier.**

Tier-based definition fails because depth is measured from the root, is not
locally knowable, and shifts under merge — when a root joins a larger tree,
every node beneath it drops a tier and every cached locator referencing the old
anchors breaks at once. Since merging is meant to be routine, that is
disqualifying.

Subtree size is **invariant under merge**: acquiring a patron does not change
your subtree.

- **S ≈ 500,000 subordinates is a guideline, not a status boundary.** Anchor
  status is not a protocol property a node possesses; it is relative to whoever
  is resolving. **Any ancestor may serve as a node's anchor**, and a node picks
  the one appropriate to its recipient, a nearer ancestor for a local contact, a
  higher one for a distant party — exactly as a postal address is given at the
  precision the sender needs (§3.1.1). S estimates which ancestors are likely to
  be *widely cached*; which are *actually* cached is per-node policy (§12.7.3).
  Being patronless is necessary but not sufficient for the widely-cached case.
- **Hysteresis:** promote at S, demote at S/2, so boundary nodes don't flap and
  force cache churn.
- Anchor count ≈ N/S. **Stress test** (not a design target): at a deliberately
  provocative 60 billion users — 10B human, 50B AI. The count is ~120,000,
  which at ~50 bytes an entry is ~6 MB. The figure exists to prove the mechanism does
  not break at far beyond any plausible population, not to describe an expected deployment. Real early
  networks will be thousands to tens of thousands of nodes, where see §12.7.3.
- **Entry format (key hash, not key):** 32B hash + a `NetworkPoint` of 6B or so
  — a four-byte IPv4 address and a port, since a 16-byte address is malformed in
  v1 (`wire-format.md` §4.4) — + 4B subtree size + 8B sequence ≈ 50 bytes for the
  index fields, **plus the anchor's own signature** (`wire-format.md` §7.2), which
  the sizing below omits. 120,000 × 50B ≈ **6 MB** of index, well inside the
  25 MB budget with room for signatures. **Full keys arrive at contact**, from
  attaching or from a transaction naming the node, and are never fetched during
  resolution (`wire-format.md` §7.2) — the table is an *index*, not a credential
  store, which
  is also why an entry's signature cannot be checked on receipt
  (`wire-format.md` §7.2).
- Nodes replicate anchor entries **according to local caching policy** (§12.7.3),
  not universally. In practice widely-cached anchors converge across nodes with
  similar policies, but **no node is guaranteed to hold any particular anchor**
  and there is no global addressability promise (§12.4).

### 12.3 Resolution sequence

**Case 0 — First contact (dominant case).** The locator travels with the key,
out of band: an optical code at a meeting, a referral from a mutual contact. No lookup
occurs. Bob pins Alice's full public key on first contact and uses the hash
thereafter.

**Case 1 — Cached locator, still valid.**
1. Bob verifies Alice's signature over `{key, anchor, path, sequence, subnet}`.
2. Bob looks up `anchor` in his local table for an address to start from —
   his contacts, which a client keeps and bounds as `light-client-requirements.md`
   §4.3 says.
3. Bob queries that node. It answers with Alice's serving infra node, or **refers
   him onward** with the next hop's identity and endpoints (§12.6.1). He repeats
   until he has the serving node, caching what he learns.
4. **Bob then contacts that serving node directly.** The chain he walked to find
   it carries nothing afterwards — infra nodes do not relay payload except for
   their own attached clients (§12.6.3).
5. The serving node delivers, or holds for Alice if she is a light client
   currently offline (§14.1.6).

**Case 2 — Cached locator stale (Alice moved).**
6. **Resolution fails.** Nothing redirects on Alice's behalf, and no party holds a
   pointer to where she went.
7. Bob's recourse is Case 3 — re-resolve from a higher ancestor Alice can name, or
   re-establish socially (§12.4). **Inside Alice's horizon this does not arise**:
   her departure and adoption propagate as topology (§15), so her neighbourhood
   already holds her new position. The cost falls on contacts outside it, which is
   where the design puts discovery anyway.

**Case 3 — Alice's anchor is no longer usable to Bob.**
8. Either the anchor's subtree shrank below Bob's caching threshold, or Bob's
   policy changed, so Bob no longer holds it. He re-resolves using a higher
   ancestor Alice can name. **Merging does not cause this.** Anchor-relative
   paths are merge-stable (§12.6.2), which is exactly why §12.2 abandoned the
   tier-based definition.

**Case 4 — Public key only, no locator, no referral.**
**Not resolvable.** See below.

### 12.4 There is no cold lookup — deliberately

A global key→locator index comes in two shapes and this design takes neither:
distributed, which is the DHT Appendix B.1 rejects, or centrally held, which is
the global operator §1 refuses. Nor can it be
replicated: Bloom summaries of anchor subtrees run ~625 KB per anchor, or ~12.5
GB globally at target scale, three orders of magnitude over budget.

So keys do not circulate without provenance. You reach people you have a
referral or a meeting for. **You cannot search for a person.** Discovery is
social, which is the intended behaviour, but it should be stated as a product
property because it is a visible difference from DNS.

**One exception, and it is directional**. §15.2's rootward memo
lets an ancestor accumulate a key→position index for its own subtree, so a node
**can** look up any descendant, and a subnet's root can look up any member. The
rejection above was argued on *global* grounds — the DHT, and 12.5 GB of Bloom
summaries, and neither applies to a subtree-bounded table.

**What changes is access, not content.** §12.1 already has a locator disclosing your
patron, depth and subtree to anyone you introduce yourself to; the index does not
add a field. It removes the requirement of an introduction, for ancestors only.

**Stated as the product property it now is:** *you cannot search for a person, except
downward within your own subtree.* Joining a subnet is a choice to be structurally
visible to it, and the boundary that matters — that this never crosses into another
subnet — holds by construction (§3.1.1, §15.2).

### 12.5 Caching
- **Anchor table.** Cached per local policy and updated by gossip. **Not
  globally replicated**; no node is guaranteed to hold any particular anchor
  (§12.2, §12.7.3).
- **Trust horizon (two-edge walk, §15.1).** Pre-fetched and kept warm; this is where most
  traffic goes.
- **Contact locators** — `{key → locator, sequence, TTL, last-verified}`.
- Negative results cached briefly to avoid retry storms.

---

### 12.6 Routing and aggregation

#### 12.6.1 Self-routing

**Descent is through infrastructure only.** A path is not walked node by node:
intermediate nodes may be light clients, which are neither always online nor
independently reachable (§14.1.1). Resolution descends through **infra nodes** and
terminates at the target's **serving infra node** — its nearest infrastructure
ancestor, the node it attaches to (§14.1.2).

**Resolution is iterative with referrals, in the shape of DNS.**
A requester holds out-of-band knowledge of at least one anchor's address, queries
it, and receives either the answer or **a referral naming the next hop and its
address**. It repeats until it reaches the serving node, caching what it learns.

**A node may answer for more than one step, at its own cost.** Nothing requires a
referral to advance a single index — a node caching deeper than its own children
can refer further, or return the serving node directly. **That is an optimisation
above the floor**, not a requirement: the constant-state guarantee below is a
minimum a node must be able to operate on, not a ceiling on what it may keep.

**A referral cannot be falsified for impersonation, which is why no machinery
polices its content.**
The requester knows the keyhash it intends to reach and authenticates the endpoint
against it (§5, `wire-format.md` §9.1). A node that returns a wrong address
produces a refused session, not a silent misdirection: the handshake fails, or
the attach that follows cannot bind the key presented to the identity sought.
**The lie is self-detecting at contact**, and the protocol needs no traversal
state to prevent it. **What lying retains is
denial** [2026-09-03]: a serving node that answers chosen resolutions falsely
makes chosen targets unreachable while everything else stays healthy — a
censorship primitive, not an impersonation one, and the quiet selective form of
the eclipse §18.4 already prices. Traversal state would not change that either;
the answer is the same one — plurality of paths, established before it is
needed.

**A serving node holds its whole light-client subtree, not just its children.**
§14.1.2 has a light client attach to the **nearest infrastructure node on its
patron chain**, walking up past any light-client patrons. So every light client
beneath an infra node — at any depth, until another infra node intervenes —
attaches to that same node, and it therefore holds them all.

**Intermediate light-client patrons carry no traffic.** They adopt, countersign and
vouch; they do not serve sessions and nothing routes through them. A node admitted
to the subnet talks to the infrastructure directly from then on. **So the residual
path is resolved by the serving node itself** rather than walked: it identifies
which of its attached clients the suffix names.

**Referral is therefore only ever between infra nodes.** A node refers when the
path leads into another infra node's subtree, and answers when it does not.

**The reply returns the residual path suffix rather than traversing it.** The
serving node uses that suffix to identify which of its attached clients is meant —
and **the residual is also what tells the requester which kind of party it has
reached**: empty means the addressed party is the node itself, non-empty means the
last hop forwards to an attached client. That distinction is therefore learned at
resolution time from a party positioned to know it, rather than asserted by an
address that recorded it earlier. **Node type is deliberately not encoded in a
locator**: type is not a function of position. A node becomes infra by **launching
and signing an infra instance** (§3.3), which changes nothing about where it sits, so an address asserting terminal type would go wrong the moment its operator
stood up infrastructure, while every cached copy kept asserting it.

**Caching, and its cost.** A requester caches intermediate addresses and prunes
toward stable entries — a node with infra-grade subordinates two levels down is a
reasonable anchor to retain, which is the criterion §12.2 already uses. **Pruning
is local policy and needs no agreement.** What does need a decision is **how long a
cached address stays valid**: infra nodes move, and nothing currently bounds a
stale entry. Anchor `seqno` orders competing entries but does not expire an
uncontested one. Recorded as unset (§21.1).

**State per node remains constant at the floor** — parent plus ≤f children —
regardless of network size, since a node can answer from its own children and refer
onward rather than holding a map of who lives beneath it. This is the aggregation
argument behind §3.2 and §12.2, and it bounds what a node *must* keep rather than
what it *may*. **The downline table of §15.2.2 is required beside it and is not
such a map** [author, 2026-11-23]: it holds which positions beneath a node are
filled and holds nobody's identity.

**An infra node publishes its endpoints as a signed record** (`wire-format.md`
§7.6), carried in the topology class and therefore reaching its patron. A light client's address arrives when it attaches (§14.1.2); an infra
child serves itself and never attaches, so without this nothing delivered its address
to its patron, and **without that the patron cannot refer**.

**`SignedLocator` is not the carrier**, and is easily mistaken for one: a `Locator`
is `{anchor, path, seqno}`, a topological position with no address in it
(`wire-format.md` §2.3). Endpoints live in `NetworkPoint`. **A peering record already
carries both endpoints' network points** (§6.3), so the record above matters most for
an infra node that neither peers nor serves as an anchor: a supported state
(§12.7.5).

**Resolution is not delivery.** Infra nodes do not relay payload except for their
own attached clients (§12.6.3). Once resolved, the requester contacts the serving
node directly; the chain it walked to find that node carries nothing afterwards.

#### 12.6.2 Stale paths fail; they are not repaired
A resolution walking a stale path fails at the point of divergence. **No node
redirects on the subject's behalf**, because none holds a pointer to where they went
(§4, deferred features).

Invalidation cost is low in expectation: most nodes are leaves, and mean subtree
size in an f-ary tree is f/(f−1) ≈ 1.11, so an average move invalidates about one
cached locator. The tail is worse: a low-tier move invalidates its whole subtree,
and every distant holder of one of those locators must re-resolve from a higher
anchor or be re-introduced. **Inside the horizon the move propagates as topology
(§15) and nothing is invalidated at all**, so the cost falls entirely on contacts
outside it.

**Merges do not invalidate paths at all.** Paths are expressed relative to the
anchor, so when an anchor acquires a patron its descendants' relative paths are
unchanged. Anchor-relative addressing is merge-stable in the same way anchor
identity is (§12.2).

#### 12.6.3 Infra nodes do not carry payload

**Only the infra tier closest to a light-client endpoint relays that client's
traffic.** The exception is control-plane transactions, which must be visible to
the local network and therefore travel the tree. **A board post travels the
tree too** (§14.4), and is not payload: it is signed for a band of positions
rather than sealed to a party, and the nodes along that band are how it gets
there.

**Payload takes the direct path where it can, and the relayed path when it
cannot.** A verification query and its response are payload (§7.3,
`wire-format.md` §5.6), and take the same paths. **A direct message is the
exception: it always passes the recipient's serving node** [author,
2026-11-19], whether or not the two could reach each other, because it is
sealed to the person and collected by whichever of their devices comes for it
(§14.2.2). On the direct path the transport is end to end between the two
parties, each authenticated by its identity key or a delegation under it
(§14.1.3), so what travels there needs no seal of its own.

| Path | When | Who sees the flow |
|---|---|---|
| **Direct** | Each side holds the other as a **contact** (`light-client-requirements.md` §4.2) — met, introduced, nominated or selected — both online, traversal succeeds | Nobody. The peers exchange addresses during setup and connect |
| **Relayed** | Either side holds **no contact** for the other, *or* traversal fails — symmetric NAT, CGNAT, two mobile peers | Both serving infra nodes, as TURN relays carrying ciphertext |
| **Queued** | Recipient offline, **and every direct message** | The recipient's serving node holds ciphertext until its devices have collected it (§14.1.6) |

**"Relays" in the table is about who sees the flow, not about whose cooperation a
sender needs** [author, 2026-10-06]. The two nodes on that row are not
symmetrical. The **recipient's** serving node is the party a sender hands payload
to: it is the one that queues for its own client while that client is away
(§14.1.4) and gives it over on return, which is what it does for a message
arriving from anywhere. The **sender's** nearest infra node appears on the path
where the sender cannot open an outbound connection at all and needs it to
traverse a proxy — a relay for the connection rather than a carrier of the
message. A light client does not need its patron or infra node to address a
distant node for which it holds a locator [author, 2026-10-05], and §12.6.1's
resolution is how it finds one it cannot already place. Both nodes still see the
flow, which is what the row says and the whole of what it says.

**Direct connection is between contacts** [author, 2026-10-24]. A client may
dial any party it holds a contact for, and the party dialled opens the path
where it holds the dialler as a contact — each side's own decision, read from
its own table (`light-client-requirements.md` §4.2), with room for a party to
decline that no mechanism yet specifies. The bound is the acquaintance set
rather than the horizon: a direct path reveals each peer's IP (P17), and a
contact is a party this client chose — met in person, taken by introduction,
nominated as a witness or selected as a verifier — so the exposure is chosen
rather than structural. Witnesses and verifiers are contacts by construction,
so a ceremony's legs to them go direct wherever traversal allows and touch a
serving node only as the lookup that found them (§12.6.1) and as the mailbox
where they are away (§14.1.6); a serving node holds no policy over what flows
to the clients it serves. The horizon was the earlier bound [author,
2026-09-27]: it left every party met but not structurally adjacent on the
relay, which put a serving node astride a ceremony's witness legs and their
request allowance across its trace — the position §6.4 is written to deny it.
**The path order stands**: the direct path where one is held, the relay as
the fallback, and neither a user choice nor a warning the client raises — the
trade is recorded where trades are (P17), not put to the person per
connection.

**Candidates may travel the ceremony's local interfaces** [author,
2026-09-25]. The exchange above has a carriage this section did not name, and
the relay is not the only one it can have: two parties standing in front of
each other hand candidates over on the local interfaces the ceremony already uses
(`light-client-requirements.md` §1.3), and leave with a route to each other
that neither patron carried.

**This reifies the exit right §10.1 states.** A portable archive makes leaving
cost proximity rather than evidence. A route obtained in person makes
*reaching* somebody cost proximity rather than a patron's cooperation, which is
the half that was missing: §6 holds that the false social universe is permeable
wherever the victim meets a human being, and concedes that an established user's
escape is harder because reaching verifiers may run through the very patron
doing the eclipsing. A candidate handed over at that meeting carries the
permeability past the meeting itself, so an uncooperative patron loses its
position astride the route as it has already lost its position astride the
record.

**A ceremony in person needs no override** [author, 2026-10-24; the override
of 2026-09-25 is subsumed]. The counterparty becomes a contact as its key is
pinned at the optical exchange, so candidates handed over on the local
interfaces open under the same rule as any other — and they still travel
interfaces **not intermediable by a wide-area network** (`wire-format.md`
§14), so no remote party can put itself in the position the exchange assumes.
A candidate that arrived any other way opens only for a party held as a
contact. **The disclosure this makes is its own finding** (§19.4, P40): an IP
handed to a party met once, for as long as the address lasts.

The relayed path is the federation shape (email, XMPP, Matrix). **In every case
the hierarchy carries no payload**, which is what makes the f=10 cap affordable
(§3.2).

**Direct-first materially changes infra economics.** §16.6 prices an infra node at
roughly $20/month, a figure never checked against relaying *all* payload for its
whole subtree of up to 110 users. Bandwidth would plausibly have dominated it.
Making relay the exception removes the dominant term.

**Consequence: the two planes route differently, and resolution returns an
address, not a path.**

| | Route | Uses |
|---|---|---|
| **Control plane** | Self-routed along the tree, visible locally | Adoption, departure, disavowal, peering, rotation deltas |
| **Payload** | Point-to-point between serving infra nodes after resolution | Application data |

**Serving infra nodes are a metadata chokepoint, not a content one.** Payload
**MUST** be encrypted end to end to its addressed endpoint, so a node acting as a
relay carries ciphertext it cannot read (§14.2, §15). **The requirement and the
construction are both settled**: §14.2.4's split seal, under which the serving
node holds a ciphertext and one of the two secrets that open it, and never the
other. An implementation that shipped hop
encryption alone would leak payload to both serving nodes, which is why the
requirement is stated normatively and not left to the construction.

**Anchors resolve; they never carry.** Anchor load therefore scales with
out-of-horizon first contact, not with traffic, and most traffic is inside the
trust horizon, where no anchor is involved at all.

**The static IP requirement earns a second justification here.** Introduced for
statically routable infrastructure and retained as the strongest Sybil cost
(§17.3), it is also what makes infra-to-infra direct connection work without NAT
traversal, which is what makes this payload story viable at all.

#### 12.6.4 TTLs: separate security from performance

Cache TTLs are mostly performance knobs to be tuned under load. **One is not.**

| TTL | Kind | Guidance |
|---|---|---|
| Locator / resolution cache | Performance | **Not generous.** A stale locator costs delivery failure and a re-resolve from a higher anchor (§12.6.2), so the TTL trades staleness against re-resolution load |
| **Currency attestation** | **Security** | **Derive from the maximum acceptable exposure window after credential compromise, never from performance or cache-efficiency considerations.** This is how long a compromised key keeps its **trust-bearing authority** for parties who cached before rotation — hours, not days [2026-09-03]. It does not retire the credential from routine use: receiving and routine payload fail open, and knowledge, not expiry, is what stops service (§12.6.5's supersession rule). See §12.6.5. |

#### 12.6.5 Key currency: adopt the PKI revocation playbook

This is **not** a session-key problem. It is the certificate revocation
problem, and the web PKI's failures there are directly transferable.

**The cautionary tale: OCSP soft-fail.** Where online revocation checking
soft-fails, the conventional client behaviour rather than anything OCSP
requires, an unreachable responder
means the client proceeds anyway, so an attacker who can block the check has
defeated revocation entirely. (Not all browsers: Chrome largely abandoned online
revocation checking in favour of CRLSets, which **reinforces** the lesson rather
than weakening it, the industry response to soft-fail's uselessness was to stop
relying on the mechanism.) **Revocation that fails open under adversarial
conditions is decorative.** This is why §9.0.2 requires that "no answer from
patron or siblings" be distinguishable from "answer attests currency": if
unreachable silently means proceed, a thief who can disrupt the legitimate
patron's reachability keeps the stolen key working indefinitely.

**That argument motivates no gate here, and none exists** [author,
2026-09-10]. Stapling supports routing operations only: a staple tells a party
whether the key it holds for an identity is confirmed current, never which
key to address [author, 2026-11-29], and no trust transaction or user
operation waits on it (below). What answers the thief is supersession inside
the horizon — a rotation adoption replaces the binding in every member's
records (§9.0.2), and a party holding that knowledge serves nothing under the
old key — and, beyond the horizon, where the adoption never arrives, nothing
stronger than the staple's own expiry: parties there go on holding the old and
new keys as separate entities, learn on contact whether either is attested,
and a stale staple attests nothing. The distinguishability §9.0.2 requires is
about what a caller concludes — silence is not attestation, not about what it
may do.

**A transport delegation is answered the same way, which is why it needs no
revocation of its own.** An operator who re-provisions reissues the endpoint
record, and a party holding that binding stops reaching the instance the old
credential authorises; beyond the horizon, where the reissue never arrives,
nothing stronger than the delegation's own expiry. The credential is deliberately
built to that shape — a window and no responder, because a revocation check that
fails open is decorative, and the playbook above is already the design's.

**The run is 45 credentials of 48 hours, 90 days end to end** [author,
2026-09-16], and the two figures answer different questions. The run is what lets
an instance keep serving while the device that signs for it is asleep, unreachable
or abroad, so it must be held forward-dated and in advance, which makes **90 days
the horizon an actor holding the store inherits**, whatever the individual windows
are cut to. The 48 hours is what a single credential costs when one is separated
from the rest, and it is what obliges an instance to roll over often enough that
stopping is visible.

**Adopt stapling.** Rather than the recipient querying, the introducing node
**staples a recent patron-signed currency attestation to its introduction**:

```
CurrencyAttestation {
  identity   : keyhash        # the subject
  current_key: keyhash        # which key is live
  issued_at  : timestamp
  expires_at : timestamp      # ~10 h default (§21); hours, not days
  issuer_role: uint           # patron, sibling (secondhand), grandpatron:
                              #   the ladder of §12.6.5.1; or a down-line
                              #   member attesting its root's key (§12.7.2)
  issuer     : keyhash        # the party whose signature follows
  signature  : COSE_Sign1     # BY THE ISSUER (`wire-format.md` §7.1)
}
```

The recipient verifies locally, queries nobody, and falls back to a lookup
(§9.0.2) only if the staple is absent or expired. This removes the round trip
before first contact, removes the dependence on patron reachability at the
moment of contact, and stops the patron learning who its subordinate is talking
to.

**A staple counts only from an issuer the relying party can place** [author,
2026-11-29]. Its own evidence must put the issuer in the role the attestation
claims for that subject: its own records of the subject's relationships where
it holds any, and otherwise the subject's locator, walked from the anchor its
introduction carries. A staple whose issuer it cannot place establishes
nothing, and the party proceeds as it does with none (`wire-format.md` §7.1).
**So stapling is most effective for the observers with the most connections
into the subject's own subnet** [author, 2026-11-29]. A more distant observer,
such as a user who does not share that subnet, has a currency for the subject
that is less certain on average.

**The fallback undoes that last property, which is why it is a fallback.** Querying tells the subject's patron that someone is evaluating or being
introduced to their subordinate, and repeated queries would map relationship
formation. Three things bound it, and the encoding is `wire-format.md` §7.1's
request type 8. **The query names the subject and not the querier**, so an answer
forwarded onward attributes the question to nobody. **Nothing is retained**; it is
liveness class (§15), answered and discarded, and never archived (§10), so no
durable record of who asked about whom accumulates at a compliant responder.
**And a caller with a stale staple should ask its introducer first**: that party
already knows the caller is talking to the subject, so a fresher staple from them
discloses nothing new, where the patron learns something it did not know.

**Rarity is the patron's own conduct, and a patron can invert it**
[2026-09-03]: the staple is the patron's signature, so a patron that withholds
refresh while staying reachable pushes every fresh evaluator onto the fallback
and reads the stream — the channel stapling exists to close, reopened by its
own issuer. **The counterweight is that an attestation names its subject,
never its querier**, so any fresh attestation is a reusable staple whoever
fetched it, and the subject can request one about itself directly
(`wire-format.md` §7.1; the requester is the authenticated peer, and nothing
requires the peer and the subject to differ), a query that tells its patron
nothing. A patron running the inversion must therefore refuse its own
subordinate while answering strangers about that same subordinate, and the
subordinate watches its own refresh fail: **the channel cannot be made routine
without becoming visible to exactly the party holding §18.5's exit.** And no
one patron's path is load-bearing for identification [author, 2026-09-03]: an
attestation vouches for the *key*, and a user under multiple subnets (§3.1.1)
has an issuer per line: the inversion surveils one line's introductions, and
a multi-subnet user staples from another.

**Prefer short lifetime over revocation machinery.** The industry direction is
away from long-lived credentials plus revocation infrastructure and toward
credentials short enough that expiry does revocation's work. **This is far
cheaper here than on the web**: the issuer is the node's own patron, a party it
is in continuous contact with by construction, so refresh is a local operation
between neighbours rather than a round trip to a remote CA.

**What would derive it:** the lifetime should be at most the expected time for a
legitimate holder to notice a compromise and begin a rotation, since that is
exactly the window in which a thief holding a captured staple is still
addressed as the current key by parties beyond the horizon (inside it, use is
bounded by supersession knowledge, not by expiry — the rule below). **That detection latency is unmeasured**, so the current value is
*chosen*, not derived (§21).

Concrete anchor for the choice: MIT Kerberos documents a ten-hour default ticket
lifetime on many systems — right order of magnitude, and a sanity check rather
than a derivation. **It is not a working-day approximation.** That reading is
tempting and unsourced.

**Nothing waits on a staple** [author, 2026-09-10]. The web PKI's soft-fail was
chosen for availability because a browser cannot distinguish a bank from a
blog; this design needs no such distinction, because a staple is not a
permission. Stapling supports routing operations only, whether the key held
for an identity is confirmed current, and no trust transaction or user
operation is gated on it.
Adoption, peering and the presence ceremony are each declared beyond any
patron's reach (§18.5, §6.3, §6.4), and a staple is the patron's signature, so
a staple that gated them would hand the patron the veto those sections deny;
and a subject's first staple comes from the patron that adopts it, so an
adoption gated on one could never be the first. An identity is adopted, peers
and meets with a current staple, an expired one or none, and as often as it
likes.

| What a relying party holds | What it does |
|---|---|
| A current staple | Addresses the key it named as subject, whose currency the staple confirms: field 2 is the issuer's account of what is live, not an authority to select a key (`wire-format.md` §7.1) |
| A staple absent or expired | Falls back to the query (§9.0.2, `wire-format.md` §7.1) and addresses the key it holds meanwhile, knowing it unattested |
| Neither an attestation nor a code-1 answer | Concludes nothing: silence is not attestation (§9.0.2) |
| Authenticated supersession evidence | Serves nothing under the superseded key — the rule below |

A light client offline for a day arrives with a stale staple, receives its
messages and transacts; what it cannot do until it refreshes is be confirmed
current by parties beyond its horizon.

**Expiry is decided against the relying party's own clock** (A33), which is
ordinary: **a node's internal timing is unconstrained**, and other mechanisms
already rest on it — a witness declines a ceremony dated far from its own
clock (`light-client-requirements.md` §1.2). What §3.3 withholds is *global* sequencing and reader-dependent
validity, not local time. **What is worth naming is that this particular use
is a security decision.** The error is asymmetric: a clock running fast
rejects live staples and costs availability, while a clock running slow
accepts dead ones, which is what an adversary able to influence it would
choose. A party has no second source to check its clock against, so neither
direction is detectable from inside the protocol.

**Fail-open is for ignorance, never for knowledge** [author, 2026-09-03]. The
rows above govern a party that cannot establish currentness. A party holding
**authenticated supersession evidence** for a binding — a verified reissue
chain onto a new series (`wire-format.md` §4.6), a rotation it has validated
(§9.1) — MUST NOT continue
serving it: sessions under the superseded credential terminate, and nothing
further is delivered to it, queued material and capture-key grants included.

**For the key binding, inside the horizon, this is enforced by replacement
rather than by a check** (§9.0.2): a rotation adoption overwrites the old key
in a member's records, so there is no superseded binding left to serve under
and the rule bites on **sessions and queues already running** rather than on
future lookups. **Outside the horizon there is no supersession to know**, the
adoption having never arrived — those parties hold the old key until its
attestation expires, which is the ignorance the table above is for and not a
violation of this rule. The two halves therefore never overlap: a party either
received the adoption, in which case the binding is gone, or did not, in which
case expiry is the only bound it has.
Expiry bounds how long a stolen credential is *addressed* as current beyond
the horizon; supersession, once known, is what retires it from *use*, and
conflating the two would leave the ignorance rows reading as licence to keep
serving a binding the server knows is dead.

##### 12.6.5.1 Long-duration patron outage

**The outage.** A node whose patron is unreachable cannot refresh, and after
the attestation lifetime no party beyond its horizon can confirm which of its
keys is current. Its own subordinates refresh from it and are untouched, so
**what a dark patron silences is every identity it issues for**, at once and
for as long as it is dark, which is the state §3.4's replication to siblings
holds a copy of. This must be handled, not tolerated.

**Escalation path.** Siblings already replicate the patron's data (§3.4),
including its adoption records, so:

| Outage duration | Response |
|---|---|
| < attestation lifetime | Nothing; staple still valid |
| Hours–days | **Sibling issuance** from replicated state, marked secondhand and weighted slightly lower |
| Days | **Grandpatron issuance.** It holds the adoption record anyway, being inside the h=2 storage horizon |
| Extended / permanent | **Adopt at a new patron** (§6.2). The designed remedy for a bad patron works identically for a dead one; the standing cost is proportionate at this timescale |

**Issue fresh; never extend stale.** The tempting fix is a grace period —
extend the last attestation while the patron is verifiably down. **Do not.** A
thief who steals a key and then DoSes the patron would be *buying* extended
validity for the stolen key's staple: OCSP soft-fail in a different hat, with
the attacker controlling the trigger. Sibling issuance has no such property —
siblings are independent **on the honesty axis** — DoSing the patron does not
make them lie — even though §3.4 warns they are *not* independent on the
availability axis, sharing a patron and often a provider. **The honesty axis is
scoped to adversaries who can only attack availability** [author, 2026-09-03]:
no outage-maker can make a sibling sign falsely, which is the case this
escalation ladder was built for. Against a compelled provider hosting both
(§18.1), primary and fallback sit in one legal-control domain and are
**correlated, not independent** — the fallback then adds redundancy against
outage and nothing against compulsion, and §3.4's rule that provider
independence is adversarial and unprovable from ASN or region carries the
load. Issuance survives what
replication does not. A
sibling issues a **fresh** attestation reflecting whatever rotation reached the
replicated state. Stale extension preserves a thief's claim; fresh issuance can
supersede it.

**Outage is publicly verifiable, for infra patrons.** A patron above the §3.3
threshold is an infra node at a static IP, so the network can distinguish "down
for everyone" from "will not sign for this subordinate specifically", which is
censorship. Most PKIs cannot tell these apart.

**This does not extend to light-client patrons**, who may hold up to f = 10
subordinates (§3.3) with no static address and no uptime commitment. Their
unreachability is indistinguishable from refusal, so subordinates of a
light-client patron get no censorship signal, one more reason for the issuance
pre-delegation below.

**Structural tension: light-client patrons.** A light client may hold up to f = 10
subordinates (§3.3), who would then depend for currency attestations on a patron
with no uptime commitment. Resolution: a light-client patron **pre-delegates
issuance to its own patron at adoption time**. Preferred over restricting
patronage to infra nodes, which would break the property that anyone can be a
patron.

**Honest limit.** If the patron, its siblings *and* the grandpatron are all
unreachable (a whole-neighbourhood outage), **meaning the escalation above is
exhausted, not merely that the patron is down** — no issuance path exists, and
affected nodes cannot be confirmed current beyond their horizons until the
outage ends or they are adopted elsewhere (§6.2). Nothing they do waits on it
(§12.6.5).

---

### 12.7 Rootless and disavowed nodes

A node may be patronless by disavowal (§6.2.2), by patron loss, or because it
never had one (§3.1 makes roots emergent and ordinary, so this is a normal
state rather than an error).

#### 12.7.1 Genesis identities: currency is vacuous, not missing

A **Genesis user.** No patron, no subordinates, no transaction history — has no
constituency to attest from below and no patron to attest from above. This is
not a gap in the mechanism; the question the mechanism answers does not arise.

Currency attestation exists to resolve **which of several possible keys
represents this accumulated history**. With no history, no competing claim is
constructible, so **self-attestation is complete**. If the key is lost, creating
a new identity is cheaper than a rotation — a rotation only becomes worth having
once there is standing to carry across.

**Nothing a Genesis user does waits on a staple, as nothing anyone does**
(§12.6.5). Its first presence ceremony proceeds on the in-person meeting alone,
which is precisely the bootstrap problem of §13, and so does every ceremony,
adoption or peering after it. What the counterparty relies on is the meeting:
absence of a claim is absence of standing, and nobody is asked to prove a
negative.

#### 12.7.2 A root's constituency can attest it, and nothing requires that it does

Currency attestations come from the patron (§12.6.5), so a patronless node has
no issuer. **A root with no subordinates propagates regardless** [author,
2026-09-10]: propagation never consults currency, a root's transactions being
stored and forwarded by the same rule as anyone's (§15.1), and no staple gates
any transaction (§12.6.5).

**A root with subordinates has a constituency that can attest its current
key.** A member of the down-line says *"our root's current key is K"* and
signs it itself, carried as issuer role 3 (`wire-format.md` §7.1). **It is an
optional input to a node's anchor-caching rule (§12.7.3), not a currency
requirement** [author, 2026-09-10]. A node choosing which roots to cache may
weigh such an attestation as it weighs subtree size; a root that presents none
is cached, or not, under the same policy, and nothing else in the protocol asks
for one.

**One signature is the whole of it, and no threshold is collected** [author,
2026-10-16]. The object carries one issuer signature (`wire-format.md` §7.1
fields 6 and 7), so role 3 is one party's claim about a key that is not its
own, and that is what it is meant to be: **a false claim reaches nobody but
the party making it.** The root is unaffected — its key is what its own
transactions say it is, and a node that cached the wrong one finds its reach
to that root fails and tries again (§12.7.3). Nothing has to stop a member
asserting a root key that is wrong, because the assertion costs the asserter
its credibility with whoever weighed it and costs the root nothing. A reader
that wants more than one voice weighs more than one attestation; collecting
them is the reader's arithmetic and not a quorum the object claims to carry.

**What the attestation does not reach, it does not need to.** A disavowed leaf
has history and no issuer, so parties beyond its horizon cannot confirm its key
until it is adopted again, and nothing waits on that (§12.6.5). It is adopted,
peers and meets as any identity does, its history is worth what each
evaluator's own graph says it is (§16.1), and the disavowal is visible to
whoever holds it. One disavowal costs a leaf its issuer and nothing else, and
§18.5's escape hatch is as open to it as to anyone.

#### 12.7.3 Anchor caching is a per-node policy, not a protocol constant

Two quantities look like one and are not:

- **How many patronless identities exist.** Unbounded, and fine.
- **How many any given node caches.** A local policy decision.

Conflating them produces an apparent anchor-budget crisis and a spurious fixed
size threshold. There is no budget to blow, because no node is obliged to cache
anything.

The anchor table is *local state*. Nothing in this design promises global
addressability (§12.4 already rules out cold lookup), so a node that cannot hold
every root simply holds fewer, and disjoint non-communicating partitions are an
explicitly supported outcome (§1) rather than a failure.

**Therefore: each node sets its own threshold for which roots it caches.** For
example, ignoring roots with fewer than *n* subordinates, with *n* a prudential
choice based on current network characteristics. A subordinate attestation of
the root's current key (§12.7.2) is one input such a rule may take, and none is
required.

**This must not be a protocol constant.** In the early network — thousands of
nodes, roots with a dozen to a few hundred subordinates, the anchor concept is
essentially inert, and a fixed threshold of 500,000 would render every root
invisible in exactly the phase where visibility matters most. Expect *n* near
zero at that stage, rising as the network grows. The anchor mechanism exists to
provide *more entry points than one* into very large subtrees; it has no work to
do until subtrees get large.

Consequence: reachability is policy-dependent and may be asymmetric — node A can
reach a root that node B does not cache. Consistent with the rest of the design,
where reachability and trust are already local and policy-determined.

#### 12.7.4 Outcomes by node size

| Node | Outcome |
|---|---|
| **Light client, no subtree** | Unattached identity retaining its transaction history; cached only by nodes whose policy is permissive enough (§12.7.3); seeks a new patron |
| **Small subtree, below threshold** | Subtree stays internally functional; externally reachable only via peering edges (§6.3) |
| **Infra node, subtree above threshold** | Large enough that other nodes' caching policies will generally retain it (§12.7.3), so it continues operating as a root with the subordinate network reachable. Note this is *other nodes deciding to cache it*, not a status it acquires (§12.2) |

#### 12.7.5 Peering as reachability insurance, and why it stays optional
Cross-tree peering (§6.3) gives a patronless node routes into the wider
network with no patron at all. This is a **third justification for peering**,
after fault independence (§3.4) and trust attestation (§16.3), and it creates a
sensible incentive for operators to maintain peering edges they might
otherwise skip.

**Peering is nevertheless optional, and was made so as a corrective** [author,
2026-09-30]. The high-level design assumes about two cross-tree peers per
infra node (§3.4; §21's table has it as "≥2 recommended"). That figure is
an estimate of typical peering, used to characterise the global network; it
was being read as a requirement, and a requirement it cannot be, since two
parties each waiting on the other's peering before they will act is a lock
with no resolution. The underlying reason is that mandatory peering would be
an awkward and restrictive behaviour to enforce: peering is priced in a
meeting with one specific counterparty (§6.3), so a mandate would gate a
subject's participation on a second party's presence and consent. *Creating
an identity or establishing an ordinary authority relationship does not
depend on first obtaining cooperation from an unrelated party; relationships
whose purpose is additional cross-tree redundancy or connectivity remain
optional.* Concretely: an identity can exist disconnected, and a disconnected
node can adopt or be adopted before it has any peers.
**Subnet formation is the exception** (§13.1). *When participants create a new
disconnected authority domain rather than joining an existing one, they must
establish at least one externally reachable serving participant before creating
the domain's first authority relationship.* Concretely: identity → infra → PoP →
adoption. Both orderings are correct for their case.

**Three dependencies, three graceful degradations.** Peering being load-bearing
for three subsystems is not a hidden dependency, because absence degrades rather
than breaks:

| Without peering | Result |
|---|---|
| Fault independence (§3.4) | Replication falls back to siblings only — cut-1, single point of failure at the patron, but functional |
| Trust attestation (§16.3) | Simply less trust surface; nothing breaks |
| Reachability insurance (this section) | A disavowed node is unreachable until it reattaches |

**But peerlessness in an *infra* node should be visible.** §12.6.5.1 established
that an infra outage cascades downward through countersignatures across its whole
subtree, so an infra node with no cross-tree peers exposes its subordinates to a
cascade with no independent replication path. That is not the operator's private
risk. It is their down-line's. Peering transactions are public, so this is
observable: **trust policies should discount peerless infra nodes, and the
reference client should tell an operator plainly what their subordinates are
exposed to.** Policy-weighted, not mandated.

#### 12.7.6 Trust consequences
No special-casing needed. A disavowed node keeps everything flowing from below,
since those edges are untouched, and loses most external standing: **for a
landscape reason rather than a capacity one** [2026-09-04]. Losing the patron
edge **drops it out of the horizons it occupied through that patron**, so for
those observers it moves from distance 1, where the metric does not ration and
hierarchy-specific privileges apply, to distance 2 or beyond, where the metric
is the only thing answering and does ration (§16.2.1). The cut into it shrinks
by the removed edge at the same time. *(What does the work is the horizon
boundary, not any capacity difference between edge kinds — the metric draws
no such distinction, §16.2.1.)* Internal cohesion retained, external
standing reduced.

#### 12.7.7 Re-rooting cost
The disavowed node's subtree had anchor-relative paths (§12.6.2). Those paths
re-root on the node itself, so every locator beneath it changes. **Within the
horizon the disavowal propagates as topology** (§15) and neighbours re-resolve from
what they already hold. Beyond it, cached locators into that subtree fail and their
holders re-resolve from a higher anchor (§12.3 Case 3). No flood, and no pointer
left behind.

### 12.8 Profiles: an alias and an image, per position

**A participant is named by a keyhash and shown as one until it says
otherwise** [author, 2026-10-15]. What it may say is a **profile**: an alias
and, if it chooses, an image, each its own to pick and neither expected to be
anything in particular — a picture of the person's face is not asked for, and a
user decides their own exposure as they would anywhere else. The alias is
**display only and never matched**: nothing resolves it, nothing compares it,
nothing routes by it, and two participants may carry the same one.

**It goes with the locator, not with the identity.** A profile names the
subject and the subnet (§13.8) and is signed by the subject, so a user bound in
several subnets decides an alias and an image for each binding separately — the
postal model (§3.1.1), where each institution holds its own name for you. **It
is hosted as local data on the subnet's infrastructure and compiled into no
transaction**: a client publishes its profile to its serving node, anyone holding the locator fetches it from
there, and the archive never carries it. A name is replaceable; a record is
not, and a name in a record would outlive every reason it was chosen.

**A subnet has one too**, an alias and a logo, signed by the root. **By
convention the root patron alone sets or changes it** — a convention and not a
rule, since nothing enforces who signs a profile for a subnet (§1.1), and the
document says so rather than issuing a MUST nobody can check. A client that
receives two is left to prefer the root's, which it can recognise.

**What a client shows.** A contact whose locator it holds is shown by the
alias and image fetched for that locator's subnet; one for which none has been
received is shown by keyhash, as every contact was before. A subnet the client
holds a position in is labelled by its patron's alias in that subnet and the
subnet's own alias, *Dana's Bowling League*, which is what the person reads at
every place a position is chosen or offered (`light-client-requirements.md`
§4.4, §7).

**What this is not.** Not a face in network state: §7.2's bar on biometrics is
untouched, a profile image being what its subject chose to publish about
itself and no more biometric than any photograph a person posts. Not an
identity: a profile proves nothing, since anyone may claim any alias, and the
key it is signed by is what a counterparty pinned at a meeting (§12.3 Case 0).
And not propagated: it reaches whoever asks the hosting node, which is the
catalog's reach (§11.5) and not topology's.

---

### 12.9 An identity's addresses

**One key, one position per subnet, one serving node per position.** An
identity is a single name — one key, one keyhash — and holds a position in
each subnet it has been adopted into (§6, §13). Each such position is an
**address** of that name [author, 2026-11-11: *"Each ID:Subnet is
effectively a unique FN address. Work, school, home."*]: it has its own
locator (§12.1, held by a counterparty one per anchor), its own path, and
its own serving node — the node that serves the identity *in that subnet* —
where its key for that recipient is served (§14.2.4.3) and its mail for that
subnet is held (§14.1.6). A sender reaches an address down that subnet's path and no
other; the addresses of one identity are never merged into one path, since
a merged path would disclose to a counterparty in one subnet which others
the identity is in.

**A card is what reaches an address** [author, 2026-11-19]: everything a
sender needs to deliver to the identity through that subnet, given the
protocol and nothing else — the identity's keyhash and key material, its
encryption key (§14.2.3), and its signed locator in that subnet, signed by
the identity, so that anyone holding the card checks it with nothing more and
can send without having met the subject. It is what goes in a signature block
or on a printed code, and what a meeting's introductions hand over
(`wire-format.md` §2.3). **How long a card stays good is a property of the
network and not of the card**: it reaches the address until the position its
locator names changes (§12.1), as a mailing address does until a move. The
serving node's key for the recipient is not on it, since that rotates
(§14.2.4.3); the sender fetches it from the node the locator walks to.

**Who has a card follows from who answers somewhere** [author, 2026-11-25].
A member's card names the anchor it sits under and where that anchor answers.
A root that runs its subnet's node is its own anchor, and its card carries
where it answers itself. An identity that runs no node and is in no subnet
that has one is reachable nowhere and has no card, until it launches a node or
is adopted into a subnet with one.

**Everything above in this section, and the sessions of §14, is said of one
address.** The resolution walk, the mailbox, the attach, the failover to a
sibling: each is one client and one node, and an identity holding several
addresses runs that description once per address, with nothing shared
between the runs but the key. That is deliberate. The protocol's unit is the
pair, and the dimensions of parallelism above it — several addresses per
identity, several identities per device (`light-client-requirements.md` §2)
— are the application's to arrange and change nothing that passes on the
wire.

**The key is a name, and identities are the unit of unlinkability**
[author, 2026-11-11]. The same key is on every address's card, so two
nodes that compare notes can link an identity's addresses by it. That
is intended: *"If you choose to introduce yourself by the same name to
different people, you are inviting them to link your visibility to other
people through the key of that name."* Where audiences must not be linked
the answer is a separate identity, which is a separate key — never a second
key under one identity. §19.8's C14 and C25 are read with this in mind: a
node sees one address's share, and what sits beneath several nodes is the
provider's boundary rather than the node's.

## 13. Subnet formation and lifecycle

**Not a genesis procedure.** This runs every time a disconnected group starts,
so it will execute thousands of times and must be built as a first-class path,
not as bootstrap scaffolding discarded after launch. Expect many roots and many
disjoint subnets as the normal early state (§1).

### 13.1 Procedure
1. Two users create identities (Genesis identities per §12.7.1 — self-attested,
   no standing).
2. **At least one** launches and signs an infra instance. Without a static IP the
   pair has no serving infra node (§12.6.3) and is unreachable to anyone outside,
   including someone who wants to join them.
3. They perform a **proof-of-presence ceremony with no witnesses and no
   verifiers.** There are no neighbours to witness and no prior counterparties
   to query.
4. One adopts the other and becomes the subnet's first root.

**The meeting is the primitive, not the adoption.** The relationship is
established first and the hierarchy follows from it. This also dissolves the
cycle hazard of §6.2.5 structurally: the ceremony is symmetric, and the adoption
that follows is a single deliberate asymmetric choice.

### 13.2 Formation records are permanently distinct
A record with no `witnesses[]` and no `verifier_responses[]` carries no
third-party attestation, and still carries none in twenty years. **Evidence
created when the participants had no independent witnesses and no prior
counterparties must remain permanently distinguishable from evidence created with
independent corroboration.** Regardless of its age or of how much the network
has grown since. **The invariant has two encodings, both inside the signed
body and both permanent** [author, 2026-10-19]: the formation subtype, which
marks the genesis case — two keys at their first record — and the absent
witness field on any later record, since no floor requires one
(`wire-format.md` §3.2). What separates the two is the back-pointers: a
formation's are the genesis value and nothing else's are, so an uncorroborated
bootstrap and an uncorroborated ordinary meeting stay distinguishable without
a rule forbidding the latter.

Two colluding parties can mint either at will, so the honest position is that
an **uncorroborated record is evidence only to its two participants**. It
bootstraps their mutual trust and confers nothing on anyone else.

This needs no special rule under the flow metric (§16.2): a fresh pair has no
edges into anyone else's territory, so nothing flows to them regardless of what
their record asserts. The only requirement is *labelling*, so no policy can
mistake self-attestation for independent attestation.

### 13.3 Infra: require one, recommend two
Requiring both to run infra doubles the entry cost for what may be two people in
a family or a club, and §3.3 does not demand it, a root with one subordinate is
far below the two-level threshold.

But two is materially safer, for the reason established in §12.6.5.1: if only the
root runs infra and it vanishes, the other node has no sibling, no peer and no
grandpatron, the whole-neighbourhood outage case with n=1. **Require one,
recommend two, and have the client explain why.**

### 13.4 Which one becomes root is a choice with no lasting consequence, since either party can depart
Worth stating so no ceremony accretes around it. Departure is unilateral (§6.2)
and subnet plurality is unpreventable (§3.1.1), so the subordinate can leave or
join elsewhere at will. Whoever runs infra is the natural pick; beyond that it does not
matter.

### 13.5 The ceremony degrades by availability
Generalises past bootstrap:

| Stage | Witnesses | Verifiers |
|---|---|---|
| Subnet formation | None available | None available |
| Young subnet | Available | None, no prior counterparties yet |
| Mature | Available | Available |

Same principle §8.1 applies to the witness evidence: **the record states what was
available**, rather than pretending to a uniform standard. A young subnet's
records are legitimately weaker than a mature one's and should say so, rather
than being padded or rejected.

### 13.6 Key rotation is per-subnet

Each binding has its own patron and its own currency attestation (§12.6.5), so
rotating in one subnet does nothing in another, the "each institution has its
own name change form" property of §3.1.1.

**Hazard:** a compromised user must rotate separately everywhere, and an attacker
continues operating in any subnet where they have not. **Mitigation is
application-level**, consistent with §3.1.1: the client already tracks all
bindings locally, by subnet id (§13.8), in order to present the right name and
address to the right person — its alias in each is its own (§12.8) — so it can
prompt rotation across all of them on compromise.

### 13.7 Two consequences of the postal model

**Multiple identities is a client capability the protocol already permits.** Nothing in the wire format or the topology binds a device to
one key: an identity *is* a key, adoptions are per-identity, and a client holding
several is running several identities as far as the network can tell. **The client
work that was deferred is done** [author, 2026-11-07]: key management and the
interface for choosing between them, the reference client holding several at once
with storage of its own for each and one of them acting for a meeting or an
operator action (`light-client-requirements.md` §2). §4's exclusion is struck.

**The consequence is therefore conditional, and belongs to the client.** §3.1.1's
analogies presume different names in different domains, and a **single-identity
client** makes subnet plurality correlating: anyone present in two of that user's
subnets can link them. A **multi-identity client** does not have that property. **No
wire change separates the two cases**, which is why this is not a protocol
limitation and should not be recorded as one.

**It is nevertheless a client concern, not a protocol one.** Multiple keys are
local data plus the interface for working with them; the network sees only
unrelated identities. The only plausible reason the *protocol* would need to know
two keys belong to one person is to propagate a compromise warning between
subnets, which requires exactly the linkage this design refuses. So it stays
client-local by necessity rather than convenience: the client can warn its user
across all bindings, and the network never learns why. The one protocol-level
requirement that remains is the key rotation transaction, which is
needed regardless (§9, §13.6).

**Exhaustive-disclosure investigation degrades as the client matures, but only
partly.** An application demanding a full accounting of identities (§3.1.1) could
extend itself to query untrusted subnets for matching keys and confront the user
with what it finds. Against v1 this works, because a shared key *is* a matchable
identifier. Against the deferred multi-key version it does not reach keys that
were **independent from birth.** But it *will* turn up any key rotation
involving a known key as either the pre- or post-rotation key, since the rotation
record publicly binds the two and the chain can be walked in both directions.

**Therefore: a rotation and unlinkability are the same choice seen from two sides.**
A rotation works precisely by publishing the link. Unlinkability survives only for
separate Genesis identities (§12.7.1), never for rotations. This makes "abandon
and start fresh" a **privacy operation distinct from a rotation**, and the client
should present it as such rather than treating rotation as the default answer to
"I want out of this subnet". The capability is also bounded by §12.4: with no cold
lookup, an investigator needs standing in each subnet before key-matching is even
possible, which mirrors the real-world constraint that the capability is social
access rather than cryptographic power. Neither the protocol nor the reference
apps should implement any of it.

**Unlinkability is a property of where you reappear, not of what you avoid
signing.** A separate Genesis identity defeats key-matching (§12.7.1); it does not
defeat anyone who was in the room. **Appearing fresh in the same neighbourhood is
not unlinkable at all** — someone there adopted you, which required meeting you.
The operation is meaningful when the new identity appears in a subnet where nobody
knows the old one, and §12.4's absence of cold lookup is what makes that hold: an
investigator needs standing in both subnets before key-matching is even possible.

**The device is the single point of failure for the cross-subnet identity.** The
linkage between bindings lives exactly where §3.1.1 says the edge passes —
local storage and the person. The network is partitioned by design and has no
global chokepoint; a phone is not partitioned and is a complete one. **The
strongest attack on a multi-subnet identity is device compromise, not anything
at the network layer.** This relocates the risk rather than eliminating it.

#### 13.7.1 Backup: append-only, but not with default tooling

The local store is **not dynamic.** The transaction archive (§16.7) and photo
records (§7.2) are append-only, and cached locators and anchor tables are
re-derivable rather than needing preservation. So ordinary file backup is
sufficient in mechanism, and no continuous sync is required.

**What a user's own backup carries.** A full user backup under the envelope
below carries the transaction archive, contacts and profiles, operator instance
records and provider credentials (`light-client-requirements.md` §2),
serving-node agreements, bounded re-sealed direct-message thread snapshots, and
multi-subnet routing and board state (with board cursors reset on restore). A
peer backup (§6.3) carries contacts and transaction records alone, excluding
sealed captures, peer deposits, operator instances, provider credentials,
invitations, message threads and serving-node state.

**This section is the archive's backup and not the key's.** The identity's key
material is its holder's to carry to a new device and is never sent from one
device to another (§23.3). **How they carry it is outside this design
entirely** [author, 2026-10-17]: the material is bytes, a client takes it as
bytes, and whether a person keeps those bytes in a file or behind some
encoding of its own is a feature of that client and not a part of the protocol
or of anything below it (`light-client-requirements.md` §2). Nothing about it
reaches the cryptosystem or the wire.

**But the default mechanisms are wrong for this payload**, for two reasons:

- **The backup blob is the aggregation the design avoids everywhere else.**
  Every subnet key plus photographs of everyone the user has met, in one file.
  Handing that to consumer cloud storage rebuilds precisely the central point
  §7.2 worked to prevent. **Encrypt under a key not stored alongside it.**

  Standard construction, no invention required: **envelope encryption.** A
  random data key encrypts the blob, and a key-encryption key (KEK) encrypts
  the data key; AES-256-GCM for the payload, KEK never stored with the
  ciphertext. **The KEK is derived from the identity** [author, 2026-10-24]:
  HKDF over the identity root under a label of its own, as a capture key is
  (§7.5.2.6). The identity never crosses a wire, so a blob under it is
  unreadable wherever it is held — a desktop, a peer (§6.3) — until the
  identity's key material is put on that device by its holder
  (`light-client-requirements.md` §2); **a passphrase, where a client offers
  one, is how a person carries that material and not a second secret**. And
  no backup carries the identity, for the same reason: what opens it is the
  one thing it must not contain. *(A passphrase-derived KEK under Argon2id
  was the construction until that day; it is retired, and the method number
  it held is not reused.)*

  **The format leaves a seam.** How the KEK is derived is a pluggable layer
  above the backup format: the identity now, a hardware token later, split
  shares later still — none of which changes the format. So the harder
  options need not be decided now.

  **On splitting the KEK among trusted counterparties** (the §9.1 principle
  applied to backup): attractive, but cost it honestly. The "don't roll your own
  crypto" rule is about *primitives*, not composition: **SLIP-39** already
  standardises Shamir backup splitting and has reference implementations, so
  adopting it is composition. The real cost is elsewhere: plain Shamir is **not verifiable**, and
detecting a bad share needs a verifiable scheme — Feldman and Pedersen VSS are the
classic examples rather than the only options. Social recovery also has a poor practical
  record; the usual failure is holders being lost track of or unreachable when
  needed. **If adopted, share holders should be disjoint from the presence-anchored rotation's
  quorum (§9.1).** Otherwise compromising one group of *k* people yields both
  the backup key and the identity attestation.
- **A backup that outlives declared retention makes the retention commitment
  false.** §7.5.1 has the record committing to a photo-retention period at
  meeting time, and counterparties rely on it when weighing a later
  "unavailable" response. Backups that silently preserve photos past two years
  mean the commitment was never real.

  **The fix is scan-on-import, not cron-style aging.** Age-based flushing acts on
  live data, but a restored backup reintroduces files that aged while offline —
  import is exactly where the leak occurs. The reference client must **scan any
  bulk or side-loaded data for past-retention files and discard them**, covering
  device migration and manual copies as well as restore.

  **Honest scope:** this is a statement about *client behaviour*, not a
  cryptographic guarantee. No system short of rooted, boot-locked, fully
  encrypted hardware can control a user's handling of device-local data.

  **Over-retention is neither enforceable nor detectable against a hostile
  client**, though §7.5.2 makes a *compliant* client structurally incapable of it. It looks detectable by its own use — answering a query about a
  five-year-old meeting under a two-year promise appears to expose the violation —
  but `basis` is
  client-asserted (§8.1), and the document already concedes that no third party
  can tell whether a photo match was actually performed. A client that retained
  photographs illegally simply runs the match, returns the result, and sets
  `basis = personal_knowledge`. Nothing distinguishes that from genuine human
  recognition.

  **There is no protocol fix.** Nothing can prove a human used memory rather
  than local storage. Weighting `personal_knowledge` below `photo_match` would
  penalise the honest memory-based verification the design deliberately supports
  (§8.1). So: retention promises bind honest clients and are **unenforceable and
  undetectable against hostile ones**, and the document should not suggest
  otherwise.

Note that backup and a presence-anchored rotation (§9.1) are complementary rather
than redundant: backup covers key *loss*, a rotation covers key *compromise*, and
a compromised backup is itself a compromise path.

### 13.8 The subnet's identity

**A subnet is named by a record, not by a key** [author, 2026-10-15], and
the record is an adoption. **Every patron has a scope**: the subtree of its
own subordinates, wherever the patron itself happens to sit. **A scope comes
into being with the first adoption that gives its patron a subordinate in a
subnet, and is named from then on by that adoption's txid** — its *scope id*,
fixed once, surviving every departure and disavowal the patron goes through
afterwards and every subnet the patron later carries it into. **A subnet's id
is its root's scope id.** For a subnet two people formed, that is the
adoption §13.1 step 4 makes on their formation record; for a node that became
a root some other way (§12.7), it is the scope it already had. In both the id
is a thing every holder of the chain can compute and nobody can mint: a txid is
two-signed, permanent, and unique.

**Why not the root's key.** The root's keyhash is what a locator names as its
anchor, and it was what told one subnet from another by default. But a key
rotates and a subnet does not; a root with a new key would leave every
position beneath it naming a dead anchor and nothing saying the subnet was
the same one. And an anchor is relative to whoever resolves (§12.2), any
ancestor serving as one, so "which subnet" was only well defined along the
adoption chain. The record is older than any key the root will hold, and the
same from every direction.

**What a position shows is the outermost scope it is in.** A locator carries
the id of the subnet its position is in (`wire-format.md` §2.3), which is the
root's scope id, however many scopes nest between the root and the position:
every adoption carries the id its patron's own position carries, so a
subordinate's locator says which subnet it is in without consulting anyone
(`wire-format.md` §4.1). A patron's own scope id is **latent** while the
patron sits under somebody: computable from the chain, carried by no locator,
and the name the scope will go by on the day it stands alone.

**The one locator that names no subnet.** A root's first adoption is the
record whose txid names the subnet, and a record cannot carry its own hash:
that adoption's locator carries no field 4, and it is the only positioned
locator that may not. A lone identity's self-anchored locator carries none
either, since a lone identity is in no subnet. Every other positioned locator
names its subnet, and a decoder refuses one that does not
(`wire-format.md` §2.3).

**Re-rooting makes a subnet, and joining dissolves one into another**
(§12.7.7). When a patron departs or is disavowed, the scope it carries becomes
a subnet named by the scope id it already had, and every position in it
re-derives on the patron as root with that id — history its subordinates
already hold through the chain (`wire-format.md` §4.6.1), so the new id is as
computable as the old. When a root is adopted into a larger subnet with its
scope, every position in the scope comes to show the larger subnet's id, and
the scope's own id goes latent again; when the root departs, they show its
own id once more. **The adoption says which scope the node brings**
(`wire-format.md` §4.1 field 10), or none where it joins as an individual
and its own scopes stand as they were: a party rooting two scopes chooses
which, if either, it submits as, and a party rooting none has nothing to
choose [author, 2026-10-15].

**Worked through** [author, 2026-10-15], with aliases as §12.8 shows them and
ids abbreviated:

1. Alice joins the existing subnet *BowlingLeague* `[ABC123]` under Bob, and
   sees it as *Bob's BowlingLeague*.
2. Alice adopts Claire. That adoption's txid, `[321CBA]`, is Alice's scope id
   in `[ABC123]` from now on — latent, since Alice has a patron. Claire is a
   member of *Alice's BowlingLeague* and her locator carries `[ABC123]`.
3. Alice departs Bob's subnet. Her scope stands alone: a subnet named
   `[321CBA]`, Claire's position re-derived on Alice as root, and the alias
   still *BowlingLeague* until somebody changes it.
4. Alice renames it *WinterSports* `[321CBA]`. The id did not move.
5. Alice joins *Games&Amusements* `[789XYZ]` under Devon — with her
   `[321CBA]` scope, rather than as an individual or with another scope she
   holds. Alice is now a member of *Devon's Games&Amusements* `[789XYZ]` and
   Claire of *Alice's Games&Amusements* `[789XYZ]`; `[321CBA]` is latent again.
6. Alice departs Devon's subnet. The Alice–Claire scope is *Alice's
   Games&Amusements* `[321CBA]` once more.

The same league, the same id throughout, and nothing in it needed renaming.

**What the id is for**: keeping a user's positions apart (§3.1.1), addressing
the infrastructure that serves each (§12.6.3), and carrying a name (§12.8). It
is not a route, not a credential, and not a claim about anyone.

---

## 14. Sessions and payload

How a client attaches, stays attached, and moves data, and how that data is
protected end to end. Addressing (§12) answers *where*; this answers *how*.

### 14.1 Session establishment and failover

#### 14.1.0 One participant, one kernel

**Everything this section describes belongs to one component, and the user
interface is not part of it** [author, 2026-09-13]. Identity, keys, the
archive, the topology table, sessions and every byte on the wire are held by a
**kernel**; what a person looks at is a client of that kernel. The interface
between them carries what to draw and what the person did.

**What the encapsulation is meant to avoid is the intimate interpenetration of
the network stack and its unique services with device-specific services and
utilities** [author, 2026-09-13]. It is not a rule that no cryptographic
payload may cross: **where the kernel must pass one through the interface, it
may**, and each such point is a specific interaction rather than a general
channel. Some likely examples: the optical display and return during a
ceremony (§7); seed material taken from a device or operating-system entropy
source to generate a keypair; a secret the user types to initialise a client
instance; and ingesting a new contact from an optical code, a contact card or another
such object. **The test is whether the two layers stay separable**, not whether
bytes with structure ever cross.

**Two reasons, and the second is the stronger one.** A network with several
host platforms and at least one infrastructure client would otherwise maintain
the protocol once per platform, which is work nobody needs to do twice. And
translating wire content through a platform's own language puts a second
parser beside the first, which is the hazard `wire-format.md` §11.2 names for HTTP at a
different layer: two parsers that disagree about where a message ends are a
gap an attacker chooses.

**Device input travels inward across the same interface.** The camera exists
only in the platform layer (`light-client-requirements.md`
§1.3), so the kernel owns the network while the interface owns the hardware,
and a capture is the kernel asking rather than taking. That inversion is the
price of the arrangement and it is worth paying.

**One kernel serves a continuous host and an intermittent one.** A server never
leaves its loop; a phone enters it on waking, does what it can and leaves.
Nothing in the protocol distinguishes them, because the mailbox (§14.1.6) was
built for a client that is not there and the heartbeat exists to let a node
know which it is dealing with. **What must be true is that the kernel can stop
at any moment and lose nothing**, which is a property of where its state lives
rather than of what it does.

**The interface's own shape is not this document's.** What the kernel offers
and what a client may ask are stated per client in
`light-client-requirements.md` and `infra-client-requirements.md`; the wire
format has nothing to say about it, since none of it is on the wire.

#### 14.1.1 NAT traversal — required for the direct payload path

**Control traffic needs none.** Clients dial **outward** to their serving infra
node at a static IP; infra nodes dial each other directly, static IP to static IP.
Session establishment, attestation pulls, resolution and queue operations are all
client-server at the edge and server-server in the core, and none needs hole
punching.

**Payload other than a direct message takes a direct path where it can**
(§12.6.3), meaning *between contacts*, since a direct connection reveals each peer's IP (P17), and that does
need traversal. **There is no way to avoid it**: an always-relay model would make
traversal unnecessary at the cost of routing every payload byte through
infrastructure, which §12.6.3 declines for both cost and privacy reasons.

**Infra nodes act as STUN and TURN.** This adds no capability they did not already
have — relaying payload *is* what a TURN server does. What changes is that the
relay becomes the **fallback**: ICE checks candidate pairs in priority order,
preferring a direct path where one works and using the serving node where none
does. That order is RFC 8445's and this profile defers to it [author,
2026-09-22]: an implementation checks pairs as the RFC schedules them rather
than dialling every candidate at once and keeping the first to complete.

**Feature capabilities are separate from the handshake and deliberately
non-fatal** (`wire-format.md` §8.1): parameters set limits rather than gating a
session, so version skew costs features and never connectivity, which matters
most for a light client, whose only alternatives are its serving node's siblings.
**Tolerating unknown parameters is mandatory and checkable; sending greased ones is
self-interested rather than obligatory.** An implementation that never greases
relies on others to keep the tolerance path exercised for it, and an extension
mechanism nobody exercises ossifies until it no longer works.

**Expect the fallback to be used.** Address- and port-dependent mapping defeats
hole punching, and carrier-grade NAT and mobile networks raise the odds of
encountering it, though **neither guarantees failure**. Success depends on each
NAT's mapping and filtering behaviour, on IPv6 availability, and on which candidate
pairs ICE can form (RFC 8445).
Comparable deployments commonly relay a substantial minority of connections. The
relay path is not vestigial and must be maintained as a first-class route.

#### 14.1.2 Attach and heartbeat

**Attachment answers one question: where do my messages queue.** It is singular
because a mailbox must have one address. **It is not a restriction on which nodes a
client may open a session with** — messaging already has a client reach a
recipient's serving node (§12.6.3), and resource requests and catalog queries do the
same (`wire-format.md` §11.1).

1. Light client dials out to its **serving infra node.** The nearest
   infrastructure node on its patron chain, which **is not necessarily its
   patron** (§12.6.3). A light client whose patron is itself a light client (§3.3
   permits this) walks up until it reaches infrastructure. Serving and
   countersigning are separate roles: a light-client patron still countersigns
   subnet-scoped transactions, it simply does not serve sessions.
2. Periodic heartbeat keeps the connection alive. **One minute** [author,
   2026-11-17], the value a node advertises, within the units and range
   `wire-format.md` §8.2 fixes: *"this is the kind of tuning that will only
   prove out with heavy real-world use."* A performance parameter, traded off
   between battery cost and failover detection latency, and **the failover
   threshold is counted in it** (step 4), so retuning the interval brings
   failover along with it. QUIC 0-RTT resumption (§14.1.3) makes reattachment
   cheap enough to favour a lazy interval.
3. **Client heartbeat fails (server side):** the serving node **marks the client
   unreachable; material for it queues as it always did, and delivery waits
   for its return.** It does not simply do nothing, because §7.4.3's queue
   mechanism depends on the node distinguishing "offline" from "no record". **This state replicates to siblings**, or a sibling
   answering during failover has no idea of the client's status.
4. **Server heartbeat fails (client side):** after **3 consecutive missed
   intervals**, three minutes at step 2's interval, the client attaches
   elsewhere, and **the resulting session is degraded.** **Siblings first, then
   the node above** [author, 2026-11-17]. First another party in the same
   replication set as its serving node, which holds the replicated state but not
   the authority to countersign: a sibling of the serving infra node (§3.4) —
   siblings of the serving node, not of the patron, where those differ — in the
   order of the cached list. **A sibling admits the members the serving node's
   operator adopted** [author, 2026-11-18]: they are two edges from it, one of
   them the sibling edge, so their adoptions are within its horizon and reach
   it relayed by the patron's node (`infra-client-requirements.md` §4.4). **A
   client further down waits for its own node** [author, 2026-11-18]: three
   edges from a sibling and from the node above alike, it is in neither's
   horizon, and nothing is replicated to put it there.
   Where none attaches, the serving node's own serving
   node, the next infrastructure node up the patron chain, found in the client's
   own view of its horizon; it holds what replication brings it, and it does not
   countersign for the patron either. **The node answering determines the
   mode from its own topology**: a session is degraded unless that node is the
   client's nearest infrastructure node on its patron chain, so a sibling (the
   client not in its subtree) and the node above (the client in its subtree,
   beneath another infrastructure node) both answer failover; `AttachAck`
   reports that determination so both ends agree the session is degraded
   (`wire-format.md` §8). **No automatic failback**: the client stays where
   it landed until that session ends, and the next fresh attach tries its actual
   serving node first.

**The sibling list must be pushed to clients during normal operation.** A client
cannot discover failover targets after its patron is already dark. Cheap at
session establishment; impossible to add afterwards. The node above needs no
list: it is in the client's horizon already, its endpoint record with it
(`wire-format.md` §7.6).

**A move reaches a member on the failover session** [author, 2026-11-17]. A
node at a new address publishes its endpoint record (`wire-format.md` §7.6),
which reaches its siblings and the node above it and is forwarded to the
clients attached there (`wire-format.md` §10.1.1); a member failed over to
either receives it, and its client takes it as an invitation to prove and put
to the person (`light-client-requirements.md` §4). So the recovery path is the
failover itself, and needs no push service. **A root's members have none of
it**: a root has no siblings and no node above, so a move by a root reaches its
members as a message from the root's handset, as a first invitation does
(`light-client-requirements.md` §1.5).

**Attachment elsewhere than the serving node is a degraded state, and the
reference client must make that explicit to the user.** Neither a sibling nor
the node above is the patron, and neither can countersign (§6.4). Payload flows; the subnet-scoped transactions the patron countersigns
wait for the patron.

**"Explicit" here means a product obligation, not a wire field**, of the same kind
as §19.6's disclosure requirements. A user whose countersigned transactions
silently stop going through will read it as the application being broken, and will
not know that it resolves on reconnection. The node answering determines the mode
from its own topology, a session being degraded unless it is the client's nearest
infrastructure node on its patron chain, and reports it in `AttachAck` (`wire-format.md` §8), because a client with stale topology may
not know which state it is in.

**Asymmetry:** client-detects-server matters more than server-detects-client,
because only the client can act on it.

#### 14.1.3 Transport: QUIC
Mobile clients change IP constantly, and QUIC's connection migration survives
that natively where ordinary single-path TCP does not, a TCP connection is bound
to its endpoint addresses and ports. Multipath TCP is a different matter and is not
what clients run. 0-RTT resumption makes frequent reattachment
cheap, which permits a lazy heartbeat and saves battery.

**A resumption ticket never outlives the delegation that authorised it.** A
resumed connection authenticates by pre-shared key and re-presents nothing, so a
ticket issued while a delegation was live would go on working after it lapsed —
§12.6.5's stale credential arriving by the resumption path rather than the
credential path. Clamping a ticket's lifetime to the delegation's remaining
validity costs the paragraph above nothing: tickets stay long for all but the
tail of each window.

#### 14.1.4 Mobile OS policy is the binding constraint
iOS suspends apps shortly after backgrounding and Android Doze suspends ordinary
network access, so **an arbitrary always-on socket is not reliable** for a
normally backgrounded app. Both platforms offer constrained alternatives —
background `URLSession` transfers, approved background modes, Doze maintenance
windows, foreground services, WorkManager, so background networking is
**constrained rather than categorically impossible**, and **APNs and FCM are the
common ones and the ones with the most platform support rather than the only
ones**. Relying on
them introduces **Apple and Google as central parties** into a design that refuses
central parties everywhere else.

*Unreliable is sufficient for the conclusion below: a design cannot depend on a
persistent connection it cannot count on.*

**Connection model options:**

| | Real-time | Central dependency | Complexity |
|---|---|---|---|
| A. Persistent + push | Yes | The service the client chose | High |
| B. Foreground + store-and-forward | No | None | Low |
| **C. B default, push opt-in** | Optional | Only if opted in | Medium |

**Decision: C, with B as the default.** §1's traffic profile is deliberate,
occasional and foreground — presence ceremonies are synchronous by nature and
the DNS/SSL-replacement case is request-driven, so store-and-forward at the
patron plus fetch-on-foreground covers v1.

**Routine notifications ride the session the client keeps** [author,
2026-11-17]: *"Use the on-node notification service for routine notifications
(Messages, scheduled events, etc)."* A client holding the platform's standing
for a kept connection (`light-client-requirements.md` §4.1) is told of messages
and scheduled events by the node serving it, over that session, and needs no
push service for them. **What a resource counts as waiting for a member reaches
them the same way** [author, 2026-11-23]: the resource keeps the count, since the
member reads in it, and tells its host, which puts it on the member's page and
tells their sessions the page changed (`wire-format.md` §6.9). The doorbell is
for a client the platform refuses that standing, and stays its opt-in.

**The dependency is the client's, not the network's** [2026-09-13]. A client
opting in gives its patron a **wake endpoint** it obtained from a push service
it chose, and the patron posts a content-free body to that endpoint (§14.1.5).
The patron holds no credential issued by a platform vendor and needs to know
nothing about one: whatever turns the post into a notification is behind the
endpoint, on the client's side of the arrangement. Vendor push is then one
implementation of the doorbell rather than the doorbell itself, and the central
party is whichever service that client picked.

**The impact of push notifications is ambivalent with respect to privacy**
[author, 2026-09-13]. This network by nature allows arbitrary users to contact
a given node and as such accepts a certain potential for harassment and/or
behavioral timing. On the other hand, responding to a push notification reveals
only that the user is awake and received the notification, while responding to
queued messages upon opening the client app gives a more intimate timing
picture about when the user is free of other distractions and chooses to
interact with the network.

**So opting in is a choice with costs on both sides**, and neither side of it
is a degradation of the trust model: nothing about a doorbell changes what a
record attests or what a verifier may conclude. What the push service learns is
an accepted cost (§19.7).

#### 14.1.5 Push is a doorbell, not a mailbox
The patron posts a **content-free** body to the wake endpoint a client gave it,
which prompts the client to reconnect — the process itself where the platform
allows a background wake, the person where it does not; all payload moves over
the network's own channel and notification text is rendered locally. Signal's
content-free pushes are the same pattern.

**The endpoint is what the patron holds, and it is all the patron needs.** A
URL to post to, the key the body is encrypted to — so the service carrying it
cannot read even the nothing that is in it — and the key the post is signed
with, which is what keeps a serving node able to ring the doorbell of a client
it has never shared a vendor with: no credential a platform issued to the node,
and nothing registered to this project.

**The signing key is the client's, handed over with the endpoint** [author,
2026-11-06]: *"The light client will have to supply the sender's key to the
node since the seed lives on the light client."*  A push service refuses a post
signed by any key but the one the subscription was bound to, and the party that
subscribes is the client — so the key is derived where the seed is and travels
in the registration (`wire-format.md` §7.10). **Derived and salted rather than
minted**, the rule being that the salt is a fact unique to the context and
reconstructable by anyone holding enough to stand the thing up again: a client
restoring from its phrase re-derives the key its subscription is bound to
rather than going back to its platform for a new one. The derivation is one
way, so what the node is handed does not walk back to the seed.

**What the node can do with it is what it could do already.** The doorbell is
content-free and the body is encrypted to the client, so a node holding the
signing key can ring that endpoint — which is what it is being asked to do —
and nothing more: it cannot read a body, and a node that wanted to ring
spuriously already held the endpoint.

**A client does not normally send its own** [author, 2026-11-06]: *"Light
clients shouldn't be sending push notifications as a routine matter, but if the
operator's client needed it for some reason (perhaps as a way to coordinate
rehoming at a new server after the loss of the node?) it could be reconstructed
in exactly the way previously described."*  So the key is not the node's
exclusively: whoever holds the seed and the salt re-derives it, which is what
lets a client ring its own doorbell when the node that was supposed to is
gone. **This is the shape RFC 8030 fixed**
for the same problem, with RFC 8291 for the body's encryption and RFC 8292 for
the sender's own key pair, and adopting its shape rather than a vendor's is what
makes one obligation cover every platform.

**What the push service still learns:** that a body went to this endpoint at
this time, and the frequency pattern that implies. Real, and a different order
of magnitude from payload. Which service that is, is the client's choice and
not the network's. **The signing key tells it nothing further**, being the
client's own: every node serving that client signs identically, so the key does
not say which one rang. **The addresses do, at a cost** [author, 2026-11-06]:
a service willing to work from the origin addresses it is posted from can see
how many machines ring one doorbell and group them, which is higher effort than
reading a key and is accepted here.

**One platform is an exception, and it is named rather than designed around.**
A native iOS application receives a device token rather than an endpoint, and
only a sender holding that application's own credential may use it, so
somebody shipping such an application must operate the relay that turns a post
into a push. That is a property of the platform, not of this design, and it
leaves the client's user-facing behaviour the same either way.

**Caveats.** iOS throttles silent (`content-available`) pushes as explicitly
best-effort, so they cannot be relied on for anything time-sensitive; a
user-visible notification delivers more reliably at the cost of an interruption.
The endpoint is a routable identifier the patron holds, a small additional
linkage on top of what §12.6.3 already grants. Note it is **stable while valid,
not permanent**: a push service may retire an endpoint, so a client refreshes
it and a patron does not cache one as an immutable identifier.

#### 14.1.6 The serving node as mailbox

**Undelivered messages queue indefinitely at the recipient's serving node — its
direct patron, where that patron is infrastructure (§14.1.2): bounded by a
per-subordinate storage cap.** No time limit; a space limit. **A delivered
message stays for thirty days from its first delivery** [author, 2026-11-19],
so that every device of the identity collects it and not only the first to
connect (§14.2.2): the clock starts at delivery, so what follows about time
limits is about undelivered messages and stands. **Thirty days is the shipped
default and each node sets its own** (§21.1.1), the same class as the cap.

**The space is the disk consumed and not the content held** [author,
2026-11-06]. A queue keeps a file per message, so a two-hundred-byte message
in a four-kilobyte block costs the block, and a cap read against content
promises an operator a fraction of the disk their queue takes: the reference
node held 3.1 MB of messages in 5.2 MB of blocks. An operator sizing a
machine from the caps they set would under-count by that ratio, which is the
error the cap exists to prevent. **What is counted is the data blocks**; a
file's own metadata costs more and how much is the filesystem's business.

**Two reasons, and the second is the stronger one.**

**Light clients may connect rarely**, and a time-based window would drop the
messages of anyone whose absence exceeded it. A space bound survives an absence of
any length; a subordinate who accumulates more than their share hits a ceiling
rather than a clock.

**A dropped verification query damages its subject, not its sender.** A verifier
who never receives a query cannot answer, so its slot stays absent
(`wire-format.md` §5.5), and the absence weighs against the person being verified.
**Expiring a queued query therefore penalises a third party for their verifier's
connection habits**, and it falls hardest on light clients, who are the most likely
both to be queued and to be verified. A queue that expires messages makes
verification quietly less reliable for exactly the users the design exists to
include.

**Siblings do not hold queue state.** Failover covers *sessions*, not
mailboxes: a client attached to a sibling still collects from its own serving
node once that node returns. **The message waits; it is not lost.** This removes the
metadata-spreading question entirely. Who has mail waiting, from whom, and for how
long is known to one node rather than to a replica set.

**What the patron still learns** is the chokepoint §12.6.3 already accepts, in
a narrower form: not who writes to its subordinate, since a submission names
the recipient and nothing of the sender (§14.2.2), but that someone did, what
is queued and for how long.
End-to-end encryption (§14.2.4) means the queue holds ciphertext, so the residual
is **queue metadata**, which encryption does not touch and which C5 joins with
heartbeat data to reveal when someone came online to collect a particular message.

**What remains open is the cap's *value* alone**, which §21.1.1 classifies as
freely tunable per node and which nothing here fixes.

**At the ceiling: remove the oldest message already delivered, and only when
every message held is undelivered, refuse the newest and tell the sender. Never
drop an undelivered message** [author, 2026-11-19]. A delivered message has
reached the person on at least one device, so removing it early loses nothing
they have not seen and costs only a second device's copy. For undelivered
messages, two reasons, and the second is the decisive one.

Dropping the oldest destroys a message the sender believes was accepted, which is an
invisible failure; refusing the newest produces an error the sender receives and can
act on — retry, the direct path to a contact (§12.6.3), or tell the user. §1.1's whole
posture is converting invisible failures into visible ones.

**And drop-oldest is an attack.** Anyone who can send to a queue could flush earlier
messages by flooding it, with the victim never learning anything was there.
Refuse-newest bounds an attacker to denying *new* delivery, which the sender sees.

*The net behaviour of either discipline is the same for the honest case: a user who
does not connect often enough to keep their queue drained appears unreliable, and
that is the correct signal. The discipline is chosen on the adversarial case, not the
honest one.*

**No copy outlives removal.** A message leaves the queue when the time bound
or the cap removes it, and removal is immediate and leaves nothing
recoverable — no journal, no tombstone — the node's half of the seal going
with it (§14.2.4.3). Sibling replication was already
declined above, so a patron failure already loses queued messages; a crash-recovery
copy buys durability against a strictly smaller failure than the one already accepted
and pays for it with the retention window C5 joins against heartbeat state. **Durable
storage for crash recovery is the operator's own backup problem** and duplicating it
in the protocol adds complexity for a guarantee the design does not make.

**This bounds the node's retention, not the provider's** [author, 2026-09-03].
§18.1's observation boundary is the provider, and a provider snapshotting
below the guest keeps the queue tuple — recipient, arrival time, duration —
after the VM forgets it. Against that adversary, removal is
hygiene; against every party above the hypervisor — the operator, a thief, a
later compromise of the node; it is the real bound C5 relies on, and both
statements are true at once.

**Queue metadata is the minimum: ciphertext, recipient keyhash, the node key it
was sealed to, its position in the recipient's queue, arrival time, and the
time of first delivery.** Anything richer
is C5's ingredient list, and the first-delivery time is a new ingredient: it
says when the person first came online after the message arrived, which C5
already joins heartbeat data to learn. **The queue is per recipient and names
no device** [author, 2026-11-19]: a message is sealed to the person
(§14.2.2), and any device proving the identity collects it. A collecting device
names the newest arrival it already holds and is served what came after, so the
node keeps no record of which device took what.

**Operator logging is a commitment, not a rule.** §1.1 returns *no enforcement
available*, so a MUST would be a wish. §15's process-and-discard extends to queue
events as an obligation in `infra-client-requirements.md`, alongside a declared
retention posture.

### 14.2 Payload confidentiality

**All messages are end-to-end encrypted to their addressed endpoint.** The
endpoint varies, and naming the cases is what keeps the rule from collapsing.

**A node that carries application traffic is an endpoint, not a relay, and the table
says so.** It cannot both insert an authenticated credential and be
unable to read what it inserts into.

**But it does not always carry it, and nothing here assumes it does.** §11.7's
default is **broker rather than proxy**: the node authenticates and hands off, and
the user connects to the service themselves. A light client runs on an ordinary
network-enabled device and makes its own outbound connections: an adaptor package
that makes the node a third-party authenticator to a service the client reaches
directly is the same SSO shape §1.3 already describes, with the infra node as an
unusual identity provider. **What a resource does is deliberately not enumerated**
(§11.4), so how it is reached must not be assumed either.

**Where the node does carry traffic across a network it uses HTTPS**
(`resource-requirements.md` §3), so the exposure is the operator's and not also
everyone's along the path. A package on the node itself is reached over a local
socket, where ordinary HTTP is sufficient because nothing is in between.

| Case | Endpoint | Who sees plaintext |
|---|---|---|
| **Leaf → leaf** | The recipient | The recipient, on any device holding its identity. **A direct message always passes the recipient's serving node** [author, 2026-11-19], which holds its ciphertext and one of the two secrets that open it (§14.2.4). Other payload takes the direct path where it can, where nobody relays, and on the fallback both serving infra nodes carry ciphertext (§12.6.3) |
| **Leaf → serving node** | The serving node | The serving node, legitimately. It is the addressed party, not a relay. Attach, heartbeat, queue operations, currency requests; a message to the patron as a person is leaf to leaf (§14.2.4.1) |
| **Leaf → resource**, hosted on the node | The resource (§11) | The resource **and its hosting node**, which parses and re-serialises the request to insert the credential (§11.0.1, `wire-format.md` §11.2). An endpoint, not a relay, and the same visibility §11.2 gives it over role and membership |
| **Leaf → resource**, brokered | The resource | **The resource alone**, and this is the default (§11.7): the node authenticates and hands off, the client connects to the service itself, and no application traffic crosses the node |
| **Leaf → resource**, proxied | The resource | The resource and the proxying node. §11.7 keeps this off the default path precisely because it makes the node a content chokepoint |

#### 14.2.1 The patron's two roles

**As a relay, the patron sees ciphertext. As an endpoint, it reads plaintext.**
Conflating these is exactly how "the patron sees everything" returns after being
designed out, so the roles are named separately and a message is one or the other.

§12.6.3 accepted the patron as a **metadata** chokepoint. §19.1.2 establishes it
must not be a **content** chokepoint. This section is where those two statements
are reconciled.

**Enforcement works here because node and requester share the state the decision turns on.** The client does not give the relay
the key. Nothing to observe, weight or attest (§1.1's diagnostic comes out
affirmative, as it does for resource access control (§11.1)).

#### 14.2.2 Store-and-forward: the sender knows the recipient, not its devices

§14.1.4 makes store-and-forward the default, because mobile clients are usually
backgrounded. **You cannot run an interactive handshake with a recipient who is
not there**, and a direct message is delivered asynchronously through the
recipient's serving node in every case [author, 2026-11-19].

**A message is sealed to the recipient, never to a device** [author,
2026-11-19]. A sender holds the recipient's card (§12.9) and nothing else: the
card says how to reach a person through one of their subnets and nothing about
the hardware they use or where it is, and **a construction that had the sender
encrypt to each of the recipient's devices would hand every sender the count of
those devices and a key per device**, which the network exists not to disclose.
Encryption to a device is the transport's, between the serving node and the
device that collects (§14.1.3), and ends there.

**So any device holding the identity reads what was sent to it**, including one
restored from the phrase after the message was sent. The cost is stated rather
than designed around: no construction gives a device restored from the identity
alone what it does not give a thief holding the identity, since the node cannot
tell the two apart. What §14.2.4 adds is that the identity alone is not enough
for anything the node no longer holds.

**The recipient's node does not learn who sent a message** [author,
2026-11-19]. A sender submits under a transport key minted for the
submission and not its identity's, and its card travels inside the seal, so
the node sees a recipient, a size and a time. **The minted key withholds the
sender's identity and not where the submission came from**: a sender that dials
the recipient's node does so from its own network address, which that node sees
as it sees any connection's, and a submission its own node makes for it is seen
by that node, which then knows whom its holder wrote to and when. The reason is the recipient's
and not only the sender's: a node that saw senders could eclipse its
subordinate selectively, holding back the mail of one correspondent or of
everyone from one subnet, and it serves few enough recipients that one
intercept of who wrote would be most of who talks to whom. **The cost is
accepted rather than designed around: the node cannot be a control point
against spam or flooding by sender.** What bounds a flood is the
per-subordinate cap (§14.1.6), which refuses new mail until the recipient
next collects, after which what was delivered is the first to go.

#### 14.2.3 The identity's encryption key, carried on its card

**§5.1's identity keys sign; they do not encrypt.** Encryption needs a KEM key,
distinct from them and bound to the identity. **The identity's encryption key is
hybrid**, X25519 with ML-KEM-768 as the transport is (§14.1.3), **derived from the
identity root** (§7.5.2.6), so every device restored from the phrase holds it and nothing
has to carry it between devices.

**It travels on the card, signed by the identity, and outside the key material**
[author, 2026-11-19]. The keyhash is taken over the signing keys
(`wire-format.md` §2.2), so an encryption key inside them would make every
existing identity a different one; as an element of its own, signed by the
identity, it is checked against the keyhash the card names and changes nothing
the keyhash already identifies.

**Within a trust horizon, it may also travel on the subject's own profile**
(`wire-format.md` §7.11 field 8). A serving node serves a `KIND_OWN` profile
carrying an encryption key only to the subject itself or to a requester within
two hops of the subject in its topology table (`infra-client-requirements.md`
§6.2), and answers `unknown` to strangers outside that horizon. Members of a
trust horizon can therefore seal direct messages to one another without first
meeting or scanning a card, while cold calls from outside the horizon still
require holding the recipient's card.

#### 14.2.4 Construction — the split seal

**Two keys open a message, and no one party holds both** [author, 2026-11-19]:
the recipient's encryption key (§14.2.3), which every device of the identity
holds, and a key its serving node generates for that recipient and holds alone.
A sender seals to both, the node keeps its half only while the message is
queued, and a device holding the identity collects the message and the node's
half together.

##### 14.2.4.1 Only a resource is reached without it

| Case | What it needs |
|---|---|
| **Leaf → patron** | The split seal, the same as any leaf. A patron is an identity: a person on devices of their own that may be offline, and one who runs no node is a light client like any other [author, 2026-11-14]. Where the patron runs a node, that node is online for the mailbox and for its own key, not as the patron |
| **Leaf → resource** | Nothing new. The resource is reached through an infra node that is online by definition (§11) |
| **Leaf → leaf** | **The split seal.** The recipient may be offline, which is the whole difficulty |

##### 14.2.4.2 The seal

**Each half is a hybrid encapsulation**, X25519 with ML-KEM-768 under the
X-Wing combiner (`wire-format.md` §7.8.1) [author, 2026-11-20]: one to the recipient's encryption
key, one to the node's key for that recipient. **The two shared secrets are
combined with the ciphertexts and both keys' identifiers**, so that the message
key needs both shared secrets and breaking either half leaves nothing. The plaintext
is sealed under the message key with an AEAD.

**The sender is authenticated inside the seal and not by a signature.** The
two encapsulations open the message, and inside it are the sender's card and a
tag keyed by a static Diffie-Hellman between the sender's sealing-authentication
key and the recipient's, an X25519 key of its own that each encryption key
carries (`wire-format.md` §2.5), checked after opening, so a
recipient who held nothing of the sender attributes a first message all the
same. It knows who sealed the message and can prove it to nobody, because it
could have computed the same tag itself. That is the arrangement the network wants of its two planes:
attestations are deliberately non-repudiable (§19), and **you should be able to
prove you met someone and not be able to prove what you said to them.**
Authentication is therefore classical where confidentiality is post-quantum,
which costs a quantum adversary's ability to forge a message as someone and not
its ability to read one.

##### 14.2.4.3 The node's key, one per recipient

**A serving node keeps a rotating key for each identity it serves** [author,
2026-11-19], signs its public half, and serves it to a sender who has walked
down to that node from the card's anchor (§12.6.1). **One per recipient and not
one per node**: a key shared across the node's subordinates would live as long
as the oldest message of whichever one connects most rarely, and keep every
other subordinate's recorded ciphertext openable for that long.

**The node holds each private key while any message sealed to it is queued, and
deletes it when the last one is removed** (§14.1.6). When a device proves the
identity on its session (§14.1.2), the node opens its own half of each queued
message and hands over the shared secret with the ciphertext, on the session the
transport already encrypts. **The node never holds the recipient's key**, so it
never holds the message key: what it keeps is ciphertext and one of two secrets.

**Rotation is the node's** (§21.1.1), under the same class as the queue's
bounds, **and ships at one day** [author, 2026-11-19]: a direct message from a
mobile device is sent over a connection that seldom lasts more than a few
hours, and much interception is as short-lived — a subverted public network, a
false cell tower — so a key that changes daily confines what one such position
records to the messages of a day, and a month of keys for each of a node's
subordinates is little to store. A rotation bounds how many messages share a
key, and deletion is still by message. **A node accepts a message sealed to
its newest key for the recipient, and to the one before only for a grace of
generous network latency after the rotation** [author, 2026-11-19] — thirty
seconds as shipped, the node's own to change — so a sealed message cannot be
replayed into the queue past its key's day. **The newest key is itself accepted
only for its day and that grace**: a key is replaced when somebody asks for one
after its day has run, so one nobody has asked after is refused from then, and
the sender refused is given its successor. A sender refused for a stale key
fetches the newest and seals again, which costs it nothing, and a recipient
remembers what it has opened under the two newest keys alone (`wire-format.md`
§7.8.1).

**A recipient that cannot attribute a message still shows it, as
unverified** [author, 2026-11-19]. Every message carries a header of the
sender's alias and keyhash, inside the seal: the alias is display only, and
the two together tell apart two senders who chose one alias wherever messages
are indexed [author, 2026-11-20]. The header is not an address: **a recipient
replies to a sender it holds as a contact, and to no other** [author,
2026-11-20], which is wanted, since a stranger's mail that cannot be answered
gives a spammer or an impostor nothing to work. And the sender's card rides on its messages to a
recipient until it has had a reply, and not after [author, 2026-11-20], so a
device that has lost what it held of a sender — one restored from the phrase,
collecting mail still queued — opens a later message it has no introduction to
check the tag against. It shows it under the alias as
unverified. A sender it holds as a contact it holds an introduction for, so
what cannot be checked is a stranger's, and a stranger is not answered.

##### 14.2.4.4 What it protects, and what it does not

- **Interception outside the node.** A ciphertext recorded on the way to the
  node, or after it, opens only with the node's half, and that is deleted with
  the message. A later theft of the identity reads nothing recorded.
- **The node.** It holds ciphertext and its own half and never the recipient's
  key, so it holds no plaintext.
- **A stolen identity reads what is still queued.** The thief proves the
  identity as any device does and collects what the node still holds, and what
  the node has removed is gone for the thief as for the owner. **This bounds the
  node's retention, not the provider's**: a snapshot below the guest holds
  ciphertext and the node's half together, and with the identity reads what it
  caught, the same boundary §14.1.6 states.
- **The signing key alone is enough for what is sealed afterwards** [author,
  2026-11-29]. Whoever holds it publishes an encryption key of their own under
  it (§14.2.3) and opens the session the node hands its half over, so they read
  a message sealed from then on with neither the encryption key nor the node's
  key taken; the rotation below is what ends it.
- **Rotation of the identity still cuts the thief off.** A node logged by someone
  holding a stolen identity keeps handing over its halves, but after the
  identity rotates (§9.0) senders seal to the new key and the old one opens
  nothing sent from then on.

##### 14.2.4.5 Blanket prefetch defeats the intent signal

**A key fetch discloses intent to message, before any message exists** (C11).
Fetching on demand therefore announces each intended conversation to the node
that serves the key.

**The two fetch classes are structurally distinct on the wire, so intent need not
be inferred.** A batch request names the population it sweeps; a single-subject
request is visibly targeted (`wire-format.md` §7.8). **Asking that fetches be
*made independent of intent* would state a property no observer could check**,
since the fact of a fetch is shared and the motive is not (§1.1).

**A node's key is not consumed by being served**, so nothing a requester fetches
depletes it, and the keys of the whole trust horizon can be fetched as a batch on
the nodes' rotation schedules. Properties follow:

- **A uniform fetch carries no information about intentions.** Everyone is fetched
  whether or not they will be messaged, the same shape as defeating access-pattern
  leakage by reading every record.
- **The timing inverts.** A refresh is driven by the nodes' rotation schedules, so
  it says when a key changed and not when anyone meant to write.

**This is the horizon's eighth job** (§15.1): prefetch scope. Outside the org the
intent signal returns, since blanket prefetch does not scale past a bounded set —
but given A2 that is the rarer case, and such traffic is relayed anyway (§12.6.3).
A single-subject fetch at send time tells the node only what it learns a moment
later when the message arrives.

##### 14.2.4.6 What is still to settle

- **The composition is not an analysed construction** [author, 2026-11-19].
  Each part is standard — the hybrid encapsulation, the combiner, the key
  derivation, the AEAD — and their combination, two encapsulations with one
  half held by a node and the sender authenticated by a static exchange, has
  had no analysis of its own. It wants one before it carries anything that
  matters.
- **Crate maturity.** §5.2's audit caveat applies here too.

---

### 14.3 Group operations, a client convention, not a protocol feature

**Group operations are an abstraction over pairwise operations**,
provided by a standard library rather than the protocol.

```
fanout_down(depth, message)   ; deliver to subordinates to the given depth
fanout_up(height, message)    ; deliver along the patron chain to the given height
```

Each expands to **independent pairwise deliveries** (§14.2), each end-to-end
encrypted to its own recipient. Nothing is atomic, nothing is ordered, and no
recipient learns who else received it unless the message says so.

**Why not a protocol-level primitive.** Group semantics at the protocol layer
would mean attempting ACID-shaped updates across a network built around extensive
caching, store-and-forward and horizon-limited propagation. It cannot support
that, and pretending otherwise would produce a primitive that fails in ways
callers cannot reason about. A library that visibly loops over pairwise sends is
honest about what the network is.

**Guarantees, stated so callers do not assume more:**

- **Best-effort delivery.** Offline recipients receive on reconnect (§14.1.4); the
  caller is not told when, or whether.
- **No atomicity.** Partial delivery is normal, not an error.
- **No ordering** between recipients, and none is recoverable (§10.3).
- **No implicit group identity.** A fanout is a set of messages, not a channel.
  Recipients cannot reply to the group.

**Depth is bounded by the horizon** (§15.1) for the same reason permission scopes
are (§11.4): beyond it, the sender does not hold the topology to enumerate
recipients.

§9.2's threshold revocation remains the one genuinely multi-party primitive, and
it is a **counting** operation over independently produced signatures rather than
a coordinated one, which is why it works here and a coordinated one would not.

### 14.4 The subnet's board

**Every subnet has one board, and every node serving the subnet carries it**
[author, 2026-11-23]. It is a standard feature of a node and not a resource:
it is on no catalog page (§11.5), behind no grant and no role, and reaching it
takes nothing but a position in the subnet. A node serves one subnet (§3.3),
so it holds one board.

**It is in the protocol because the nodes carrying a post must agree on who it
reaches** [author, 2026-11-23]: a post crosses nodes run by different people,
and the rule that decides where it stops has to be the same at each of them.
**What a post says and how a board looks are a client's.** A node carries a
post as bytes it does not read (`wire-format.md` §10.3): it reads the count
that says how far the post travels and learns who sent it from the session it
arrived on, and the signature, the thread, the date and the words are inside,
for the clients to check and show.

**It is not §14.3's fanout, and the difference is who enumerates.** A fanout
is pairwise deliveries, each sealed to its recipient, to parties the sender
can name, which bounds it at the sender's horizon. A post is handed to the
writer's serving node and carried along the tree by nodes, each working out
its own part from its own downline (§15.2.2), so it reaches members the writer
could not name. **A post is signed and not sealed** [author, 2026-11-18], so
a node holds what it carries in the clear, and what §18.1 says of a provider
beneath a node covers that node's board whole.

**A post says how far it travels, as a count each way** [author, 2026-10-27]:
`+n/-m` is `n` levels up and `m` levels down along the subnet's tree, measured
from the writer [author, 2026-11-18].

- **Down to `m`**: the writer's own subtree, to `m` levels.
- **Up to `n`**: each of the writer's ancestors to the `n`th, and each of
  those ancestors' direct subordinates, and nothing further down their
  branches.

So `+0/-0` is a note to oneself, `+0/-1` reaches the writer's direct
subordinates, and `+1/-0` the patron and the writer's siblings. **It is not the
`n`th ancestor's subtree** [author, 2026-11-18]: counting down from the highest
tier reached would fan out drastically, and the board is a practical
coordinating mechanism of dozens to low hundreds of readers per post, not a
broadcast. **Wide distribution is a patron's act**: a patron who reads a post
may post it again from where they stand with a reach of their own, and choosing
what deserves that is part of their authority and their service to the subnet.

**The band of positions a post reaches never moves; the count is read from
where the reader stands** [author, 2026-10-27]. A post written `+3/-3` is
`+2/-4` to the writer's patron and `+4/-2` to the writer's subordinates.
**Nothing on a board comes from another subnet**: a post from four tiers up is
the same subnet seen from further away.

**How far up a member may post is earned** [author, 2026-11-18], so that the
upper levels of a subnet are not filled with posts from members weakly
attached to it. Everyone may post `+2`. A member whose downline runs nodes may
post one level higher for each level down that the deepest of those nodes
stands: **two, plus the depth of the member's node-running downline** [author,
2026-11-23]. **The first node a post reaches applies it**, from its own
downline table (§15.2.2), **and a post over the cap is carried with its upward
count lowered to the cap, not refused**. **The lowered count travels with the
post and is what every other reader is shown** [author, 2026-11-24]: a post
written `+4/-2` by a member who has earned `+2` reads `+1/-3` to their patron.
**What the writer's own device shows of it is not held to that**: a node
cannot reach into the writer's client and change what was selected there
(§1.1). It is that node's view, and where the
table reads shallow the cap is lower than the member has earned and never
higher. **Nothing checks the first node's work, and nothing needs to** [author,
2026-11-23]. A node that lets its own members post further than they have
earned is either doing what its subnet does, which is beyond anyone's power to
enforce (§1.1), or is plain to the next node up: a post cannot arrive further
upstream than it belongs without the person who receives it, and who holds the
table, seeing that it has. An operator who does it marks themselves out to
their own superiors.

**Only upward reach is capped** [author, 2026-11-23]. A member's own subtree is
theirs to address at any depth, and a symmetrical cap would never bind: two
plus the depth of the node-running downline always equals or exceeds the depth
of the downline itself, no position lying more than two levels below a node
(§3.3).

**Forwarding is the node's decision, made from its downline and not per post**
[author, 2026-11-18].

- **Upward, a post always goes on** while its count allows, to the next node
  up the patron chain: each node's operator is attached to their own node, so
  every node above within reach has a reader.
- **Downward, a node sends a post to the downline nodes that serve somebody in
  reach**, members attaching to their nearest node (§12.6.1). Which nodes
  those are is the same for every post of a given depth, so a node works it
  out when its downline changes (an adoption, an ending, a node launched)
  and keeps **three lists, for one, two and three levels down**. A
  node's nearest downline nodes stand no further than three levels below it
  (§3.3), so a post reaching deeper uses the third list and carries its real
  count on.

**A post travels in two legs, and each copy is on one of them** [author,
2026-11-23]. The copy going up reaches the writer's ancestors and their direct
subordinates and nothing below those; the copies going down stay in the
writer's subtree. One count re-expressed at each step would not keep the two
apart: `+3/-3` read as `+2/-4` at the patron would send the post four levels
down the patron's whole subtree, into the siblings' branches. **A node
delivers a post once to each member it serves whose position is in the band,
and forwards nothing it has already carried**, which it tells by the hash of
the post's bytes.

**A node keeps what it carries in a first-in-first-out queue bounded by
storage and not by time** [author, 2026-11-18], and numbers each post as it
stores it, so that a client that was away asks for everything after the last
number it holds [author, 2026-11-23]. **A client keeps a pool per subnet**,
bounded the same way, and drops the oldest first by the post's own date, since
it reads posts and a node counts arrivals. **What is unread is the client's to
know** [author, 2026-11-23]: it holds the pool and knows what it has shown, and
a node never learns that a post was read.

**Delivery is best-effort**, as topology's is (`wire-format.md` §10.1.3): no
acknowledgement and no retry, and a post a member missed is in its node's
queue at the next asking or has fallen out of it. **A member attached to a
sibling's node while their own is away is carried by it as far as it can**
[author, 2026-11-24]: the posts that reach that node anyway and are theirs,
and their own posts as far as that node is able to send them on, with no
catch-up queue kept on their node's behalf, so posts missed before failing over
wait until their own node returns. Where a member instead fails over to a
grandpatron node, that node already sits on their patron chain and its own queue
and band calculation cover its downline as usual. Neither failover mode makes any
promise of service or of reliability for a board's content.

**A post is not a transaction and enters no archive** [author, 2026-10-28]. A
board persists what is not a record of anything, and the protocol's
persistence is archives of records (§10); the queue and the pools are all the
keeping there is.

---

## 15. Propagation, horizons, and the rootward memo

Seven message classes with different reach and different persistence — point-to-point
attestation is separated from ordinary attestation because its audience is one party,
not the usual participants-patrons-witnesses set:

| Class | Contents | Reach | Persistence |
|---|---|---|---|
| **Topology** | adoption (incl. rotation and former transfer, §9.0), departure, disavowal, peering, node endpoint records (`wire-format.md` §7.6). **Resource registration is NOT in this class**, and is not a transaction at all — a signed entry goes to the hosting node and is answered on request, never propagated (§11.5) | **horizon** as the full transaction; **ancestors** as a memo only (§15.2) | stored within horizon, folded into aggregate state beyond |
| **Catalog** | resource registrations (§11.5) | **the hosting node alone**, answered on request | **current state only, and not archived** (§10): the host holds what it serves now, replaces it on re-registration, and keeps no history. Never propagated, and no copy exists to reconcile |
| **Attestation** | presence records (§8.1), verifier responses, other trust-bearing transactions | **pull, not push** | stored by participants, their patrons, and witnesses; fetched on demand by evaluators |
| **Attestation, point-to-point** | abuse reports (§11.6) | delivered to the addressed party only, never broadcast | stored by the resource owner alone. **Not** by patrons or witnesses, an abuse report is a private complaint, and giving it the generic attestation audience would make it the public accusation §6.2.2 declines to build |
| **Liveness / routing state** | heartbeats, route updates | horizon | **process and discard.** Keep the table, not the update history (as BGP keeps the RIB) |
| **Payload** | application data | point-to-point | **endpoints only.** Relaying infra nodes carry ciphertext they cannot read (§14.2). A patron sees plaintext only when it is itself the addressed endpoint |
| **Board** | posts on a subnet's board (§14.4) | **the band each post names**, along the subnet's tree and never out of it, carried node to node | a storage-bounded queue at each node that carried it and a pool at each client that read it; **signed, not sealed**, so a node holds it in the clear |

**Propagation patterns are orthogonal to classes.** A message class says *what
reach* is appropriate; a pattern says *how* that reach is achieved. Three patterns
are in use:
- **Flood-within-horizon.** The default for topology. Encoded at
  `wire-format.md` §10.1: forward if and only if you stored it, duplicate-suppressed
  by `txid`, with no hop count and no acknowledgement.
- **Rootward memo.** A minified record of a membership change travels up the patron
  chain to its subnet's root (§15.2). This is what *ancestors* means in the table
  above, and it is the only thing that leaves the horizon.
- **Push near, redirect far.** The *delta* is pushed within horizon, where
  neighbours need it to keep routing; beyond the horizon the *state* is pulled on
  contact, via a currency-attestation query addressed using the anchor and path the
  introduction already carries. **Callers learn whether an identity is currently
  attested, and nothing about one that is not.** Used by key rotation
  (§9.0.2); a locator change beyond the horizon is **not** redirected and the
  stale holder re-resolves or is re-introduced (§12.3 Case 2). This is what lets
  rotation propagate like control despite being attestation-derived, without a
  class of its own, and it keeps standing assertions off the control plane entirely.

**Attestation is pull, and solicitation is made visible rather than mandated.**

You cannot stop a stranger from sending packets. What the protocol can do is make
unsolicited delivery *recognisable*: **an attestation delivery MUST carry the
request nonce generated by the evaluator that asked for it.** That is checkable
from the evidence, a recipient can see whether a delivery answers a request it
made, so it is a genuine MUST. Deliveries without a matching nonce are visibly
unsolicited and may be dropped, stored unweighted, or counted against the sender,
all at local discretion.

The reference client pulls, and does not push attestations.

This is the single biggest scaling decision in the design. Flooding makes
backbone traffic grow with total network activity; request-bound delivery makes
it grow with evaluation demand, which is expected to be occasional. The class
table below names attestation's present contents rather than defining it.

**That expectation is a constraint on implementations, not a prediction about
users.** A client that background-scores its neighbourhood, prefetches trust for
contacts it might meet, or runs periodic audits would invert the property and
make attestation traffic grow with population rather than with dealings. The
reference client must not do this, and a network of clients that do would need a
different propagation design.

### 15.1 Horizon parameters

**A horizon is a scope, not a shared region.** Each node's is centred on itself,
so **no two nodes with different positions have the same one**: my walk differs from
my subordinates' and from my patron's. There is no shared trust state anywhere in
this design, and *"inside the horizon"* means *inside mine*.

**Siblings are the case that shows the distinction.** They occupy the same position,
so their scopes coincide exactly, **and their trust pictures still differ**, because
each has its own history with users outside the subtree. Same scope, different
content. **A node's total trust picture is unique to it**; there is no tree-level
trust state for it to be a view of.

**A horizon is every node within a two-edge walk of you**, over adoption and sibling
edges. That is the whole definition; everything below is consequence.

| Distance | Who | At f = 10 |
|---|---|---|
| 0 | you | 1 |
| 1 | your patron, your subordinates, your siblings | 20 |
| 2 | your grandpatron, your patron's siblings, your grand-subordinates, your nephews | 200 |
| | | **221** |

**Sibling edges are what make this the right walk**, and they are not an addition to
the tree: siblings replicate each other, authorised implicitly by the patron's
adoption transaction (§3.4). Over adoption edges alone the same walk yields 122 and
drops both your patron's siblings and your nephews — the two groups the region exists
to include. **Peering edges do not count** (§6.3): a peering edge is ungoverned and
carries none of the subnet's authority, so it contributes flow without conferring
scope.

**Why two edges, and not one or three.** A patron's direct subordinates are a team it
built and maintains, with specialisation and balance in who does what. You need some
access to the complementary functions your patron's siblings are responsible for, and
you reach that part of the operation by dealing with **the node responsible for it at
the level where its graph intersects yours**, not by addressing the people working
under them. Two edges is exactly the reach that gives you the responsible party and
stops short of their staff. **Each generation offers a capability set to the
generation below it**: your patron's generation collectively serves you and your
siblings, and you and your siblings collectively serve the hundred nodes below you.

**Cousins are not excluded by a rule.** They are three edges away, as are nephews'
children and great-grandchildren, and nobody was tempted to write a rule excluding
those. Reaching cousins would make **the choice of patron meaningless** in shaping
what you see and who you deal with, which is the thing a third edge would cost.

**Membership is mutual, because graph distance is.** If you are in my horizon I am in
yours, with no rule required and none possible to get wrong, which is the practical
argument for defining the region by a walk rather than tier by tier. An enumeration
has to state the up-rules and the down-rules separately, and nothing forces them to
mirror; a walk cannot fail to. Every node you can see can therefore grant to you, and
§11.2's gate — access only within *"the region the owner's policy can evaluate"* —
never has to arbitrate a one-sided case.

- **h = 2.** Full topology storage — the 221-node horizon above, of which 110 are
  the node's own downline
- **h = 3.** Process-and-discard (~1,110 nodes of downline)

Control gossip volume scales as f^h, so fanout and horizon are coupled: any
increase in one must be paid for in the other.

**The horizon carries eight jobs**, and they move together if *h* changes:

| Job | Section |
|---|---|
| Topology storage and gossip volume | §15.1 |
| **Topology forwarding reach** | `wire-format.md` §10.1 — a node forwards what it stores, so `h_store` *is* the flood boundary |
| Permission scope evaluability | §11.4 |
| Fanout depth for group operations | §14.3 |
| Catalog **query** range | §11.5 — the nodes a client asks. The catalog is answered on request and never propagates, so this is a range of *asking*, not of replication |
| **Direct payload path eligibility** | §12.6.3 |
| **Resource access eligibility** | §11.2 — membership in the owner's trust horizon gates all resource access |
| **Node-key prefetch scope** | §14.2.4.5 — the serving nodes' keys for everyone in the horizon are fetched as a batch, so that fetching carries no intent signal |

Each was adopted independently and for its own reason, which is some evidence the
horizon is the right primitive, a boundary that keeps turning out to be the
natural one usually is. **But it also means *h* is now the most over-loaded
parameter in the design**, and a change to it for one reason silently moves seven
other things. Anyone proposing to tune *h* should be shown this table.

#### 15.1.1 What a participant keeps of its own horizon

**A participant holds enough of its horizon to resolve every node in it
directly** [author, 2026-09-13], for two jobs it must do without asking anyone:
route around a patron that is not answering, and calculate trust distance. Routing
around an unavailable patron is the case that settles it: a participant that had
to ask its patron for the region's shape could not do that job at the one moment
it is needed.

**The propagated version is always the system of record** [author]. What a
participant keeps is a copy of what its patron infrastructure provided, and on
any disagreement the propagated version wins and the local copy is rewritten.
That is what keeps §15.1's "no shared trust state" true while a copy exists:
this is not a second authority, it is one party's cache of another's
propagation, and it is never presented as more than that.

**The copy is materialised, not recomputed** [author]. The derived shape is a
function of the transactions a participant has accepted, and recomputing it
means replaying all of them; **the whole transaction history must not be
replayed on every wake** [author]. A light client woken by a doorbell (§14.1.5)
is the case that names the cost, and it is the same fold on a node that
restarts. So the derived state is stored as derived state, beside the record of
which transactions produced it.

**The derived copy is the state, not a cache of one** [author, 2026-09-23].
A party evaluates a transaction it is not itself a party to and keeps its
effect — the topology, the counterparties, what it makes of their trust — and
not the act, which lives in the archives of the parties to it
(`infra-client-requirements.md` §4.3). So the fold has no input to be run
again from: what is kept alongside the copy is the set of identifiers it
folded, which is enough to say whether the copy still accounts for what was
accepted and not enough to reconstruct it.

**A node keeps one thing more** [author, 2026-11-25]. For each relationship in
its horizon, out to two hops, it keeps the record in force: the most recent
adoption, or the departure or disavowal that ended it in that adoption's place,
for as long as either party to it is within that horizon; and the most recent
peering between two identities either of whom is
(`infra-client-requirements.md` §4.3). That is proof of the current
state of every identity in its horizon, at the smallest archive that gives it.
**It is not the fold's input**: the table is still the reference, and a copy the
node discards is repaired as the next paragraph has it, never folded again from
these.

**A materialised copy carries enough to say whether it is still current**, and
is discarded whole when it cannot. **The honest failure is then repair rather
than replay**: a party whose copy cannot account for what it accepted asks its
neighbours, which `wire-format.md` §10.1.3 makes a replay of the same frames,
and fetches what it needs from the parties themselves (§10), which is slower
than a fold and, like a fold, never a
wrong answer. Nothing here fixes how the copy or its watermark is encoded,
which is local storage and no counterparty's business.

### 15.2 The rootward memo

**Full transactions flood within the horizon; a minified memo of every membership
change travels up the patron chain to its subnet's root.** That is
what *ancestors* means in §15's class table, and the memo is the only topology
object that leaves the horizon. Encoding: `wire-format.md` §10.2.

**A memo is a patron's statement about one of its own subordinate slots**: it names
the patron, the patron's position, which slot, when, and who is in it: with an empty
slot meaning a departure or a disavowal. It carries no address, **and no reason**: why
a patron disavowed someone is in-horizon state and stays there.

**Or about itself: that it runs a node** [author, 2026-11-23]. The same memo,
naming the patron's own position in place of a slot, says the member there is
served from a node of their own. The memos that detect a cycle are also what tell a subnet how its routable shape
has changed, and one table serves both (§15.2.2). **It still carries no
address** [author, 2026-11-24]: where the node answers is its endpoint record's
to say, which stays in the horizon (`wire-format.md` §7.6). The locator was
designed so that neither an anchor nor an endpoint holds the addresses of the
nodes between them, and a path is walked down by relative position (§12.6.1).

**Every field is one the patron has authority over.** Nothing in a memo comes from a
party that did not sign the transaction behind it, which is what lets a disavowal
produce a memo like any other: the subordinate neither signs it nor contributes to
it, because it reached the subtree on the patron's authority and ceases to exist from
the subtree's point of view when that authority is withdrawn.

**Restricted to membership operations and to who runs a node, and the restriction
is load-bearing.**
Adoption, departure and disavowal travel rootward, and a node's launch with
them; **peering does not.** The
memo summarises only changes to the membership slots this chain governs; a
relationship formed outside its authority is not its business to summarise. A peering
record names each peer by network point, ASN and zone where it runs an instance
and by locator otherwise (§6.3), and C8 maps that composition to a natural
person. A memo carries keys and positions, so
an ancestor accumulating them holds structure and no routable or identifying
information, and adding peering for symmetry would silently remove that property.
**It is a constraint on what may travel rootward, not a scoping convenience.**

**A memo never leaves its subnet.** Its locator says which subnet (§13.8) and its
anchor is the root rootward travel terminates at. That is what keeps the mechanism clear of §3.1.1:
nothing compares a node's binding in one subnet against its binding in another, and
no node adjudicates between them.

**What it buys.** Cycle prevention for the partial-information case (§6.2.5), and
detection of a node held at two positions within one subnet. Both are *detection*;
neither adjudicates. A node that detects a conflict confirms it against its own
records before acting — never by fetching, which `wire-format.md` §10.2.3 shows
would be unperformable for exactly the distant cycles the memo exists to catch,
and unnecessary because the detector is never a stranger to the transaction. What
it then does is bounded by what it has authority
over — a patron may disavow its own subordinate and nothing more (§1.1, §6.2.2).

#### 15.2.1 The memo table, and what an ancestor comes to hold

**A node may accumulate the memos passing through it into a table of slot →
occupant.** Every memo from below traverses it, so the table's coverage is the node's
**whole subtree** rather than its horizon, and read the other way, by occupant, it
answers whether a node is held in two places at once.

**It is a RIB.** §15's liveness class already sets the rule: keep the table, not the
update history, so no new retention question arises.

**The table is optional and detection degrades gracefully.** §12.6.1 fixes required
state at parent plus ≤f children and calls anything beyond it an optimisation above
the floor. A tier keeping no table loses latency, not detection: the memo continues
upward and a tier that does keep one catches the conflict, at worst the root. **No
tier is load-bearing**, which is what makes it safe to specify without requiring.

**Two consequences worth stating rather than discovering.**

**First, a root comes to hold a key→position index for its subnet**, which is the
object §12.4 rejects, bounded to a subtree. §12.4 amends accordingly. The
disclosure *content* is unchanged — §12.1 already has a locator disclosing patron,
depth and subtree to anyone you introduce yourself to. What changes is that an
ancestor **stops needing the introduction**.

**That scope is accepted, and the reason is social rather than technical.** Trust is
bounded by the two-edge horizon, but **joining one subnet rather than another is a choice
to be visible to that subnet** — a company, a club, a party. Structural visibility to
the thing you joined is what joining means. The property that is defended is that
this stops at the subnet boundary, which §3.1.1 guarantees by construction.

**Second, the required state and the incentivised state diverge.** At the root of a
large subnet the table *is* a map of the subnet, which is exactly what §12.6.1 says a
node must never be *required* to hold. Permitted-but-incentivised is how such floors
erode, and an implementer reading §12.6.1 alone will not see it coming.

**The capability is directional, and worth naming as such.** Only ancestors
accumulate a table, so upper tiers hold a lookup lower tiers structurally cannot.
That is not authority — nothing in a table lets a root compel anything, and §9.2
withdrew the mechanism that would have, but it is asymmetric visibility in a design
whose §1 rests on there being *no one standing above the participants to appeal to*.
Registered as P35.

#### 15.2.2 The downline table

**A node keeps the shape of its downline: which positions beneath it are
filled, and which of them run a node** [author, 2026-11-18]. One entry for each
member below it, keyed by the path of slot indices from the node down to that
member, holding the slots filled beneath that member and whether the member
runs a node. **It holds no identities and no memos**: a position is a path, and
who stands at it is not recorded. It is kept across a restart.

**It is required, and it meets §12.6.1** [author, 2026-11-23]. What §12.6.1
refuses is requiring a node to hold a map of who lives beneath it, and this
holds where and not who. §15.2.1's memo table, which holds occupants, stays
optional.

**It is filled from what the node already receives** [author, 2026-11-23].
Within the node's own horizon, from the topology it stores (§15.1): the
adoptions and endings, and the endpoint records that say who runs a node
(`wire-format.md` §7.6). Deeper, from the memos that pass through it (§15.2):
a memo filling a slot adds the position, and a memo emptying one removes it
**and every position beneath it**, the subtree having left with its head. So
the depth it shows moves both ways, and nothing travels to build it but the
memo (`wire-format.md` §10.2.5).

**Who runs a node is in the table at every depth** [author, 2026-11-23]. An
entry lists its member's filled slots and, beside them, one mark that is no
slot: *node actual*, the member being served from a node of their own. So
`3[0, 2, 5, n]` is the subordinate in slot 3, with subordinates in slots 0, 2
and 5, running a node, and `3,5,9[]` a great-grandsubordinate with nobody
beneath them and no node. A node says it of itself by memo when it launches
(§15.2), and every member in the two light levels beneath a node has an entry
of their own, the node that serves them sending the memos their changes are
owed. So the table shows a node actual for every node and an empty entry for
every light member with nobody beneath them.

**Where it is wrong it mostly reads shallow.** Memos are best-effort, and a subtree
carried in whole by a re-adoption sends none until it next changes [author,
2026-11-18]. What reads it is priced for that: a board's cap comes out lower
than was earned (§14.4), and a post still reaches everyone the table shows.
**False paths and blind spots are expected** [author, 2026-11-24]: a node that
closed without saying so stays marked until its position empties, and a post
sent toward it reaches nobody there. The table is a working picture of a
downline and is not kept exact.
**And it is built from hints**: a memo is unsigned (`wire-format.md` §10.2.3),
so a node below can make its own branch look deeper than it is, which buys
that branch a longer reach up a board and nothing else. Nothing is cut,
refused or disavowed on this table's word.

**It is the node's own state and not the board's** [author, 2026-11-23]. The
board is the first thing to read it, for a member's reach upward and for the
three lists a post is forwarded by (§14.4).

#### 15.2.3 The local map

**A node may also keep what its lookups show of the rest of its subnet** [author,
2026-11-27]: the positions outside its own downline it has seen filled, and
which of them it has seen run a node, from the subnet's anchor down and in the
downline table's shape. **It is a passive read**: it is built from the replies
to the resolutions the node drives for the clients it serves
(`wire-format.md` §7.7.1), and nothing is asked or sent for it.

**Each reply says something of the positions along its path.** A referral says
that a node runs where its next hop stands and that every position down to
there is filled. A serving answer says that one runs at the serving node's
position, that every position down to the subject is filled, and that nobody
between the serving node and the subject runs one, the serving node being the
subject's nearest infrastructure ancestor (§12.6.1). So a node seen running is
marked, and one whose position a later answer shows served from above loses
the mark. A failure places nothing, its code not saying at which index the
path stopped.

**It holds positions and no identities**, as the downline table does, and only
in the node's own subnet: a lookup under another anchor is not kept. It adds
nothing to what P26 already discloses, the serving node knowing whom a client
wants to find, and it keeps less than that: where infrastructure stood on the
way, and not who asked or for whom.

**None of it lies beneath the node.** A lookup into the node's own downline is
answered from its own records and followed onward by the client
(`infra-client-requirements.md` §4.2, `light-client-requirements.md` §4), so
no reply about a position beneath the node comes back to it, and the downline
table is filled by its records and the memos alone (§15.2.2).

**It is assumed to have blind spots and to hold what is no longer so** [author,
2026-11-27]. It sees only the paths looked up through it, as they stood when
they were, on the word of replies that are unsigned (`wire-format.md` §7.7.3).
**Resolution does not read it** [author, 2026-11-27]: the network's address
resolution runs as §12.6.1 and `wire-format.md` §7.7 have it, without reference
to this map or to the downline table.

---

## 16. Trust model

### 16.1 Principle
Each node computes its own trust for every known node from the transactions it
observes, using the reference algorithm or a variant tuned to its application or
group norms. Trust fans out from a user's closest and best-attested connections;
a distant high-volume cluster is weighted only to the degree that it transacts
with users well-attested from *that user's* point of view.

**On joining a new tree, the archive can be scanned by the new patron and compared
against the identities that patron already knows of**: its own, not the tree's
(§15.1). **Transactions with unknown counterparties can be
ignored; those where the counterparty is known can contribute to the user's initial
trust state.**

**Stated permissively because nothing enforces it.** How a patron weighs a presented
archive is local policy (§1.1), and this is the shape the design expects rather than
a rule it imposes. **What it describes is how a joining member comes to have any
standing at all** in a subnet where nobody has met them.

**A patron following it weighs the intersection and nothing else** — records naming
unknown identities are not weighed less, they are not weighed. That is what makes
fabricated history worthless rather than merely discounted.

**This is the structural answer to fabricated history.** A manufactured
counterparty is unknown to the evaluator by construction, so records naming it fall
outside the intersection and contribute nothing. **An attacker cannot add to the
intersection without compromising someone the evaluator already trusts**: at which
point the fabrication is not what bought the access. Volume is irrelevant: a
thousand invented meetings and none intersect.

**So an archive answers specific questions rather than supplying a score.** *"You
say you were active in the Portland chapter; prove it"* is answered by records with
Portland people, and by nothing else. **The valuable evaluation is discontinuous and
local**, and how an adopter weighs what it finds is theirs: outside this
specification.

**What the protocol supplies is the sampling floor.** Verifier selection asks a
recognition-selected sample of prior counterparties to confirm a subject is who
they say (§8.1.2).
That is an anti-impersonation check, not the evaluation.

**The floor is holder-relative in what it proves, not only in what it checks.**
Candidate eligibility is structural — `wire-format.md` §5.4 admits a prior
counterparty when the record is canonical and its signatures verify, and nothing
weighs it, so volume worthless to an evaluator is **not** worthless to selection. A
subject who manufactures counterparties owns the population their own verifiers are
drawn from. What answers this is that **the party who selects is the party at risk**:
§8.1.2 has each participant select the other's verifiers, so the counterparty
enumerates that candidate set in order to choose from it and sees who is in it. A
sample drawn wholly from identities the selector has never heard of returns `match`
from strangers, which is worth what any fabricated history is worth to them —
nothing. The intersection argument governs the sample too — with selection by
recognition it *is* the selection rule (§8.1.2), and `wire-format.md` §5.7 states
the same property at evaluation time: weight comes from recognising responders,
so it is holder-relative all the way down.

**Credibility is constructive and partitioned by domain.** You start at zero in
every subnet and build by engaging there. There is no universal permanent record and
no cross-domain enforcement, so a subject appearing in a new subnet with no history
is a stranger rather than someone concealing one.

**This is why presenting a sparse archive is not an attack.** There is no quantity
being understated — an evaluator with a specific question either finds records
answering it or does not. **Volume proves nothing to an evaluator, so manufacturing
volume gains no standing**, and a subject who forks their archive has divided what
they can demonstrate rather than concealed a total. What manufactured volume *does*
buy is the candidate population above, and it buys it from the one party placed to
notice.

Trust rules are deliberately **not inherent to the network structure.** This is
an intended locus of adaptation and evolutionary pressure.

### 16.2 The reference metric must be flow-based

**Finding:** distance-decay metrics are exploitable, and at a plausible-looking
tuning an attacker's fake subtree outweighs an honest node ~19,500 to one.

For weight = λ^distance, the total weight of an attacker's fake subtree is
λ^D · Σ(fλ)^k, which **diverges unless fλ < 1**. At a plausible-sounding
λ = 0.5 with f = 10 and a depth-6 fake subtree, the attacker's mass sums to
~19,500× the weight of one honest node at the same distance, the attacker
saturates the metric, and deeper is always better for them. At λ = 0.05 the
series converges to ~2 and the whole million-node subtree is worth at most twice
a single node.

**λ < 1/f is a soundness condition, not a protocol mandate.** Trust policy is
expressly local and pluggable (§16.1), so the spec cannot compel a foreign
implementation's choice of λ.

**And it is necessary, not sufficient** [author, 2026-09-08]. The series above
counts an attacker's fake *subtree*, where branching is bounded by f, but f
bounds subordinates, and §16.2.1's trust graph also carries proof-of-presence
and peering edges, which "to any party other than the two the edge joins ...
carry trust by the same rules". **Acquaintance degree has no bound and is not
meant to have one**: meeting widely is what the network is for. So effective
branching in the graph a decay policy actually runs on is not f, and λ = 0.095
satisfies λ < 1/f = 0.1 while diverging at branching 11. **No f-only
convergence guarantee is available for the full trust graph**, and none is
claimed here. The flow metric does not rest on this argument; it is the
alternative to it, which is why the reference metric is flow-based and this
section is a warning about the metric it is not.

**Nothing publishes a policy, and nothing should.** A node's account of its own
policy is unverifiable, so a positive claim is exactly what an attacker would assert
and a mechanism carrying one would invite the mental model this design rejects —
that trust is a global quantity somebody can certify. **Per-observer trust means no
party ever consumes another's trust computation** (§16.1): a resource consumes its
own owner's access decision, and evidence is pulled and evaluated locally. There is
no consumer for a published policy.

**The soundness condition, stated as a fact rather than a rule:** a distance-decay
metric whose per-hop decay is not steeper than the reciprocal of the fanout
**diverges**, and is therefore exploitable by a deep fake subtree. That is a
property of the arithmetic, true whether or not anyone is instructed to avoid it.

**Stating it as a requirement would be a category error.** A MUST aimed at a
foreign implementation's private policy choice, which §16.1 puts beyond reach.

Note also that if fanout ever becomes variable, every deployed decay-based metric
silently becomes unsound — another reason the flow metric, which is independent of
*f*, is the reference choice.

**Better: max-flow / min-cut.** Every path into a subtree passes through its
root, so a subtree has vertex connectivity 1 to the rest of the graph. Under a
capacity-limited flow metric the entire subtree inherits at most what flows
through that one vertex, regardless of how many nodes it contains. Attack cost
becomes a function of the number of edges from honest nodes into the attacker's
region, not the size of the region. See **Raph Levien's Advogato attack-resistant
trust metrics.** It maps onto this structure closely. It is
also **independent of f**, which frees fanout to be chosen on social and
plumbing grounds.

**Setwise conservation is normative for the reference metric** [author,
2026-09-03]: for an observer and **any set** of identities separated from it
by a cut, the identities' *simultaneously usable* standing totals at most the
cut's capacity — one computation, shared capacity, which is the Advogato shape
above. This is not a restatement of the per-identity bound: independent
per-target evaluations each bounded by the cut would let the same capacity
count once per identity, and an operator minting identities behind a fixed
boundary would grow aggregate entitlement with population: exactly what "the
entire subtree inherits at most what flows through that one vertex" is
claiming cannot happen. §18.4's Potemkin acceptance rests on the aggregate
reading, so the aggregate reading is the specified one.

**And it is a property of one computation** [author, 2026-09-08]: an observer
computes standing on demand from its own graph, and nothing here is a retained
entitlement, so there is no allocation carried from one evaluation to the next.
The bound holds for the set an evaluation scores, which is the only set whose
standing is simultaneously usable.

**And it is inherited only by a consumer that scores identities past a cut, in
one computation** [author, 2026-09-08]. §11.4's role table scores trust horizon
members and nobody else — `resource-requirements.md` §7.1.1 makes membership the
gate every predicate sits behind, and inside the horizon there is nothing for
a flow bound to ration (§16.2.1). So its materialised rows, re-scored one member
at a time, spend no cut, and the table neither inherits this bound nor needs
it. What turns an identity outside the horizon into a member is adoption, which
§6.1.1 prices in presence per identity (§17.3), not in flow; a consumer that
did retain standing scored past a cut would be one whose policy does not
respect the bound, which is §16.4's attack surface and not this rule's.

#### 16.2.1 What counts as an edge in the reference graph

**Stated because a metric is only as good as the graph it runs on**
[author, 2026-09-04]. The min-cut bound is a fact about whatever graph the
evaluator builds, so two implementations building different graphs from the
same evidence get different answers while both computing max-flow
correctly. Three sources of standing exist and they enter differently.

- **Adoption edges — the routing and authority hierarchy.** These carry
  trust, and together with sibling edges are what scope is built from
  (§15.1). **A sibling edge is an abstraction of graph-distance in the
  patronage hierarchy, not an edge in the trust graph** [author,
  2026-09-04]. Siblings are authorised implicitly by the patron's adoption
  transaction rather than by one of their own (§3.4), and they add no
  capacity. Reading them as capacity edges would mint f(f−1) of them out of
  f adoptions.
- **Proof-of-presence and peering edges — an acquaintance graph orthogonal
  to that hierarchy.** Neither confers subnet scope or resource access
  (§6.3, §11.2), and **to any party other than the two the edge joins, both
  carry trust by the same rules**: a peering edge is an acquaintance edge
  from outside the subnet, not a lesser kind of one. **There is no ratio
  between the two kinds, set or unset**; they are the same kind, evaluated
  in the same graph (§16.3). What an acquaintance edge is worth at a given
  distance remains policy, as every capacity here does.
- **Archive transactions are not standing edges.** An archive is for the
  node's own reference and for **adoption-time review** (§16.7): a
  prospective patron walks what it is shown, **counts only transactions
  whose other participant it already recognises**, and **weights each by the
  flow its own graph can push to that recognised participant** — veracity
  implied by the metric rather than asserted by the presenter. Unrecognised
  transactions contribute nothing, which is §16.1's rule applied to
  portable history: fabricated volume is worthless unless it intersects
  identities the evaluator already holds. **A reviewed archive informs the
  initial trust state; it does not install permanent capacity edges an
  evaluator must carry afterwards.**

**Parallel edges collapse: capacity belongs to the pair, not to the count of
relationships between them** [author, 2026-09-05]. Two parties joined by more
than one relationship, and since §6.1.1 that is the ordinary case, every
patron and subordinate being PoP counterparties too, every pair of peers
likewise — contribute **one** edge to an evaluator's graph, not one per
relationship.

**The reason is that the alternative is farmable.** Capacity summed over
relationship instances is capacity two parties can mint by repeating
themselves: meet again, add an edge; peer as well as meet, add another; be
adopted by somebody you have met, and the hierarchy and the acquaintance graph
each contribute. None of that is new evidence about anybody. **A second meeting
with the same person tells an evaluator what the first one did**, and a metric
that pays for it is paying for repetition rather than for reach.

**So the graph is over pairs.** An evaluator building it asks, for each pair it
can see, whether *any* relationship joins them and what that is worth at their
distance — never how many. This is also why §16.2.1's three sources can enter
differently without stacking: they are three *sources* of one edge, not three
edges.

**Why this ordering matters to the bound.** If archive evidence created
edges on presentation, an attacker's region could enlarge its own cut by
presenting history; because the evaluator admits only what it already
recognises, and prices even that by its own flow, the cut stays a property
of the evaluator's graph rather than of the presenter's claims.

**The trust landscape: you are the origin, and your horizon is one step
out** [author, 2026-09-04]. Distance in this metric is not hops in the
graph. **Hierarchical edges are unthrottled out to the two-edge
patron/sibling horizon** — inside it you hold the topology and the direct
evidence (§15.1), so the flow metric is not what is doing the work, **and
beyond that horizon is where trust becomes throttled by the metric.** The
distance function that follows:

- **Distance 0 is you alone.**
- **Distance 1 is your whole trust horizon, collapsed into one step** —
  every node in the two-edge patron/sibling ball is the same distance from
  you, near or far within it — **together with anyone you have met
  yourself**: a proof-of-presence counterparty or a peer, whether or not
  they are in the horizon.
- **Distance 2 is one step further**: a node outside your horizon that is
  one edge from a horizon member, or from one of your own counterparties.
  **And so on outward.**

So your patron's sibling is at distance 1 (they are in your horizon) while
*their* proof-of-presence counterparty is at distance 2 (outside your
horizon, one edge from someone at 1). **The horizon flattens; the world
past it does not.**

**The horizon is collapsed to a single edge, and this is structural rather
than a discount** [author, 2026-09-04]. **In-horizon edges are collapsed to
one edge** — distance 0 to distance 1, because *"nodes within each other's
horizons are always aware of each other, capable of point-to-point
communications. Even for a secondary patronage relation (two edges on the
hierarchy graph), there is a direct relationship that justifies collapsing
this distance."* **The distance from a node to the edge of its trust
horizon is 1.** So an evaluator's graph holds one edge to each horizon
member and **the horizon's internal topology is not part of the flow graph
at all**; there is no chain of in-horizon edges for flow to squeeze
through, which is the same fact as throttling beginning only beyond the
horizon, stated as graph construction instead of as capacity.

**Building it any other way changes the answers, not merely the
presentation**, in two ways worth naming because both look like working
implementations. An uncollapsed graph lets an *in-horizon* edge decide the
flow bound for a region beyond the horizon, so the bound measures a
throttle this section says does not exist. And ranking candidates by hops
in that graph re-grades the inside of the horizon, so two candidates at
distance 2 are separated by how deep in the horizon their route happened to
enter. **Hops in the collapsed graph are the landscape distance**, which is
why the collapse is the whole of the fix rather than the first half of it.

**Two mechanisms answering two questions, which is why the horizon is both
a boundary and a distance** [author, 2026-09-04]. The hierarchy governs
what it governs — resources, routing, some countersigning, and **the trust
horizon is the reach of that effect**: membership is a *privileged position
for hierarchy-specific operations*, and it is that privilege §11.2's scope
and §6.4's countersigning consume. **The flow metric answers a different
question entirely — generic trust**: does this user exist, are they a real
person, are they who they say they are. For *that* question every horizon
member is simply at distance 1, no nearer than someone you met yourself.

**So a node inside the horizon is unthrottled not because the metric rates
it highly, but because the metric is not what is being asked there.** You
hold the topology and the direct evidence inside your horizon (§15.1), and
the hierarchy-specific privileges are decided by position rather than by
flow. Past the horizon the generic question is the only one left, and the
metric is what answers it, which is why *that* is exactly where throttling
begins.

**What the horizon's exemption actually rests on is participation, not
proximity** [author, 2026-09-04]: *you trust the integrity of the local
subnet you participate in; outsiders do not.* Your horizon members are
covered by the same structure that covers you: the countersignatures you
can check (§6.4), the topology that floods to you (§15.1), the
acknowledgements your position lets you verify, and you rely on it
because you are inside it. **That reliance is first-person and does not
travel.** To an observer outside your subnet, your horizon members are
ordinary nodes at whatever distance the metric puts them, carrying no
exemption whatever; the exemption exists *in its own members' views and
nobody else's*, which is §16.1's per-observer rule showing up exactly
where it should.

**Distance is not the only ordering, and equal distance is not
interchangeability.** §16.1 weighs a connection by being *closest **and**
best-attested*, and attestation is a separate axis this landscape does not
carry: a counterparty you have **met** and a horizon member you have
**not** sit at the same distance 1 for generic trust while remaining
different security facts everywhere attestation is what is being asked.
Verifier selection ranks the met candidate first for exactly that reason
(§8.1.2), and `selection_basis` encodes the two separately rather than
folding them (`wire-format.md` §5.5). **A landscape distance answers "how
far", never "how well attested"** — reading equal distance as equal standing
would fold two different security facts into one. **Every adoption carries
evidence** (§6.1.1), so the question is never whether an edge is attested but
what attests it, and having met somebody is not the same fact as sharing a
position with them.

**Beyond the horizon, trust flows equally over the hierarchical and the
proof-of-presence/peering graphs** [author, 2026-09-04]. The edge kinds are
not weighted against each other out there; **the only distinction the metric
draws is inside the horizon versus beyond it**. An adoption edge three hops
away and a proof-of-presence edge three hops away carry the same, and a
peering edge among them carries the same again. This is what keeps the first
two bullets above a statement about **scope** and about what an edge *is*,
never a ranking of edges by trust: scope is built from adoption and sibling
edges alone, and beyond the horizon trust is indifferent to which kind of
edge it crosses.

**How far outward an evaluator's graph reaches is available evidence, not a
protocol quantity** [author, 2026-09-04]. The distance function above runs
outward without limit, and what an implementation can populate depends on
*"what relationships you are aware of. You can discern some of a foreign
subtree's structure from locator data, so it is entirely plausible that you
could know that some newly encountered node is two or three edges from a
PoPmate in that foreign patronage graph."* **Calculating that is not a
requirement.** The floor is what §15.1 stores and §16.3 makes visible — the
horizon, plus the far endpoints of peering records it can see, and an
implementation that stops there conforms.

**But reach walks the hierarchy, never peering records: visibility does not
compose.** What locator data exposes is *patronage* structure, which is why
the ruling above says "that foreign patronage graph". A peering record is
visible inside the two peers' horizons and **nowhere else** (§16.3), and
**learning of a node by one relationship confers no sight of the peering
records around it.** An evaluator that reached further by following peering
edges outward from a node it had just learned of would be admitting edges
§16.3.1 says it cannot see, and §16.3.1's bound is exactly that an edge an
observer cannot see cannot raise that observer's cut, so composing
visibility would dissolve the observer-relative property rather than extend
it.

**Stated because the natural reading of "reach" is the wrong one**, and four
nodes show it. You adopt H. H peers with G, and you can see that record
because H is in your horizon. G peers with X, and you cannot see *that*
record, because neither G nor X is in any horizon of yours. An evaluator
that expanded outward from G (a node it now knows about) would pick up
G↔X and give X standing it has no evidence for. **Knowing a node is not
seeing its records**, and the whole of §16.3.1's conservative direction
depends on the difference.

**The rule is stated generally so that better-informed implementations need
no different metric.** An evaluator that can place a stranger three edges
out runs the same computation over more graph; one that cannot, runs it
over less and bounds harder, which is §16.3.1's conservative direction. **A
richer graph is a better-populated input, never a different rule**, and a
poorer one costs its holder reach, never soundness.

**This is what makes the metric a mechanism for reaching past the horizon
rather than for grading inside it.** Inside the horizon there is nothing for
a flow bound to ration; the question the metric answers is how much to
extend to someone you have *not* met, reached only through people you have.

### 16.3 Peering edges and trust capacity

**There is no trust ceiling to raise.** Standing is per-observer, not global.
Nobody anywhere is obliged to weight you more heavily because you have many peers
or many subordinates, each observer computes trust in the graph it can see, under
its own policy (§16.1).

A peering edge raises a region's cut, which is what bounds a subtree's trust claim
(§16.2), but **only in the view of an observer who can see that edge and holds no
other edge for that pair.** Since §6.3 requires a meeting to peer, the pair is
joined twice over, and §16.2.1 collapses parallel edges, so an observer holding
both counts one. **What a peering record adds to such an observer's graph is
nothing**; what it adds to an observer who can see the peering record and not the
presence record is one edge, and that difference is per-observer like everything
else here. Peering is
a transaction both peers sign (§6.3), carried in the topology class, so it is
visible inside the two peers' horizons and **nowhere else**. An observer outside them
never learns the edge exists, and it conveys nothing to them.

**The concern is therefore local and targeted, and narrower than it first
appears.** It is not *"raise my standing"*. It is *"gain standing with a
particular victim by obtaining a technical favour from someone in that victim's
neighbourhood"*, which requires the attacker to already be near their target, at
which point the target can evaluate them by other means.

**Two framings to avoid.** Peering is not *the cheapest* route to standing —
since §6.1.1 there is no cheaper one, every route into a trust-bearing
relationship being priced in a meeting or in somebody's countersignature, and
peering in a meeting outright. And there is no *ceiling* to raise: that framing
mistakes per-observer standing for a global quantity.

**A peering edge and a proof-of-presence edge are equivalent** [author,
2026-09-04]. There is no edge-kind discount, and none to reintroduce: to
any party other than the two the edge joins, a peer is a `PoP` counterparty
at the same distance as any other, and the only distinction the metric
draws is inside the horizon versus beyond it (§16.2.1). Inside, hierarchical
edges are unthrottled and a peering edge is by construction an edge *out*
of the horizon, so there is nothing there for it to be lower than; beyond,
trust flows equally over the hierarchical and the proof-of-presence/peering
graphs.

**What is peculiar to peering is off-protocol and stays between the two
peers** [author, 2026-09-04]. The encrypted backup and the cost of holding
it (§6.3) imply a premium the peers extend to each other, and **that
premium is not part of any other node's view**: nothing carries it, nothing
prices it, and no evaluator computes with it. A peer who reads *"want to
back each other up?"* as more than a technical favour is extending
something of their own inside a relationship they are party to, which is
§16.1's per-observer rule, not a route to standing with anyone else.

#### 16.3.1 The min-cut bound is observer-relative

Not stated anywhere before, and it generalises the above.

§16.2 and §17.3 describe a region's cut as though it were a property of the graph.
**It is a property of the graph the observer can see.** Horizon-limited
propagation (§15.1) means different observers hold different edge sets, so they
compute different cuts for the same region, and an edge invisible to an observer
cannot raise the cut in that observer's view no matter what it does elsewhere.

Consequences:

- **The Sybil bound of §17.3 is per-observer**, like everything else here. An
  attacker's region is bounded by the edges *that observer* can see into it, not
  by every edge that exists.
- **Distant observers see less and therefore bound harder.** Invisibility is
  conservative: unseen edges cannot inflate a claim, only fail to support one.
  This is the safe direction for the error to run.
- **The acquisition economics are coverage, not per-target counts** [author,
  2026-09-03]. An attacker needs edges *visible to* each intended victim, but
  horizons overlap, so one acquired edge sits inside every horizon that
  contains it and can help several of those observers at once: the cost of
  influencing a population scales with the **coverage of acquired edges over
  that population**, not with the number of observers. **Visibility bounds
  that coverage and is not it** [2026-09-08]: an edge helps only the
  observers whose evaluation adding it changes, and an observer that already
  holds standing to the far peer, or the pair's presence record (§16.3), sees
  the edge and is not moved. What survives, and is the conservative
  direction, is the per-observer half: an edge an observer cannot see cannot
  help with that observer, which is §1.1 as ever. **A per-target framing
  overstates the cost**, treating as fresh work for each victim what one edge
  does for several horizons containing it.

### 16.4 The pluggability tension

**An adversarial reading sharpens this into a concrete attack.** A well-funded
operator's best move is **not** to build a giant fake region: against the reference
metric that region is nearly worthless regardless of size. The move is to **find
evaluators whose policy does not respect the flow bound**, and present the fake
region to those.

**Nothing publishes a policy, so an attacker cannot read one** (§16.2). What they
can do is **try**: present the region and see who accepts it. That is slower and
noisier than reading a declaration, and it is the reason no declaration exists —
but it is not prevented, and **an attacker who tries widely enough learns the same
thing.**

**The asymmetry is the durable part.** The attacker chooses how many evaluators to
approach; no individual evaluator chooses which attacker approaches them.

**Whether protocol conformance should imply anything about Sybil resistance is a
question this design answers "no"**, deliberately rather than as a side effect of
pluggability. **The only lever is the reference implementation** (below): what most
deployments run is what most attackers face.
If security lives in the metric rather than in the structural caps, then the
*protocol* cannot be secure — only individual policies can be. A node that picks
a plausible-looking distance decay is exploitable for a few hundred dollars a
month while believing itself protected by the fanout rule.

**Proposed mitigation:** ship a flow-based reference implementation as the
default, publish the λ < 1/f criterion prominently **together with what it does
not cover** — it bounds the hierarchy's fanout and not §16.2.1's unbounded
acquaintance degree, so it is necessary and not sufficient, and provide a
conformance test that reports a policy's resistance bound so anyone tuning their
own can see what they have given up. A criterion published as though it were
sufficient would give exactly the false assurance this finding is about.

**Scarce-capacity allocation is reference-policy, not a network invariant**
[author, 2026-09-04]. Each principal's *individual* standing is its own
max-flow, and the *aggregate* a set can draw is bounded by the cut (§16.2) —
both are unique values every conforming flow policy agrees on. What is not
unique is *which* principals a saturated cut admits when it cannot admit
them all. **The reference metric decides in three passes, and the first is
the measurement itself:**

- **Available flow ranks first** [author, 2026-09-04] — the total capacity
  that reaches a candidate, which is what the metric *is* (§16.2). A
  candidate carrying more flow outranks one carrying less, whatever their
  distances: preferring a nearer candidate over a better-supported one
  would substitute the tie-break for the measurement.
- **The shorter path dominates** among candidates the flow ranks equally.
  Where capacity cannot serve both, the candidate reachable by fewer hops
  wins, because **a longer path is less trustworthy by nature**: the same
  reasoning §16.2 applies to distance decay, applied to allocation rather
  than to weight. **Hops in the landscape** (§16.2.1), which is to say hops
  in the graph the evaluator builds once the horizon is collapsed to a
  single edge, *not* hops in an uncollapsed hierarchy, which would
  re-grade the inside of the horizon this design flattens. The two coincide
  when the graph is built as §16.2.1 says, so this names the graph rather
  than adding a rule.
- **Consideration order breaks true ties only** — candidates equal on both
  flow and path length. It is the residual rule, not the governing one.

**The first pass decides nothing in the chokepoint case**, where
every candidate behind one saturated cut necessarily carries the same flow, but this section is about pluggable
policy in general, not only about candidates sharing a bottleneck.

**No pass is promoted to a protocol rule**, because none needs to
be: per-observer trust means no party consumes another's computation
(§16.1), so two nodes allocating differently never disagree about anything
either one relies on. A resource's role table is its operator's own
computation and is deterministic *for that operator*; nothing compares it
against another operator's. This is the same line §16.2 draws for λ — the
reference implementation is where the choice lives, and conformance does not
carry it.

**An implementation note, because the obvious construction gets it partly
right.** Running one max-flow over a super-sink fed by every candidate
delivers the path-length pass for free: Edmonds-Karp augments along the
shortest path first, and silently misses the tie pass: at equal path
length the winner is then decided by the order edges happen to occupy in
the implementation's own adjacency structure, an artifact of how the
topology was built rather than of how candidates were considered. An
implementation wanting the stated rule ranks candidates explicitly, by
available flow first, then path length, then consideration order.

### 16.5 Decay on inactivity

Expiry of old standing is a **deliberate decay function**, not an unfortunate
side effect of retention limits. It buys two things:

- **Zombie keys lose value**, so a retrieved or stolen key ages out of
  profitability rather than conferring standing indefinitely.
- **Parked alternate identities cost upkeep**, so isolating undesirable
  behaviour in a dormant identity across sub-networks stops being free.

**Critical distinction: facts do not decay, standing does.** This is a *schema*
rule and therefore enforceable: a presence proof between two people who genuinely
met is permanent and immutable evidence (§8.2), and its age and activity context
are visible. What may decay is *derived* standing: down-line credit, reliability
weighting, aggregate scores.

**The reference policy** does not let a low-activity user's real relationships
evaporate, decaying derived standing while leaving the underlying evidence at
full weight. Another policy may choose differently; decay is computed locally
(below) and cannot be mandated.

This unifies with retention (§7.5.1): a presence proof whose verification
substrate has expired is naturally unverifiable, so the retention window is itself
a decay floor. Same mechanism from two angles. Decay is a
policy parameter computed locally, so it requires no protocol change.

### 16.6 Reliability weight is not social trust

Infrastructure status is open to anyone, no restriction on running a node.
Infrastructure becomes *required* only once a branch would exceed **110** users
under two light levels (f = 10, L = 2, §3.3). But any user
may launch a
server instance and sign it with their key; having one does not cause or require
a hundred people to follow them. Cost is a low-spec VM plus a static IP, roughly
$20/month at retail, a figure that only holds because payload takes the direct
path where it can (§12.6.3); an infra node relaying all traffic for its whole
subtree would be dominated by bandwidth: comparable to Discord Nitro or an X blue check,
and increasingly launchable by an agent that encapsulates cloud provisioning
behind a single recurring-payment authorisation.

This defuses the hub-concentration concern, but carries a caution drawn from the
same analogy: **X's blue check destroyed its own signal value the moment it
became purchasable**, because a marker meaning "verified person" came to mean
"paid twenty dollars".

**Therefore, keep the channels strictly separate in the evidence schema:**
- **Infra status raises reliability weighting.** Expected to answer queries,
  hold replicas, remain reachable.
- **The two are separately typed in the evidence schema, and that separation is
  the enforceable part.** Money buys uptime. It does not buy the presumption of a
  trustworthy human, and the reference policy never converts one into the other —
  but no protocol rule can stop a foreign policy from doing so. What the protocol
  guarantees is that the distinction remains *visible*, so a policy that collapses
  the two has done so deliberately rather than by accident, and others can decline
  to rely on its evaluations.

Note also that attackers do not pay retail: running many instances per VM, the
marginal cost is a static IP plus a compute slice, perhaps $5–7. Honest
operators pay retail, attackers pay wholesale, the same asymmetry as §17.2,
smaller in magnitude.

### 16.7 History portability
Every node, including light clients, keeps an archive of its own transactions
plus past counterparties' signatures. Because transactions are self-signed and
countersigned, history remains independently verifiable after a move — only
proximity is lost, not evidence. This is what makes exit a real right rather
than a formal one, and should be an explicit design commitment.

**Portability has a destination-dependent privacy cost** (§19.8 C4): entries
opaque in one subnet may name known people in another, so *where* an archive is
presented changes what it discloses.

**This is the one exchange with a use for location** (§8.1.1), and therefore the one
where the presenter has a choice to make. A prospective patron running §7.7's
impossible-travel check needs the geohash series; a presenter withholding it is
declining to offer that evidence rather than concealing a defect, and the withholding
is visible either way. Everything else disclosable — retention, client integrity,
capture parameters — has no consumer here.

**Presentation is a single head txid** (`wire-format.md` §4.1 field 7), from which
the patron walks backward from it and fetches what it wants
(`wire-format.md` §7.9, archive fetch). **The patron chooses its own depth.** The presenter picks the head and
cannot control how far back the recipient looks, so the party extending credit
decides how much evidence it wants. On joining a new tree, the node presents a
**contiguous run** of its archive to the new patron rather than the whole thing —
**not an arbitrary subset**, since §10's chain makes excision impossible and truncation
the only available edit (§10.1); the patron verifies signatures on what it is
shown and compares it against the identities that patron already knows of.
Transactions with unknown counterparties can be ignored; those where the
counterparty is known can contribute to the user's initial trust state (§16.1).

**And what a recognised transaction is worth is set by the metric, not by the
presenter** [author, 2026-09-04]: the reference implementation weights each
reachable transaction **by the flow its own graph can push to the recognised
participant**. A transaction with someone the patron barely reaches counts
for little; one with someone it reaches strongly counts for more. So an
archive's value is bounded by the reviewer's existing graph in two ways at
once, which transactions are legible at all, and how much each legible one
weighs. **This is review, not edge creation**: the archive informs the
initial trust state and installs no standing capacity (§16.2.1).

**The review itself is deferred from the initial release** [author, 2026-11-09],
and the mechanisms under it are not. The presenter still serves its own archive
and a recipient still verifies the structure of what it fetched
(`light-client-requirements.md` §2) — those are the wire and they cost nothing.
What waits is a patron *reviewing* a candidate's presence records to form an
initial trust state: *"it demands a level of platform sophistication which an
initial adopting public won't have and will in the near term just add complexity
to the interface and dissuade adoption."*  **It stays part of the design**, which
is why it is written here rather than struck; §23.1 carries the deferral. Until
it is built the initial trust state is what §16.2's metric reads from the
evaluator's own copy, asking nobody — which is the behaviour a client has
anyway.

Open tension: an archive presented *lacking* previously-seen transactions may
itself be read as evidence of deviousness. This probably pushes users wanting to
participate in rival networks toward creating separate identities — **which the
client now supports** [author, 2026-11-07], so the pressure has somewhere to go
rather than being a tension the design absorbs.

---

## 17. Security analysis

### 17.1 Standing comes from edges, not from nodes

**Counting identities prices nothing an attacker wants.** Standing
comes from the edges a given observer can see into an attacker's region (§16.2,
§16.3.1), not from how many identities that region holds. A fake subtree is cheap
or dear depending on how it is built, and either way it buys **appearance and
deniability, never trust**: nobody extends anything to a node on the strength of its
subordinate count.

**So the cost of building one is capacity arithmetic, not a security parameter**, and
it belongs with the other capacity figures in Appendix B.2. It is recorded there
because operators sizing infrastructure need it, and it is recorded *only* there
because pricing an attacker's tree invites the reader to treat the price as a
defence. §17.3 has the defences.

### 17.2 Topology cannot provide Sybil resistance
**No topology rule can, because the protocol cannot tell the two populations apart.**
Any rule that makes an attacker's infrastructure expensive makes an honest operator's
expensive by at least as much, so tightening one tightens the other and nothing is
gained.

**It is worse than parity.** The attacker builds a perfectly packed tree while real
social graphs are sparse and lopsided, so the attacker reaches the theoretical floor
and honest operators never do (A10).

What f actually trades is shape:

| f | Depth @1M | Max path | Sibling factor |
|---|---|---|---|
| 3 | 13 | 26 hops | ×3 |
| 5 | 9 | 18 hops | ×5 |
| **10** | **6** | **12 hops** | **×10** |
| 20 | 5 | 10 hops | ×20 |

**Conclusion: f is a plumbing and social parameter, not a security parameter**
(§3.2, §3.3).

### 17.3 What actually provides Sybil resistance
Three independent mechanisms, none relying on topology rules:

**All three bounds below are per-observer** (§16.3.1): an attacker's region is
bounded by the edges *a given observer* can see into it, not by every edge that
exists — no standing accumulates globally, and the acquisition economics are
§16.3.1's coverage bound: one acquired edge is visible to every observer whose
horizon contains it and helps those of them whose evaluation it changes —
several at once, not one per acquisition.

1. **Face-to-face attestation** makes *identities* expensive. Proof of presence
   is the one resource an attacker cannot parallelise. This is the strongest
   leg; specified in §7. **Since 2026-09-05 it has no unattested bypass**:
   §6.1.1 requires every adoption to carry either a meeting or a former
   patron's countersignature, peering requires a meeting outright (§6.3), and
   a rotation requires one every time (§9.0.1). What an attacker
   can still do is acquire one attested identity and move it by transfer,
   one in-horizon step at a time (§6.2), which is what A34 prices. Note it is a *cost*, not an unforgeable
   primitive — bilateral collusion defeats it, and the flow metric is what
   bounds the resulting damage (§7).
2. **Static routable addressing** makes *infrastructure* expensive and visible.
   Routable IPv4 is genuinely scarce and metered — AWS charges $0.005/hour per
   public IPv4 address, roughly $3.65/month, indicative of major cloud pricing
   rather than a universal market rate; 1,000 addresses is a real bill, and
   unlike RAM it cannot be optimised away.
   - **IPv6 dissolves this.** A /64 holds 2^64 addresses, and whether one costs
     anything is **provider policy, not a property of IPv6**: commonly free, but
     not guaranteed and not generalisable. The answer, when IPv6 is admitted, is
     to count by **routable prefix** rather than address; the unit, encoding and
     prior art are recorded with the deferral (§4).
   - **Expose the ASN, and the zone beside it** as attributes of the infra
     attestation. Concentration (1,000 nodes in one ASN, or in one zone of
     one) is observable and is a signal policies can weight — a visible
     signal, not a trust input. **The pair is what disperses** [author,
     2026-11-06]: the ASN disperses the company and the zone disperses the
     place, so ASN alone remediates provider risk while the two together
     also remediate what attaches to a place (§3.4). **It also sharpens
     C8**, the zone narrowing the provider's customer set an observer must
     correlate against, which is the cost taken knowingly for the signal.
     **The signal runs one way.** Concentration in one ASN is evidence of
     concentration; ASN or region *diversity* is not evidence of independence.
     Both describe routing and geography rather than the entity subject to one
     legal order, and one provider can present many of each. The field is also
     optional and self-asserted (`wire-format.md` §4.4) with no IP-to-ASN
     validation specified. Read it as a concentration detector and never as an
     independence proof — the difference is what §18.1's compelled provider
     turns on (§1.2.3).
   - Decision: demand IPv4 for now and take the security as a bonus, while
     making no engineering decision that precludes IPv6 later.
3. **Flow-limited trust** bounds what any single-entry region can claim
   regardless of its size (§16.2) — **where the entry lies beyond the
   observer's horizon**, which is where the metric rations at all
   (§16.2.1). A region entered from *inside* an observer's horizon is not
   bounded by this leg and is not meant to be: there the observer is
   relying on participation in its own subnet rather than on flow, and the
   remedy for a subordinate who adopts badly is hierarchy-specific
   (§12.7's disavowal), not metric. **The bound has a shape, and its shape
   is the horizon boundary**: legs 1 and 2 above carry no such
   qualification and apply everywhere.

## 18. Accepted risks

### 18.1 A compelled cloud provider

- **Provider concentration is the highest-ranked systemic risk, and rests on an
  unsupported premise.** A state actor compelling one cloud provider ranks above
  endpoint theft, because §3.3's expectation that
  infrastructure concentrates in a handful of clouds turns architectural
  disaggregation back into bulk access. **That expectation is itself unsupported**
  (§20.1), so the ranking inherits its uncertainty: if deployment is genuinely
  provider-diverse, this risk drops below endpoint compromise.

  **This is the adversary the design does not defend against, and §1.2.3 says so
  directly**: the threat model of an anonymity network does not apply here. A state
  compelling a provider is §1.2.2's third class operating below the whole
  architecture at once. What follows describes the shape of that failure; none of it
  is a claim that the failure is survivable.

  **End-to-end encryption does not confine it to metadata.** Payload is encrypted
  **to the addressed endpoint**, and a provider hosts endpoints, so §14.2's own
  table gives the plaintext away: a serving node reads what its clients address to
  it *as the addressed party, not a relay*; a hosting node reads a hosted resource's requests,
  which it parses and re-serialises to insert the credential; a proxying node reads
  proxied ones. What encryption does protect here is **leaf-to-leaf traffic in
  transit and brokered resources**, where the node authenticates and hands off
  (§11.7). Everything terminating at the provider is readable there.

  **Nor is the exposure limited to reading.** An infra node signs **unattended**
  what its delegated credential issues (§23.3): `SubtreeAck` decisions and currency
  attestations, and the topology it propagates proceeds without an operator present,
  so that signing capability is on the machine. One order therefore reaches **what
  every hosted instance issues** at once, with no separate social compromise per
  operator. What advances an operator's archive, a countersignature, a disavowal or
  a peering record, is signed on the operator's own device and is not on the machine
  (§23.3). The item below names resource-access forgery; that is one consequence
  among these rather than the boundary.

  **And the observation boundary is the provider, not the node.** Where a participant
  holds separate identities in two subnets whose serving nodes are hosted together,
  one observer sees both mutually-authenticated attaches (`wire-format.md` §9.1) and
  can join them on device and network signals. C14's withdrawal does not cover this:
  that reasoning turned on the new identity appearing under *a different serving node
  that sees only one*, which is sound against a node and says nothing about what sits
  beneath several.

  **What survives.** Participants' own signatures remain unforgeable, so the actor
  cannot manufacture a presence record for anyone it has not separately compromised,
  and §6.4's ungated proof of presence means it cannot suppress an honest ceremony
  either. Sealed captures sit on light-client devices and are not reachable from
  infrastructure (§7.5.2).

  **And a compromised node reads none of what it carries.** Payload other than a
  direct message goes point-to-point between two clients inside the horizon, and
  §12.6.3's table gives who sees that flow as **nobody**. A direct message always
  passes the recipient's serving node (§14.2.2), and the split seal leaves that node
  holding ciphertext and one of the two secrets that open it (§14.2.4), so an actor
  holding an infra node's key collects ciphertext in bulk and reads none of it
  without each recipient's identity key, which no infra node holds. This bites
  hardest for the node's **own operator**, whose light client is a different device
  and whose instance holds a delegated credential and not the seed (§23.3): what is
  addressed to them as a participant cannot be read on the instance the actor
  controls, though a direct message queued there can be measured. Forcing the
  relayed path gains nothing either, since a relay carries ciphertext (§14.2).
  **The actor's reach is prospective rather than retrospective**: halves it logs
  from the compromise on open, with a recipient's identity key taken later, only
  what arrived after it took the node, which is the part *"bulk access"*
  overstates.

  **The residual there is narrower than impersonation of the operator.** An instance
  holds a delegated credential rather than its operator's seed (§23.3), so an actor
  with it can go on being *the node*: serving that subtree, seeing what a serving
  node sees — until the credential lapses or its operator supersedes it (§12.6.5).
  It cannot sign as that operator, and it cannot reach a session it was never on the
  path for. It can issue what the node issues under the credential, acknowledgements
  and attestations (`wire-format.md` §8.2), each dying with its window.

  **And impersonation is a different class of operation from collection**, so
  the position is not that this adversary is stopped; it is that **what the
  adversary has to spend changes**. Passive bulk collection is
  what compelling a provider is *for*: scalable, deniable, invisible to the people it
  collects from, and the direct path denies it that for content, leaving impersonation
  instead: **per-target and prospective, never bulk and never retrospective**.
  What it is *not* is self-burning [author, 2026-09-03]. Nothing
  distinguishes an actor serving under the instance's credential from the instance
  itself, which holds it by design (§23.3); activity under it is the instance's
  ordinary condition, not an anomaly; and the horizon a direct exchange draws from
  includes parties who have never met the operator (P17), so an impersonation
  need not encounter anyone equipped to notice. **Detection is contingent on the
  counterparty's actual acquaintance with the operator, which the architecture
  does not guarantee** — the attack is made expensive and per-target; visible
  only where acquaintance happens to look.

  **Fabrication capability limits what collected records can prove, never what
  the collector knows** [author, 2026-09-03]. §1.2.1 treats cheap
  fabrication as a privacy property — *"Sybil attackers inadvertently contribute to
  the deniability of every record"*, and an actor able to act as any hosted operator
  **enlarges that discount rather than escaping it**. But the discount applies to
  **onward transfer**: a record this actor presents to a court, a partner, or any
  later evaluator arrives with the actor's own capability as the standing
  alternative explanation, and an evidence chain that must survive due process
  pays for that (§1.2.1's asymmetry). What deniability cannot do is reduce the
  collector's own knowledge — the actor knows which records it fabricated and
  which it observed, so the intelligence, targeting and association value of a
  genuine observation is untouched. Collector knowledge and third-party proof
  are separate ledgers, and this acceptance claims relief only on the second:
  **what fabrication reaches is transferability, never the collector's own
  knowledge of what it collected.**

  **§1.2.1's boundary still holds**, which is what keeps this short of a claim that
  nothing can be proved. Forging evidence about a *specific real person* needs their
  participation, and a presence record needs a live counterparty, witnesses and
  verifiers who were there (§7.1). An actor holding an operator's key can sign as
  them; it cannot put them in a room.

### 18.2 A compromised infrastructure node

- **A compromised infra node can forge its subordinates' resource access.** A
  resource trusts the node's assertion of who holds which role (§11), so a
  compromised node can mint any principal with any role. This is the trust a
  corporate gateway holds and is expected, but it is a **new concentration**, and
  it should be named against the design's careful claim that a patron cannot forge
  its subordinates' *transactions*. It can forge their **access**.
- **A replayed rootward memo can cost one edge, without prejudice.** A memo
  describing a patron's *current* slot state, captured below and re-injected upward,
  matches that patron's own row and is indistinguishable from a memo that came back
  around a cycle (`wire-format.md` §10.2). Stale replays are stopped by the slot's
  timestamp at the first table-holding hop; this one is not. **Bounded on three
  sides**: the injector must sit at or below one of the detector's direct
  subordinates, the edge severed is the one that handed the memo over, and the
  removal (`wire-format.md` §10.2.4) is no disavowal and leaves re-adoption
  available. **Accepted rather than
  closed**: a freshness nonce would put a second clock on an unsigned object, and the
  three bounds hold without one.

  **The economic argument is withdrawn.** This was accepted as an attack *costing the
  attacker more than the target*, which assumes the injector owns the edge it loses.
  A state actor operating a commandeered tenant's instance pays with somebody else's
  relationship, so the cost is externalised, and re-adoption turns the result into
  repeatable churn rather than a one-time price. The structural bounds are
  unaffected. The reason for accepting is the item above — §1.2.3, this is the
  adversary the design does not defend against.

### 18.3 A stolen key, and a stolen device

- **A stolen key can exhaust a sequence counter, and a patron is what undoes it.**
  One record at the top of the range leaves no successor, and an equal `seqno` carrying
  different contents is malformed rather than a tie, so the identity could otherwise
  never publish a position or endpoint change again, which §6.2.1 names as fatal on its
  own terms. **Closed rather than accepted**: the counter is half of a `{series,
  counter}` pair, series are arbitrary and unordered, and advancing to a new one is
  countersigned by the patron (`wire-format.md` §4.6). A thief holding only the subject
  key cannot make that transaction, and cannot pre-poison the space either: with no
  global registration of series, it would have to exhaust 2³² **and reach every party
  it wanted to block with every one of them.** Residual: the patron must not countersign
  a reissue for a thief, which is the same social check adoption and rotation rest on.
- **A stolen device composes into false presence evidence and fraudulent rotation.**
  Theft grants the key and the archive at once, the key deriving every capture
  key with it (§7.5.2.6), and the pieces
  compose further than any of them registers alone. With a colluding counterparty, the
  thief runs a real ceremony that real witnesses observe: witnesses attest that the
  protocol ran and that two humans responded, not that the queried profile came from
  the live participant's face (§7.1). The colluder's client substitutes a profile,
  the stolen key countersigns it, and **the thief signs the record whatever comes
  back**, since the record finalises with whatever responses arrived and absence
  blocks nothing (`wire-format.md` §5.5), and the subject-side refusal §7.4.1 relies on is the
  thief's to make. The colluder is then a prior counterparty, positioned to supply the
  recognition half of §9.1's rotation. **Two bounds hold, stated at their true
  width** [author, 2026-09-03]. Honest verifiers' signatures are unforgeable, so
  **nothing positive can be manufactured**, but unforgeability is not
  completeness, and this pair suppresses freely: both custody legs of the dual
  delivery (`wire-format.md` §5.6) are theirs, so an adverse response becomes
  absence and the record finalises thin. What an evaluator holds against that is
  weight, not proof — a thin response set against the subject's own claimed *n*
  (`wire-format.md` §5.2), responders weighed by recognition (§16.1), the
  colluder's genuine match theirs to answer for — **an adverse result is not
  visible to anyone who weighs it**, having become an absence. And **the
  standing cap is the reference metric's
  property, not the protocol's**: §16.2's setwise conservation caps the
  successor at what the colluding cut carries under the reference policy, while
  §16.4's pluggability deliberately permits an evaluator that tallies archive
  history directly and hands the successor full credit — the bound reaches
  exactly the evaluators who run a conserving policy. Accepted — the answer to a
  stolen key is rotation, and what this describes is the cost of the window before it.
  Reintroducing a committed verifier roster would repair the suppression at the
  price of the selected-set machinery deliberately retired on 2026-09-01;
  declined.
- **A stolen infra operator's device is stolen infrastructure authority**
  [author, 2026-09-03]. §23.3 made the instance and the phone one seed when this
  was written, and §18.1 read that in the instance direction; since the instance
  holds a delegated credential instead (§23.3), this is the phone direction
  alone: the phone holds the key behind every context that advances an archive —
  countersignatures, disavowal, peering, topology origination — with no
  compromise of the host at all. The answer is
  the same rotation, via the patron-countersigned reissue the thief cannot
  make, and the asymmetry inside the window is worth stating: thief-issued
  currency dies with the staple lifetime (§12.6.5, hours), while a thief-signed
  disavowal is durable evidence (§6.2.2). Dividing the key's roles would divide
  the two thefts; both sit on the one key the ceremony device holds (§23.3,
  Appendix B.1), which makes them one, and this entry prices that. §23.3 divides
  two roles off: an instance authenticates its transport and signs the
  acknowledgements and attestations it emits unattended under a delegated key
  (`wire-format.md` §8.2), so a stolen instance satisfies those two contexts for
  the credential's window and no durable one, which is §18.1's residual and not
  this entry's.
- **A stolen device becomes a biometric collector when a counterparty next meets
  someone.** Its sealed captures of past counterparties stay ciphertext, and §7.5.2's
  seed release is per query and direct to each selected verifier; there is no standing
  grant, and no state a subject enters that opens their likeness on every device that
  ever held it. What theft changes is that a **previously compliant holder** can be
  selected as a verifier later and receive that seed through ordinary automatic
  traffic (Appendix A), with the depicted person never asked. **The exposure needs a
  confluence**: the counterparty must run a new ceremony inside the 730-day window,
  *and* the compromised identity must be among the selected verifiers: roughly q/d
  per ceremony. Records older than the window are safe outright, because the subject
  will not release the seed for them. Real, and hard to target: no captured device
  releases all of its archive this way, and most release none.

- **The ceremony clusters people in signals below this protocol, and a
  compromised device yields those too** [author, 2026-11-03]. §7.1 meters trust
  against physical presence, so taking part means **being in a room with a
  counterparty and letting two devices find each other**. The pairing, the
  proximity, the times and the places are the operating system's to record and the
  handset vendor's to receive; none of it is an object this design defines, and
  none of it is reachable by any discipline stated here. So the clustering a
  ceremony performs is partly done **outside** the protocol, in a layer that keeps
  its own history.

  **What follows for the design is a limit on what it may claim.** §19.8 minimises
  this network's own value as an aggregation surface and that work stands on its
  own; **it does not extend downward.** A seized or compromised handset hands over
  what the platform logged about where it has been and what it has stood next to,
  and §18.3's bullets above — the sealed captures, the per-query seed release, the
  bounded window — describe what is withheld *by this protocol* and not what is
  withheld by the device.

  **This is not an argument for holding the records loosely, and the difference is
  curation** [author, 2026-11-03]. A treasure map and a spy satellite may describe
  the same landmass. The satellite sees more of it, continuously, and nobody is
  guarding the view; the map is worth keeping anyway, because **what it adds is
  which parts of that landmass matter and how they relate** — and that is the thing
  an adversary would otherwise have to construct. This protocol's topology and
  transaction records are the map: contextualised, curated, and ordered by
  relationships somebody already worked out. The platform's traces are the
  satellite picture: broader, less interpreted, and nothing here can make them go
  away.

  So the two conclusions hold together rather than cancelling. **Keep this
  network's own records tight** — their value is the contextualisation, which is
  exactly what §19.8 is minimising and what §14.2's compartments are for. And
  **do not read a platform-level leak as licence**: that an operating system
  already records co-location is not an argument for handing it an interpretation
  of what the co-location meant. Where the line genuinely falls below the
  protocol — a seized handset, a vendor's telemetry — the decisive question is the
  device, and this design says so rather than claiming a reach it has not got.

### 18.4 Eclipse, and occupying a region

- **Patron eclipse of a new joiner.** An attacker who volunteers to be someone's
  patron controls their view from day one.

  **The tempting justification — *identities are cheap and there is no asset to
  steal* — does not hold.** "No tradable token" is true and irrelevant. **The
  asset is the victim's authentication decision-making environment.** Who they believe
  exists, which key represents a counterparty, which introductions reach them,
  which social evidence is reachable at all. This network's stated product is a
  DNS-and-SSL replacement (§1); corrupting a user's naming and authentication
  view *is* theft of the primary asset, and an attacker need not take anything
  from the victim to profit from it.

  **§12.4 amplifies it.** No cold lookup means the victim has no independent
  resolution path against which to notice that people or whole regions are
  missing from the view their patron supplies. A property adopted for privacy
  makes eclipse strictly worse than it would be in a network with global
  resolution. That interaction was never noted.

  **Face-to-face grounding does not repair it from day one**, which is precisely
  the accepted case. It helps only once the victim has an independent physical
  relationship, and the attacker controls which introductions they receive
  before then.

  **The actual mitigation is subnet plurality** (§3.1.1), previously framed only
  as an unavoidable side effect of partitionability and free exit.

  **But plurality must already exist to defeat an eclipse cleanly.** Establishing a
  second patron *while eclipsed* means reaching one, and reachability is what the
  eclipsing patron mediates. The escape is real — proof of presence is ungated
  (§6.4), so any physical meeting produces evidence the patron cannot suppress —
  **but it costs a physical meeting rather than a message**, paid at the moment the
  user is least placed to recognise the need. The reference client should encourage
  a second independent adoption early, while it is cheap. **It is also
  the structural answer to eclipse**: a user adopted in two independent subnets
  has no single party controlling their view. The reference client should
  therefore treat "every contact you have came through one patron" as a
  condition worth surfacing, and encourage a second independent adoption early.

  **The cheap form is selective, and it needs no occupation** [2026-09-03]. A
  serving node need not eclipse a whole view: answering chosen resolutions
  falsely (a failure, or an address that will not answer) makes chosen
  targets unreachable at one false reply per retry, while every other
  destination works and the failure reads as a bad route. Endpoint
  authentication holds throughout (§12.6.1): nothing is impersonated, the
  requester is simply denied, and P26 means the censor also learns exactly
  whom the victim keeps trying to reach. Same position, same mitigation:
  a cached endpoint outlives its resolver, and a second independent path is
  the answer here as everywhere in this section.

  Residual risk after that: a user who has only ever had one patron is eclipsable
  and the protocol cannot prevent it. Accepted, but for this reason rather than
  the old one.
- **Potemkin networks / one operator occupying a region.** Accepted: the value
  of the network is the activity it facilitates, and a fake region cannot
  manufacture standing across an honest cut (§16.2). Arguably *strengthens* the
  design's purpose, since surveilled metadata becomes less useful when
  face-to-face interaction is what distinguishes true from false participation.

  **The reach is not zero, and the earlier reason — that a fake region "harms
  nobody who is not engaging with it" — was wrong.** Witness eligibility is
  not a function of standing, so a node placed by a single boundary adoption,
  carrying its former patron's countersignature in place of a proof of presence
  (§6.1.1), sits in a neighbourhood whose own
  parties nominate from it [author, 2026-10-19: each party draws its witnesses
  from its own contacts, §7.1.1]. The harm then lands on the *counterparty* of
  whoever engaged it — a party that never engaged with it at all: the C1 and C2
  disclosures of §19.8, and a withheld signature (§8.1.2). What bounds this is
  the nomination heuristic of §7.1.1 and not the flow metric — the operator must
  occupy enough independent branches to catch a spread selection, which is a far
  larger region than one adoption — and the counterparty is no longer merely
  exposed to the other side's choices: it **prunes** them, holding the locators
  and able to keep the spread rather than the branch (§7.1.1).

  **Uptime cheapens the path in** [author, 2026-09-03]: the availability probe
  after the draw weights the final witness set toward whoever is reachable
  (§7.1.1's filter is not uptime-neutral), so a continuously online placement
  inside one branch appears in final sets above its share of the draw — the
  attacker cannot enter a draw it is not in, but it survives every draw it is.
  This lowers the operating cost of the powers this item already prices; it
  does not change what bounds them, which remains branch spread and the
  attacker's inability to choose which ceremonies draw it.
- **Collusion rings between real distant nodes** mutually transacting to
  manufacture the cross-distance history a distance metric rewards. **No
  structural signature.** Which is the substantive problem; the cost of
  recruiting and running such a ring is unmodelled. Countered by corroboration (weight a counterparty by
  whether *your* neighbours also transact with them) and by §7.

### 18.5 What a patron can refuse

- **Patron censorship.** A patron can refuse to countersign. Unilateral departure
  plus adoption elsewhere is the escape hatch. Consequence: patron reputation can evaporate in a day
  when a down-line flees. Treated as intended evolutionary pressure.
- **Retaliatory disavowal, which the escape hatch does not answer.** The item
  above addresses a patron that *withholds*; it does not address one that **acts**.
  A patron seeing a departure can sign a disavowal carrying a with-prejudice reason
  code (`wire-format.md` §4.3) and propagate it first, and **nothing orders the
  two**: a departure advances the departing node's counter, a disavowal advances the
  patron's and carries no subject counter, and timestamps are signer-controlled and
  never checked against a clock (`wire-format.md` §3.3). The stated cost (losing a subordinate) is
  **zero in exactly this case**, because the subordinate is already leaving and the
  slot refills.

  **The patron's determination is what the neighbourhood defaults to** [author,
  2026-09-14]. An observer holding both objects holds a departure and a
  with-prejudice disavowal minutes apart, and **it does not try to order them**.
  A tree is sovereign and owes no due process to non-members: the patron has the
  authority to end the relationship with prejudice whoever moved first, and the
  members of its horizon (the only parties the pair reaches) take that reading
  by default. Asking which came first would have every member adjudicate a
  question §1.1 gives none of them the standing to settle, on timestamps §2 says
  are signer-controlled and never checked.

  **A community may decide otherwise, and that is a constitutional choice rather
  than a protocol one.** A tree wanting a timing rule in its local trust logic
  may run one: nothing on the wire consumes another party's computation (§16.4),
  so a variant reading the pair differently stores and forwards exactly what the
  reference does. The record remains durable regardless.

  **The pair's audience is the neighbourhood, and a nonconforming serving patron
  can distort exactly that audience's copy** [author, 2026-09-03]: both objects
  name the same subject, so both flood the same ball — the neighbourhood the
  departing node is leaving, and a patron that is also the victim's sole
  serving ingress can drop the departure while propagating its own disavowal.
  What that buys is bounded to spite: a falsified account of *why* the node
  left, told to the people it left. Nothing carries the disavowal further. The
  network builds no cross-tree reputation, and the one cross-tree evaluation
  that exists — the adoption history scan (§16.7) — reads the subject's own
  archive, which carries the departure and never the patron's disavowal, a
  single-signer transaction on the patron's chain.

  **The adverse default is friction inside the neighbourhood, not a verdict that
  travels** [author, 2026-09-18]. The two audiences are not the same. An evaluator
  in a *different* social context reads the subject's own archive, which carries
  the departure and never the patron's disavowal, and so sees the exculpating half;
  the disavowal never reaches it. Inside the neighbourhood the node is leaving, and
  only there, the pair assembles and the default runs to the patron's account. That
  the cheapest re-homing (§6.2.3, a grandpatron or a patron-sibling already holding
  the history by replication) sits in exactly that neighbourhood is not a defeat of
  the escape hatch but the shape of it: a with-prejudice exit is *meant* to make the
  low-friction local move carry the former patron's account, while a clean slate
  stays available by presenting into a context that holds none of it. Relationships
  here are weighty and a little painful to exit by design; what the escape hatch
  guarantees is that exit and a fresh start remain possible, not that a contested
  departure costs the neighbourhood's memory nothing. The pair assembles wherever
  something local is decided, and fails to assemble only where nothing is.

---

## 19. Privacy analysis

Privacy is analysed here under LINDDUN's seven categories, and **under composition
rather than mechanism by mechanism** — §19.1 states why.

**Numbers are not reused.** Withdrawn and closed findings are recorded in
`change-log.md`, so a citation to a missing number resolves there rather than
silently to a different finding.

**Read this register against §1.2.1's baseline-exposure floor, and against its
three surveillance classes.** A finding's severity depends on which class can use
it: most of what an endpoint attacker learns is unusable to anyone needing their
conclusion to survive examination, and most of what survives examination is
available to that class by other means. And a finding that an attacker holding a
device sees the local archive is not by itself a defect — the question is whether
it costs more than reading an ordinary phone. Findings that clear the floor are
recorded because they are real, not because they are failures.

### 19.1 The composition invariant

**Privacy properties must be evaluated under composition of every artifact
available to the same observer, never artifact by artifact.**

This design minimises consistently and well at the level of individual objects:
coarse geohashes rather than coordinates, fuzzed profiles rather than templates,
biometrics kept off the network entirely, attestations pulled rather than
flooded, locators disclosed only on introduction. **Each of those is sound and
none of them compose.** A legitimate evaluator, patron, witness, compromised
endpoint or state actor can often acquire several minimised artifacts whose
intersection recreates the sensitive fact each minimisation was meant to prevent.

§7.2 states exactly this for biometrics. Fuzzing does not survive combination
with timestamp, location and graph position, and then applies it nowhere else.
It is a general rule.

**Worked example.** Presence record A says key K met X near region R, witnessed by
two members of P's subtree. Record B says K met Y two hours later, witnessed by two
more. P's subtree corresponds to a known organisation. None of the three identifies
anyone; the intersection gives identity, affiliation, movement and social
relationships.

**Practical consequence for future work:** any proposal to add a field, expose an
attribute, or publish an attestation must be assessed against what an observer
holding it *plus everything else they can legitimately obtain* would learn. A
per-artifact privacy argument is not an argument.

> **Vignette V6 — What you are already giving away.**
> This protocol exists to structure and empower real-world social relations, and
> it accepts leakage of things about you that are already obtainable elsewhere,
> where accepting that buys something the network needs.
>
> Every data point here is obscured and secured as far as the mechanism allows.
> Enough of them together defeat those measures, and we say so rather than
> pretending otherwise. But consider what someone who knows enough to ask can
> already find: where you work, who your friends are, what you look like. Much of
> it you published yourself. More of it sits in timestamped photographs on devices
> you do not control. Anyone who knows that Alice works with Bob, that Bob is
> married to Claire, and that Claire is friends with Derrick can reconstruct most
> of what a composition attack on this network would yield, using a few social
> platforms and a public directory.
>
> What those platforms do not offer in exchange is a way to bring modern computing
> to bear on what Alice, Bob, Claire and Derrick are actually trying to do
> together. **You can already communicate with your social network. This is a
> proposal to help you coordinate and interoperate with it.**
>
> **Two honest limits on that argument.**
>
> *Authentication and durability still differ, even where the facts match.* A
> LinkedIn claim is unverified and deletable; platforms lose data and people edit
> it. A presence record is cryptographically authenticated and immutable for
> decades. An attacker who obtains records holds better evidence than one who
> scrapes profiles, a real difference, though a narrower one than "the facts are
> already public" suggests, and independent of how hard the records were to get.
>
> *Access cost, by contrast, runs the other way here* (see §19.1.1). This network
> is disaggregated by construction; the platforms it is being compared against are
> aggregation services by design.
>
> *The baseline is not universal.* It describes a median user in a country with
> mature social platforms. It is false for someone who deliberately minimised their
> footprint, and dangerously false for an activist, a dissident, someone under a
> hostile government, or a person hiding from a former partner, for whom
> composition risk is a **new** exposure rather than a matched one. §4 already
> declines to be a universal architecture; this is that limitation, stated where
> it bites.
>
> *Illustrates assumption **A12** (Appendix B.2), unvalidated. **This vignette must not be
> used to dismiss a composition finding.** The trade it describes is a reason to
> accept a known cost with eyes open, never a reason to stop counting.*

#### 19.1.1 What limits composition: disaggregation by construction

§19.1 catalogues composition risk. It would misread the design to stop there,
because the architecture already resists composition in ways the comparison
classes usually invoked do not.

**There is no store to walk.** Attestation is pull-only and presence records are
never flooded (§15, §8.2): they are held by the two participants, their patrons and
the witnesses, and fetched on demand. Topology is horizon-limited (§15.1). The one
globally cached structure, the anchor table, carries key hash, address, subtree
size and sequence — **no social content whatsoever** (§12.2). An attacker seeking
composition must penetrate neighbourhoods **individually**, and the network-layer
data they find is sparse.

**Transmission to aggregators is never a default behaviour.** No component pushes
anywhere central. That is a structural property, not a policy promise.

**The comparison classes usually reached for are the opposite of this.** Flock's
business model is *designed* aggregation and push to law enforcement, connected
sharing and automatic alerts being the product; Ring solicits footage through
requests its users may decline, which is a weaker form of the same direction. In
both the fragmentation is at the camera and the aggregation is what is sold.
Real-name platforms collect and distribute personal data extensively, and
declining them carries a cost most people will not pay. **Neither is an example of high-friction fragmented data**, and citing
them as one inverts the comparison this design should be measured against.

**What remains true:** some nodes and subnets will be bad actors, and a
sufficiently resourced attacker can penetrate several neighbourhoods. Composition
is a real risk to mitigate wherever possible (§19.1). It is a risk against an
adversary who works for it, not a property of the system at rest.

#### 19.1.2 The network layer is scaffolding

**What this network exists to carry is point-to-point communication between people
who have established connection, identity and trust through the network layer.**
The control and attestation records are the scaffolding that makes that possible;
they are sparse and deliberately so.

**End-to-end payload encryption is the split seal** (§14.2.4), and an
implementation that lacks it is the residual risk P12 records. The analysis
below describes the exposure in such an implementation.

§12.6.3 routes payload client → own serving infra → recipient's serving infra →
recipient, with PQ KEM protecting each *hop*. Hop encryption terminates at each
infra node, so **without §14.2.4 both serving infra nodes would see payload
plaintext**. §14.1.6 once listed "end-to-end encryption of queued payload"
among things the queue policy had to settle; §14.2.4 settled it, §19.5's table
records where, and what remains open at §14.1.6 is the cap's value alone.

§12.6.3 already accepts the patron as a *metadata* chokepoint. It was never
intended to be a *content* chokepoint, and **§14.2.1 is where the two are
reconciled** — as a relay the patron sees ciphertext, as an endpoint it reads
plaintext, and a message is one or the other.

**Required:** payload MUST be encrypted end-to-end to its addressed endpoint,
independently of hop transport, so nodes acting as *relays* carry ciphertext they
cannot read. The endpoint is not always another person see **§14.2**, which
separates the leaf-to-leaf, leaf-to-serving-node and leaf-to-resource cases and the
patron's two roles. This is enforced at the source by simply not sharing the key,
and therefore a genuine MUST (Appendix A). It also disposes of most of §19.5's queue
question, a queue holding ciphertext is a much smaller problem than one holding
messages.

**Construction: §14.2.4**, the split seal, which reaches a recipient who is
offline and holds nothing of the sender beyond its card. Note the
endpoint may be a **patron** or a **resource** rather than a person, so the
requirement is "encrypted to the endpoint", whoever the endpoint is, and both of
those cases are already covered by the §14.1.1 transport handshake, since such an
endpoint is online by definition.

### 19.2 The verifier and witness social graph

A presence record discloses more than the encounter it records. **It names a
sample of the subject's *prior* counterparties** (the verifiers, who can only be
verifiers because they met the subject before) **and each participant's
surviving witnesses, drawn from that participant's own contacts** (§7.1.1).
Correlating verifier lists across several records reconstructs the subject's
historical meeting graph; correlating witness sets samples each party's own
contact graph — the same class of leak the old cross-nominated sets carried,
now pointed at the nominator rather than at both neighbourhoods.

Both properties are load-bearing and were adopted for good reasons — verifier
responses sit in the record because named responders are the evidence an
evaluator weighs by recognition (§8.1, §16.1), and the counterparty's prune
stops a *participant* choosing friendly witnesses (§7.1.1). **Neither was assessed for
what it leaks.** The visibility requirement was once described as strictly
dominating the alternative; under composition it is a trade, not a dominance.

**This is a genuine tension with no clean resolution in the current design.**
The record's evidential value requires the responses be visible; visibility
exposes the historical relationships. The direction once considered —
**aggregate or threshold signatures**, proving *k* answered `match` without
naming them — costs more since selection went to recognition (§8.1.2): an
unnamed responder cannot be recognised, and recognition is what gives a
response its weight to any evaluator, so anonymised corroboration is exactly
the unrecognised history §16.1 prices at nothing. **Open.**

**The selection input reaches a different party than the responses do.** To select
the other's verifiers a participant needs a candidate set, and the subject supplies it
as records rather than names, since `wire-format.md` §5.4 counts only what verifies.
§8.1.1's sweep already records the fact — the selection row reads the handed
bundle; what was never priced is who receives it —
the person in front of you rather than a later evaluator.

**The disclosure is elective, and the pressure is what makes it wide.** Nobody walks
another party's archive (§8.1.2), so a subject hands over what it chooses. But the
incentive runs one way: a bundle holding nobody the selector recognises establishes
nothing for them (§16.1), so being believed means showing counterparties in common —
and each record shown carries its witnesses, verifiers and times along with it, none
of them withholdable, since they are body fields under signature. Registered as
**P37**, and priced as a pressure rather than a compelled disclosure.

**It is the same trade as the paragraph above, one step earlier**, and has the same
non-answer. Any scheme that hid the candidate population from the selecting party
would also stop them checking the selection — the check §8.1.2 requires *before
signing*, and one of the few protecting them against the person in front of them.

### 19.3 Selective disclosure — adopted, and what it does not cover

**Specified at §8.1.1 and `wire-format.md` §4.5.1.** A presence
record's disclosable fields are committed as salted digests, so a holder can present
the record to a recipient without the fields that recipient has no use for, and the
recipient still verifies against the same signature.

**What it covers:** location evidence, retention, client integrity, capture
parameters. Nine of the eleven exchanges that
transmit or evaluate a record read none of them — ten, counting location
alone (§8.1.1).

**What it does not cover, and this is the part to keep in view.** It cannot hide the
signer set, because `kid` is on the envelope rather than in the body, and because
signer role is inferred by comparing `kid` against body fields. **So P2 and C2 stand
untouched** — the verifier and witness graph is the disclosure §19.1's composition
argument keeps arriving at, and this is not the lever for it. §19.2 records the only
direction that would be, and what it costs.

**The construction is a flat list of salted digests, not a Merkle tree**: at six
leaves a tree buys nothing and adds odd-node handling and the duplicated-node
second-preimage class (`wire-format.md` §4.5.1).

**Not to be confused with record-level disclosure, which is constrained.** §10's chain
makes *which records* you show a matter of prefix only: arbitrary subsets of an
archive are not constructible, precisely because that was an attack. This concerns
*which fields within a record* you show. The two are independent and point in opposite
directions: records constrained, fields liberalised.

### 19.4 Findings requiring action

**Current findings only.** Withdrawn, closed and not-a-finding entries are in
`change-log.md`, so this register states what is open or accepted rather than the
history of what was asked. **Numbers are never reused**, so the gaps below are real
and a citation to a missing number resolves there.

| # | Finding | Severity | Status |
|---|---|---|---|
| P1 | Presence-record composition — durable correlatable tuple of identity, time, social graph and geography | **Medium, reduced** | **Graph position is gone**: the participant locator is removed (§8.1), so records no longer trace a trajectory. **Geography is withholdable** from ten of eleven exchanges (§8.1.1). **Identity, time and the social graph remain by construction** — `kid` is on the envelope and signer role is inferred from body fields, so no field-level measure reaches them. See P2 and C2 |
| P2 | Verifier/witness graph leakage | High | §19.2 — open, genuine tension |
| P3 | **A single-identity client** correlates across subnets: anyone present in two of a user's subnets links them | High for such a client, **absent for a multi-identity one** | **Not a protocol limitation.** The protocol permits multiple identities already (§13.7); v1 clients omit the key management and interface work, so this ships as a **client** scope decision rather than a design defect. No wire change separates the two cases |
| P4 | Patron metadata plus mailbox queue | High | **Queue policy settled** (§14.1.6): indefinite retention at the serving node, no sibling replication, ceiling refuses the newest, no copy outlives delivery, metadata bounded to ciphertext, recipient keyhash and device, and arrival time. The residual is queue *metadata* held while a message waits, which encryption does not touch, operator logging, which §1.1 cannot reach — and, below everything, a compelled provider retaining what the guest deleted (§18.1, §14.1.6): deletion bounds the node, never the hypervisor [2026-09-03] |
| P5 | Endpoint and backup aggregation | Critical on compromise | Acknowledged (§13.7, §13.7.1). The device is the global correlation point the network architecture otherwise avoids |
| P11 | Heartbeat patterns reveal sleep, work and travel routines | Medium | Process-and-discard (§15) materially helps; the residual risk is implementations that log what the protocol discards |
| **P12** | **End-to-end payload encryption is composed here rather than adopted, and an implementation shipping hop encryption alone leaks payload to both serving nodes** | **Critical for any implementation without it** | §14.2.4 specifies the split seal; that the composition has had no analysis of its own, and crate maturity, are what remain (§22.2). The patron was accepted as a metadata chokepoint, never a content one |
| **P13** | **Retention promises are undetectable against hostile clients**, though §7.5.2's keystream encryption makes a *compliant* client structurally unable to retain, a client that retains photographs past its declared window runs the match and reports `basis = personal_knowledge` | Medium | §13.7.1. No protocol fix exists, and the mechanism is not detectable by its own use |
| P14 | **Chain back-pointers leak activity level to counterparties.** Signing over a predecessor hash reveals the subject's chain head, so a counterparty meeting the same person twice sees how far it advanced | Low | **Accepted, not open.** It discloses nothing past §8.1's selection threshold, which is `min(floor(n/2), 10, |candidates|)` where *n* is the subject's presence count and **the evaluator learns *n* from the subject by design**. Activity level is already an input every evaluator receives; a chain head is a coarser view of the same fact, given to a party who has met them |
| **P15** | **Service catalog entries reveal what a node runs, to anyone in its horizon who asks.** Resource type, instance name and connection info are served on request (§11.5) | Medium | `discover_scope` filtering at the source limits the audience to those who could use the resource, which is a genuine mitigation. Residual: running a resource at all is visible to everyone in scope, and the *set* of resources a node runs is a fingerprint. Unassessed under §19.1 **Subsumes the former P8** (*topology deanonymisation by association*), withdrawn: identifying one member by real name yields their job, not a label for any of their subtrees — §3.1.1's membership plurality means a member belongs to several, and nothing in the protocol says which is a workplace rather than a bowling team. **What labels a subtree is its catalog**, which is this finding, and the catalog is answered on request within horizon, so a party holding topology from further away cannot obtain the labels at all. An attacker who holds both the topology and a real-name link within their horizon gets the disclosures membership carries (§1.2) |
| P16 | **The resource owner accumulates signed reports about its own resources** (§11.6) | Low | Never broadcast, so no public accusation is created; that was deliberate (§6.2.2). Because the resource reports and the owner receives (§11.6), these are records of the owner's own operation rather than of who complained about whom. **The residual is what a report describes**, not who filed it |
| **P17** | **A direct payload connection reveals each peer's IP address to the other** (§14.1.1) | Low–Medium | New with direct-first payload, and **bounded to contacts** (§12.6.3) [author, 2026-10-24]: the parties this client met, took an introduction to, nominated or selected, so the exposure is *chosen* rather than structural — P40's shape, generalised. The horizon was the bound before [author, 2026-09-27]; it was a set of up to 221 nodes a user may never have met, and it left every acquaintance outside it on the relay. Residual: §7.6 establishes IP gives coarse location, so every contact gains an ongoing location signal for as long as the address lasts; a party's refusal to open is its own decision, and no blacklist is specified yet. **The path order is fixed** [author, 2026-09-27]: direct where a path is held, the relay as fallback, neither offered as a choice nor warned — the bound above is the mitigation, and this row is where the trade is recorded |
| **P18** | **A verification query tells a prior counterparty that the subject is *right now* in a witnessed ceremony with someone** (§7.3) | Medium | Intrinsic to verification, and never analysed as a cost, the oracle protections address what a verifier *learns about the biometric*, not what they learn about the subject's current activity. Repeated queries reveal activity cadence. Bounded by the selector querying only a handful of the subject's counterparties per event — and, since 2026-09-01, by the subject's curation: nobody is queryable through a record the subject declines to bundle — and, since 2026-09-03, by the consent itself: the signed query names its one addressed verifier (`wire-format.md` §5.6), so the selector cannot re-present it to a wider circle |
| **P19** | **Archive presentation hands a new patron an intelligible history of prior relationships** (§16.7) | High | The prefix is chosen by the user, but the chain forbids arbitrary omission, so the choice is coarse. Selective disclosure within records (§19.3) is now specified, and does not help here: what a prospective patron reads is counterparty identity, which no field-level measure withholds (§8.1.1). See also C4 in §19.8, which is worse |
| **P20** | **Resource access logs, where an implementation creates them, bind network identity to application actions** (§11.7) | High for sensitive resources | Flagged as unfinished but never analysed. A resource already authenticates by network identity and topological scope, so a log connects *who* to *what they did, when, and under which organisational relationship* |
| **P21** | **Coarse location becomes behavioural location under temporal correlation** (§7.7) | **Medium, mitigated**; High for at-risk users | A single precision-3 geohash is ~156 km. A *time series* of them plus counterparties reveals commuting, travel, conference attendance, employment and residence, and coarsening reduces precision rather than longitudinal inference. **Location is now withholdable** (§8.1.1) and ten of eleven exchanges never receive it. **The residual is structural**: §7.7's impossible-travel check and this leak are the same computation over the same series, so the one recipient with a legitimate use (a prospective patron) is also the dangerous holder. Graph position no longer compounds it (§8.1) |
| **P23** | **Witnesses and verifiers get no disclosure of what their participation creates** (§19.6) | High | The consent machinery protects the *subject* of a query; the verifier, whose own prior relationship is what the response exposes, is asked nothing. **Accepted** [author, 2026-09-17]: neither role is a user action, consent to perform protocol actions is given by choosing to use the network, and a per-query notice would tell an operator only who is meeting whom (§7.3). The disclosure §19.6 does require reaches the participant at capture, not these roles |
| **P24** | **A gateway operator sees their subnet's external traffic** (§11.7) | **Medium, reduced** | Socially trusted is not accountable, and the design ensures no patron sees payload content (§14.2) while a gateway hands a subnet member exactly that one layer up. **The user can now evaluate before routing**: the signed `CatalogEntry` binds the service to what the owner published and carries a declared `data_practice`, and it reaches them at catalog lookup, which precedes any connection (§11.5). **The residual is that a declaration is a claim, not a guarantee** (§1.1), and the operator sees the traffic whatever they declared. Beyond that the remedy is not to use the resource |
| **P25** | **A hosted operator can invert a pairwise principal identifier** (§11.0.2) | Low | They know the resource identity and their own org's keyhashes, so one hash per member recovers the mapping. Deliberate, the scheme withholds network identity from parties who do not already know you, not from the operator you chose |
| **P26** | **A resolution request reveals intent to reach someone before any contact** (`wire-format.md` §7.7) | Medium | The same shape C11's key fetch had **before** batch prefetch addressed it, and **no equivalent defence has been considered here**: the serving node learns who a client wants to find, whether or not anything follows. Unlike the key fetch, no uniform-prefetch defence has been considered |
| P27 | **`AbuseReport.detail` puts arbitrary particulars into a signed, portable object** (§11.6) | **Low, reduced** | Not a disclosure to the recipient, who is the resource owner and already holds the context (see the withdrawn C16). **The residual was portability by a third-party reporter**, and there is no such party: the signer is the owner's own resource, so the object does not leave the owner's control unless the owner releases it. **That choice remains unreachable by any rule** (§1.1), which is why this is reduced rather than closed — a signature still makes forwarded particulars credible in a way an unsigned account would not. **`detail` may carry an application's own record of which of its users complained**, which is where any real personal particular now sits. Bounded at 1 KB (`wire-format.md` §6.3), which limits volume rather than kind |
| P28 | **Source photographs may carry EXIF and contextual background** (§7.5) | Low | See C17. Encryption under the subject's keystream (§7.5.2) means a compliant client holds nothing readable; stripping still applies because a legitimate decryption during verification puts plaintext in the holder's hands |
| **P29** | **A ceremony counterparty holds the victim's raw capture indefinitely** (§7.5) — **substantially answered by §7.5.2** for compliant clients, where the capture is ciphertext the subject holds the key to | Medium–High | Retention is a client commitment with no detection mechanism (P13). An adversary attending one meeting acquires a biometric sample joined to a record naming time, coarse place and social position. The ceremony is a collection event as much as an evidence event, and the victim consents to the second |
| P30 | **A brokered external session may outlive a user's membership** (§11.2) | Medium | **Addressed where an owner reads it** [author, 2026-11-05]: the limit bears on an owner's belief that revoking a membership was complete, so it is said to the owner (`infra-client-requirements.md` §10.5) and not to the member, who has lost nothing and has nothing to act on (`light-client-requirements.md` §8). The network can stop new establishment; it cannot reach into a session running on someone else's terms |
| P31 | **A hostile infra extension is inside the trust boundary** (`infra-client-requirements.md` §9.2) | Medium | Narrowed from a claim about joining separated datasets, which the design does not permit — no binding exposes network primitives to a package. The residual is that **installed code runs inside the boundary the threat model draws around operator conduct**, and whether an isolation mechanism holds against a hostile module is an engineering question this document does not settle |
| P32 | **Client-side caches have no stated lifetimes** — resolved locators, catalog answers, session and capability history, currency queries (§12.6.1, §11.5) | Medium | Each is a record of who a user looked for and when, held on a device that can be seized. **A cache with no expiry is a retention decision made by omission**, and the endpoint-aggregation problem (C9) is what it feeds. Client obligation added; the values are unset |
| P33 | **Multi-device replication semantics are unspecified** (§23.3) | Undetermined | **Answered at §23.3** [author, 2026-09-16]: seeds sit only where their holder put them — the ceremony device, and a desktop restored from the phrase [author, 2026-11-18] — and every other device carries a delegated transport credential; deletion state follows the seed, §7.5.2 making a capture decryptable only when its subject releases a key derived from one; archives, captures and caches go where the storage is, under §13.7.1's envelope. Retention and deletion commitments can be assessed now, being a property of one device rather than of an unspecified set. Severity is left as filed rather than restated |
| P41 | **Witness engagement discloses the intent before anything exists** (§7.1) | Medium | Up to eight of each party's own contacts learn who that party is meeting, the transaction's kind and its start — before the counterparty has accepted, and for meetings that never complete. The ten dismissed at the prune retain what they saw: the intent, the ceremony-id, and one side's optical trace, whose block counts also say roughly how large each party's bundle was. **Accepted as the price of live observation** [author, 2026-10-19]: the recipients are contacts the nominator chose, which is the disclosure model everywhere else; a client should say that engaging witnesses is telling them |
| P42 | **A witness set samples its nominator's knowledge graph** (§7.1.1) | Low | A witness set travels by locator and a locator names the witness's subnet, which invites reading the nominator's memberships off its nominations. **The pool's breadth is what breaks that reading** [author, 2026-10-19]: anyone ever learned of is nominable, lookup-scraped strangers included, so an appearance in a set is not evidence the nominator belongs to that subnet — §3.1.1's personas are suggested at most, never linked. What remains is statistical: many records' sets together sample where the nominator's attention and standing live. The reference pool defaults to the acting subnet's horizon plus met parties as hygiene, and widening is the person's choice |
| **P35** | **An ancestor accumulates a key→position index for its whole subtree** (§15.2.1), so a subnet's root can look up any member without an introduction | Medium | **Accepted, with the boundary stated.** The disclosure content is unchanged — §12.1 already has a locator disclosing patron, depth and subtree to anyone you introduce yourself to, and what changes is that an ancestor stops needing the introduction. **Joining a subnet is a choice to be structurally visible to it**; the property defended is that this never crosses a subnet boundary, which §3.1.1 guarantees by construction. **The memo carries no address**, and that depends on peering being excluded from rootward travel (§15.2) |
| **P36** | **`seqno` gaps disclose out-of-subnet activity** (`wire-format.md` §2.3) | Low–Medium, **largely answered** by the `{series, counter}` split | The threat was that a node sharing **one** counter across two bindings advances it in both, so an observer in one subnet sees jumps it cannot account for and learns the node is active elsewhere. **Distinct from P3**, which needs an observer present in both subnets; this works from inside one. **The `{series, counter}` split answers it** by giving each patron relationship its own series and so its own counter (`wire-format.md` §2.3, `wire-format.md` §4.6): a per-binding counter, which was previously rejected as breaking `seqno`'s double duty as freshness test and stale-cache detector — until the series tag made within-series the only comparison and cross-series unrankable, which is what removes the breakage. **Residuals**: a node that has not yet reissued since binding elsewhere still shares a line, and the *number* of reissues it has taken is itself visible in the chain. See C19 for what sharpens the pre-split case |
| **P37** | **A ceremony counterparty is handed a bundle of the subject's prior counterparties — who they have met, and where each can be reached — and credibility pushes that bundle wide** (§8.1.2, §19.2) | Medium | Selecting the other's verifiers needs a candidate set, and the subject supplies it as introductions (`wire-format.md` §2.3, §5.4): a party's key and the most recent locator held for them, nothing of the meeting — no record, no witnesses, no verifiers, no time. **The disclosure is elective, not compelled** — nobody walks another party's archive, but the incentive runs one way: a bundle holding nobody the selector recognises is worth nothing to them (§16.1), so being believed means showing counterparties in common. **Bounded by design to a handful** [author, 2026-10-11]: the bundle is meant to suffice at a few names, and what it leaves unmet is fished one candidate at a time, in turns, so a party is never asked for its history in the bundle and cannot have it drawn out in successive ones — it accepts the next proposal and stops. **Distinct from P19**, which is the *adoption* disclosure a prospective patron drives by fetching and walking; this one the subject hands over. **Distinct from P2/C2**, which price the verifier set carried *in the record* rather than the pool it was drawn from. **The floor is a real choice**, since what a ceremony gives its participants is a face they will know again (§7), which no bundle affects. Disclosing narrowly costs third-party weight and the counterparty's continuity assurance, not the relationship |
| **P38** | **A filtered catalog query reveals what kind of service the asker seeks** (`wire-format.md` §6.4), to the answering node, whether or not any connection follows — P26's shape at the catalog: interest disclosed before contact | Low–Medium | **The reference client already blunts it** (`light-client-requirements.md` §8): it sweeps a node whole, at each connection and each opening of a subnet it serves, and answers everything else from cache — so what a node observes is that the person opened a subnet it serves, never which kind of service they sought. **Residual**: a targeted type-filtered query from any client remains a dated, authenticated statement of interest in a service class — clinical, employment, family, and repetition makes it a history |
| **P40** | **Offering traversal candidates at a ceremony discloses an IP to the counterparty** (§12.6.3) | Low–Medium | New with the 2026-09-25 ruling that a ceremony in person opened the direct path past the horizon; since 2026-10-24 the counterparty is a contact from the exchange on and the path opens under P17's own rule. **The exposure is chosen rather than bounded**: the counterparty is a party the user decided to meet and §14.1's interfaces put them in the room, and a first ceremony may be with somebody the user has no standing with at all. Residual: §7.6 makes an IP a coarse location signal, so a counterparty met once holds an ongoing one for as long as the address lasts and nothing obliges them to discard it. **The location it yields is not new** — the counterparty was in the room — so C1 is untouched and C24 records why; what the address can add is the carrier behind it. **The disclosure is the price of the exit right** §12.6.3 states — a route no patron carried is a route the counterparty knows — and it is refusable: the ceremony completes without candidates, and `light-client-requirements.md` §4 requires the client to offer it as the disclosure it is |

### 19.5 Queue policy had to settle more than size

A queue needs a retention rule as well as a size bound, and **a size bound is not a
privacy measure**:

| Question | Where |
|---|---|
| End-to-end encryption of queued payload | §14.2.4 — the queue holds ciphertext |
| Whether patron siblings receive queue state | §14.1.6; they do not |
| Deletion semantics after delivery | §14.1.6 — immediate, nothing recoverable |
| Crash-recovery copies beyond deletion | §14.1.6 — none |
| Queue metadata minimisation | §14.1.6 — ciphertext, recipient keyhash and device, arrival time |
| What infra operators may log | §14.1.6 — a commitment, not a rule (§1.1) |

**The point the section was making stands and is why it is kept**: every one of these
was invisible behind "how big is the queue", and a specification that settled size
alone would have read as complete.

### 19.6 Unawareness is a product obligation, not a schema one

**A witness's and a verifier's participation is durably recorded.** A verifier
whose client answers a query permanently proves they previously met the subject;
the response is signed and lives in someone else's record for decades (§8.1). A
witness whose client attests permanently proves neighbourhood involvement. Both
become durable nodes in another person's evidence graph, disclosed to audiences
they never chose, and the subject's countersignature on the query (§7.4.2)
protects the *subject* rather than them.

**Neither is owed a warning** [author, 2026-09-17]. Neither role is a user
action: witnessing is a client watching a ceremony's message flow for conformance
and timing it against its own clock before signing, and answering as a verifier is
a client comparing a presented profile against what it already holds (Appendix
A.3). Consent to perform protocol actions is given by choosing to use the network,
and §7.3 records what a per-query notice would actually convey — who is meeting
whom.

**The obligation that does exist runs to the participant, at capture.** Several
units score badly on LINDDUN's Unawareness/Unintervenability axis for the
same reason: a participant understands "prove we met" without appreciating that
the record durably names witnesses and verifiers and will be fetched by evaluators for
years. The schema cannot fix this. **The
reference client must disclose at capture time what the record will contain and
who will be able to read it.** Not in a policy document, at the moment of the
ceremony — which is the one point in this where a person is present and acting.

**No party can verify this happened.** A client that skips it produces records
indistinguishable from one that does not, and the people harmed are those who were
never told. It is a commitment by the implementer and the only lever available.

### 19.7 Accepted costs

1. **No anonymity or pseudonymity.** Real identity and physical presence are the
   trust mechanism (§4).
2. **Locator topology is disclosed on introduction, and is not meant to be secret.**
   Patron, depth and subtree travel with the address (§12.1). **An ancestor line is a
   participant's identity to the outside world as a member of that subtree** — the
   thing being presented, not metadata escaping alongside it. Supplying an address in
   a different subtree presents a *different conceptual person*, which is why §13.7
   disclaims cross-subnet accountability outright: the archive exists to inform a new
   subnet on joining, not to hold anyone to account across them, and presenting
   different views to different subnets is two histories rather than one edited one.
   **Only the natural person can bridge their positions and regulate between them**,
   and that is where most of a participant's power and autonomy comes from: **at the
   network layer, which is the only layer this claim is about.** The bridge is not the
   person, it is the **device**: P5 already registers it as *"the global correlation
   point the network architecture otherwise avoids"*, and §13.7 already says the
   strongest attack on a multi-subnet identity is device compromise rather than
   anything the network does. So the autonomy is real and it is **endpoint-bound**,
   and whoever holds the hardware holds the join. That is a statement about what the
   protocol declines to build, not a guarantee about where the correlation lives.

   Two residuals, both already registered. With a **single** identity across several
   subnets the bridging is observable to anyone who correlates (C10, §19.8);
   multiple-identity support is the deferred piece that completes this (§13.7,
   and P3 in §19.4). And
   a complete path has **reconnaissance value** to an operator buying edges into a
   region — it shows which candidate relationships collapse onto one cut and which are
   genuinely independent branches. That lowers the cost of the expensive step in
   §17.3's attack without creating any standing, and it is priced here rather than
   concealed.
3. **A rotation destroys unlinkability.** It publishes the predecessor link;
   a fresh Genesis identity is the privacy-preserving alternative (§13.7).
4. **Source-photo retention.** Full photographs rather than templates alone, for
   algorithm migration — sealed under the subject's keystream (§7.5.2), so the
   accepted residual is the release window and the non-compliant holder (P13),
   not storage breach.
5. **Persistent encounter evidence.** Presence facts are immutable; only derived
   standing decays (§16.5).
6. **Visible infrastructure placement** — the ASN, and since 2026-11-06 the
   provider's own zone label beside it, are exposed *so that* concentration is
   observable (§17.3, §3.4). What that buys is a concentration detector
   and not an independence proof: diversity in ASN or region does not establish
   separate legal control, which is the boundary §18.1's compelled provider turns
   on (§1.2.3). **The zone is the sharper disclosure of the two** and is
   accepted on the same terms: it is what makes dispersal remediate a place
   and not only a company, and C8 carries what it costs.
7. **Optional platform-vendor metadata. Superseded by item 13**, and the number
   is kept so a citation resolves here. The doorbell is posted to an endpoint the
   user's own service supplies and no vendor credential exists at the node
   (§14.1.5), so there is no platform vendor left to price; and §14.1.4 does not
   read the choice as a degradation of the trust model.
8. **Patron as communications-metadata chokepoint** (§12.6.3).
9. **No erasure at the evidence layer.** Once distributed among participants,
   patrons and witnesses, a signed record cannot be withdrawn anywhere. Only
   *derived standing* decays (§16.5). This is architecturally intentional and
   inseparable from what presence evidence is for, but it is a **compliance
   posture, not merely a privacy cost**, and in jurisdictions with strong erasure
   or purpose-limitation requirements it likely needs a documented lawful basis
   for immutable evidence rather than a technical deletion mechanism. Less
   developed than the biometric-retention analysis beside it (§7.2).
10. **No cold lookup.** Discovery is social rather than searchable (§12.4).
11. **A single vendor correlates its own resources.** Pairwise identifiers
   (§11.0.2) stop two *independent* vendors comparing identifiers for the same
   person. They do nothing about one vendor running several services, which
   correlates them from account, device and network data it already holds — the
   identifier scheme is not what stands between them.

   **This is expected rather than unaddressed.** Resources vary in what anonymity
   they offer, and **choosing which to admit is part of how a subnet sets its
   security posture** (§11.4). A user more security-conscious than their
   organisation may decline a service the organisation accepts, which is the same
   remedy §11.7 gives for gateways: the network binds a service to what its owner
   published, and beyond that the choice is the user's.

12. **A currency query tells a patron that someone is asking about their
   subordinate.** The fallback for an absent or expired staple (§12.6.5) discloses
   interest — that a party is evaluating, or being introduced to, that subordinate —
   which is precisely what stapling exists to avoid, and repeated queries would map
   relationship formation.

   **Accepted because the reply discloses nothing further and the query is already
   the exception.** An attestation says only that an identity is current in its
   issuer's subnet; it never reports a rotation and never names what replaced
   anything (§9.0). Stapling makes the query rare, and a caller with a stale staple
   asks its introducer first — a party that already knows. What remains is that a
   patron learns someone asked, which is the price of being able to see a fork at
   all (§9.0.2).

   **The body omits a querier field, and that hides nothing from the responder.**
   Transport authentication is mutual (`wire-format.md` §9.1), so the party
   answering knows which identity asked and can join querier, subject and time
   whatever the schema leaves out. **The omission is not a privacy property against
   the issuer**; what limits exposure is frequency, which stapling and
   introducer-first genuinely reduce. *"Nothing is retained on either side"* is a
   commitment under §1.1's test rather than a checkable rule, and it does not reach
   a compelled provider's logging at all (§18.1, §1.2.3).

   **The frequency limiter is the patron's own signature, and a patron can
   invert it by withholding refresh while answering fallbacks** [2026-09-03] —
   the adversarial reading of this acceptance. What holds it: an attestation
   never names its querier, so any fresh one is a reusable staple, and the
   subject can obtain its own directly (§12.6.5): a patron sustaining the
   inversion must refuse its own subordinate while answering strangers, which
   the subordinate sees. Covert only until used; answered by exit (§18.5) —
   or sidestepped entirely by a multi-subnet user, who staples from another
   line (§12.6.5).

13. **A push service learns when a client had mail.** A client that opts into a
   doorbell (§14.1.5) gives its patron an endpoint at a service of the user's
   choosing, and that service sees a body arrive for that endpoint at that time,
   and the frequency pattern that implies. It sees no payload, no sender and no
   count: the body is content-free and encrypted to a key the service does not
   hold.

   **Accepted because it is opt-in, the service is the user's to choose, and
   the alternative discloses more to a different party.** §14.1.4 sets out why
   the timing exposure runs both ways: a client that fetches only on foreground
   tells whoever watches it when its user chose to attend to the network, which
   is the more intimate fact. What is not accepted is a doorbell nobody asked
   for, which is why the default is no endpoint at all.

### 19.8 Correlation register

**§19.1 says privacy must be assessed under composition. This is where that
assessment lives.** Assessment under composition found that the individual
threats were largely already registered in §19.4, and that **the new material was
almost entirely compositional.** Pairs and triples whose ingredients are each
acknowledged and whose join is not.

**Current entries only**, on the same rule as §19.4: withdrawn compositions are in
`change-log.md` and their numbers are not reused.

| # | Composition | What it yields | Severity |
|---|---|---|---|
| **C1** | Witness set + presence timestamp + coarse location | *Who, where, when, and with which organisation* — where a subtree maps to a recognisable employer or group. §19.1's worked example. **Reduced**: the participant locator is removed (§8.1), so the affiliation half now comes from the witness set — a sample rather than a statement of position, and coarse location is withholdable from ten of eleven exchanges (§8.1.1) | **Medium–High** |
| **C2** | Witness set + verifier set, in **one** record | A miniature **temporal social graph**: the subject's present neighbourhood (witnesses) *and* a sample of their past counterparties (verifiers). Repeated records turn samples into a map | High |
| **C4** | Archive prefix + the **new** patron's local topology | **The same archive means different things to different observers.** A counterparty opaque in the old subnet may be a known person in the new one, so *moving* an archive changes which entries are legible and can disclose relationships that were effectively private at origin. **Archive portability therefore has a privacy cost that depends on the destination.** Which nothing in the design said | High |
| **C5** | Queue metadata + heartbeat state | *When someone came online to retrieve a particular message.* Distinguishes daily routine from exceptional activity, and both ingredients sit with the same party, or below it: a compelled provider retains the joined view after the guest's deletion, so the C5 window is bounded by guest deletion only above the hypervisor (§18.1, §14.1.6) [2026-09-03] | High for a patron keeping logs, or a provider retaining below the guest |
| **C6** | Push timestamps + patron queue state | The patron knows what is queued and sends the push; the platform vendor sees the push event. A party obtaining both **aligns network identity with a platform device account** more confidently than either dataset allows alone | High under legal process or platform compromise |
| **C7** | Catalog entry + resource access log + topology | *Role and occupation inference.* A clinical service, code-review tool, family datastore or specialist tracker makes an otherwise pseudonymous subtree **semantically identifiable** | High |
| **C8** | Peering ASN and zone + ordinary provider records | Maps a pseudonymous infra key to a **natural person.** Sharpened by §3.3's rule that each server corresponds to a user, and **sharpened again by the zone** [author, 2026-11-06]: an ASN is a company's whole customer base and an ASN with a zone is that company's customers in one of its places, so the set an observer correlates against is smaller by the ratio of the provider's regions. The placement disclosure is accepted (§19.7) and the zone is accepted on the same terms, dispersal by the pair being what remediates a place rather than only a company (§3.4); this identification consequence was not worked through | Medium–High |
| **C9** | Local face archive + transaction archive, on one device | **§7.5.2 breaks this for compliant clients.** A seized device yields an archive and ciphertext, and the join requires per-counterparty cooperation from the depicted person. **A face-to-key-to-social-history database.** Either store alone is far less sensitive: photos identify faces without network history, the archive identifies keys without biometrics. On a compromised device they coexist and join. **This is the central consequence of P5**, not a separate risk | Critical |
| **C10** | Stable key + catalog + multi-subnet membership | The same person's **services** followed across socially independent contexts — P3's linkage plus P15's fingerprint. **Conditional on a single-identity client**, since the linkage half disappears when a user presents different identities in different subnets | High for such a client |
| C11 | **Single-subject key request** + queue and routing metadata | **Largely addressed** (§14.2.4.5). The serving nodes' keys are prefetched across the trust horizon as a **batch**, so an ordinary fetch names a population rather than a person and carries no intent signal, and the two request forms are structurally distinct on the wire, so a serving node sees which it received rather than inferring motive. **What remains** is the single-subject request a sender makes for a recipient outside its batch, which precedes its message by a short interval: a node sees a request followed by a message or by nothing, so an abandoned contact still leaves a trace. A node's key is not consumed by being served, so there is nothing to deplete | Low–Medium |
| C15 | Pairwise principal + vendor account data + several resource ids | **Accepted, not open** (§19.7 item 11). Pairwise identifiers address cross-*operator* linkage; one vendor running several resources correlates them from account, device and network data it holds anyway, and no identifier scheme changes that. **Which resources a subnet offers is part of how it sets its security posture**, and a user may decline one their organisation accepts | — |
| C17 | Source photograph + archive or locator | **Largely obviated by §7.5.2.** A compliant client holds captures as ciphertext under the *subject's* keystream, so retained EXIF and background are unreadable. **A non-compliant client keeps plaintext, and that is the baseline**: the same bad actor with an ordinary camera app obtains the same thing, which is the test §1.2.1 sets. **Residual**: a compliant holder decrypts legitimately during a later verification, and has the plaintext in hand for that window, which is why stripping remains a client obligation | Low |
| **C19** | **Memo table + per-node `seqno`** | A durable, subtree-wide index of **out-of-subnet activity** for every member. Each ingredient is registered — the table at P35, the counter at P36, and the join is what turns an incidental gap into a longitudinal series an ancestor holds for everyone below it. **Bounded by what a memo carries**: positions and keys, never addresses (§15.2). **Substantially reduced**: a memo no longer carries the subject's own counter, so the join that produced the series is gone — an ancestor sees patron counters, which say nothing about a subordinate's out-of-subnet activity. What replaces it is smaller: field 4's timestamp, retained per current row rather than as a history, so an ancestor holds when each slot last changed and not a series of when it changed before | Medium |
| **C20** | Pairwise fanout deliveries + patron queue metadata | **Latent group membership.** §14.3 is deliberate that a fanout is a set of independent pairwise messages with no group identity on the wire — true at every endpoint, and **not true for the patron**: a burst of same-sender deliveries, tightly timed, to a recurring set is a cluster, and repetition yields the group's membership and cadence. Both ingredients are priced — pairwise expansion at §14.3, the metadata chokepoint at P4, and the join was not. **No traffic-shaping mitigation is specified, and none is promised** | Medium |
| **C21** | Capability set + attachment continuity | **An implementation and configuration fingerprint** at the serving node. Greasing (`wire-format.md` §8.1.1) defeats ossification, not identification: a greased parameter is indistinguishable from an unknown one, but the **real** supported set is visible on every attach, and a distinctive set distinguishes a rare client population or tracks a device across software migrations. P32 prices retaining the history; this is what the history identifies | Low–Medium |
| **C22** | Materialised role table + catalog entry store, at one host | **An operator-readable classification matrix**: person, role, service — topology and trust evidence the operator already holds as inputs (`infra-client-requirements.md` §10.2 derives the table from nothing else), precomputed into the form compulsion or compromise finds most useful. **No new disclosure crosses any interface; the cost of extraction drops.** C7 composes the access log with topology across parties; this is the same yield sitting pre-joined at one | Low–Medium |
| **C23** | Every request class one serving node answers, kept as histories | **An interest graph** [author, 2026-09-18]. A resolution says whom a client wants to reach (P26), a single-subject key request that a message is coming (C11), a filtered catalog query what kind of service it seeks (P38), a currency fallback whom it is evaluating (§19.7 item 12), a publication or deposit that it is making itself reachable. Each is priced alone, and one node answers all of them, so histories of them join into whom a client looks for, listens to and asks about, which no single class yields. §19.1's rule applied to the serving node: the mitigation is one obligation rather than one per class, the state serving needs and no history of the requests that produced it (`infra-client-requirements.md` §1). **And for one address**: the node serving an identity in one subnet answers that subnet's requests and sees that subnet's share; the identity's other addresses are served elsewhere and are not in this history (§12.9) | High for a node keeping histories; the obligation is what keeps it low |
| **C24** | A candidate's IP handed over at a ceremony + the presence the two parties already share | **No location that was not disclosed by standing there, and possibly the network operator** [author, 2026-09-25]. The join that looks alarming is not one: §7.6 makes an IP a coarse location, but this counterparty was in the room, so the geography it yields is geography they already have. P40 therefore adds nothing to C1's third ingredient, and C1's withholding mitigation (§8.1.1) is not weakened by it. **What the address can add is the carrier or ISP behind it**, which physical presence does not imply, which the user carries between places, and which is a handle for parties other than the counterparty. Light clients are recommended a transport order that minimises it (`light-client-requirements.md` §4) | Low |
| **C25** | A patron's adoption topology + the plaintext number each member's device reported | *A contact graph with identifiers in it.* Both halves already sit with the patron: the topology because they adopted, and the number because the member's device handed it over at the meeting so an invitation to the patron's node could reach them (`light-client-requirements.md` §1.5). The join resolves a subnet's members to people reachable outside it. **Unlike every other capture this one has no structural limit** [author, 2026-11-05]: a likeness is sealed under its subject's keys, so a holder retains nothing it can open and the window enforces itself by the subject declining a capture key (§7.5.1, §7.5.2), where a number is plaintext in the holder's hands. **It is ordinary contact information and is kept as long as the contact is** [author, 2026-11-10], so §1.1's test makes nothing about its retention enforceable — what bounds the exposure is that it crosses only the local session between two devices present, enters no transaction, reaches no witness or verifier, and is not handed on when the contact is introduced | High for a patron holding many, and not detectable |

**C4 is the most instructive.** Every other entry composes artifacts held by one
observer. C4 composes an artifact with *the observer's own knowledge*, so the
disclosure depends on **who is receiving** rather than on what is sent. That is a
shape the composition invariant did not anticipate, and it means archive
portability, a feature §16.7 treats as unambiguously good for the user — carries a
destination-dependent cost.

**C9 was the one to design against, and §7.5.2 addresses it for compliant clients.** The architecture works hard to prevent any
network party from joining faces to keys to history; a single compromised device
does all three at once.

## 20. Assumptions and evidence

**This register is curated, not exhaustive, and the difference should be stated.**
A strict reading, one that counts every claim lacking a derivation, mechanism or
source — finds many more load-bearing unsupported claims than the 32 listed in
§20.2. **The load-bearing set is a sum over four enumerated sets, not an
asserted figure**: §20.2's rows, §21's operating points, `wire-format.md` §1.3's
tabled bounds, and whichever of §20.1's rows a reader judges load-bearing. Count
them and the total moves when a row is added, which is the point of stating it
this way. **It is also rubric-dependent**: a reading that additionally counts
every byte-string length, frame size and threshold the wire format states inline
rather than in §1.3's table reaches higher still. The gap between any such
figure and §20.2's 32 is not concealment: it is bounds both documents declare as
chosen operating points and conservative ceilings rather than derived values.

**But "chosen" is a disclosure, not a justification.** Labelling a value chosen
says only that nobody claims it was derived. Every parameter in §21 is therefore
an unsupported quantitative claim in the sense that matters for validation, and
§21's preamble says so.

**What §20.2 lists is narrower**: assumptions whose failure would change a
**design decision** rather than a tuning value. That is the useful cut for deciding
what to test first, and it is why the register is worth reading. It is not a claim
that the rest are supported.

What the design rests on that is not established here. §20.1 records claims
made without a source; §20.2 records claims whose failure would change a design
decision. **The two are orthogonal.** A claim can be both, and the seven that are
(A14–A19, A32) are the highest-priority items in the document.

### 20.1 Unsourced assumptions

**Asserted without an external source.** None is a fact; each is an input this
design currently relies on, and each needs either a citation, a measurement, or
restatement as a parameter to be determined empirically. Listed so they are not
mistaken for established results.

| § | Assumption | Status |
|---|---|---|
| 7.4.1 | Hill-climbing against binary-output matchers needs "thousands to tens of thousands" of queries | Query counts depend on modality, matcher, and information exposed. **Needs a specific cited attack** if used as a security-cost input |
| 7.4.4 | Cross-device face matching gives "a few percent" false-reject rate | NIST evaluations show error rates vary strongly with algorithm, image quality, pose and threshold. **No externally valid figure exists** until matcher, dataset, threshold and capture conditions are specified |
| 1 | Physical-world affiliation profiling is "expensive, manual, per-target work that no single breach short-circuits" | The benchmark the whole privacy target is set against (§1). No comparative investigation-cost study supports it |
| 1 | Moving affiliations off commercial platforms "makes you a materially harder target" | The security argument for the design. Plausible, and no adversary-cost comparison establishes it |
| 1 | Centralized platforms "capture margin in most cases by displacing more local and accountable intermediaries" | The freedom argument. An economic claim about mechanism, not merely outcome, and unsupported here |
| 1.2.4 | Subnet membership is discoverable "roughly as a church or club is" — parity with physical-world discovery cost | The claim the affiliation limit now rests on. The deniability delta is argued and narrowed (spendable only by §1.2.2's third class); the discovery-cost parity has no comparative study behind it |
| 7.6 | Carriers aggregate to a small number of regional gateways | SUPPORTING. Drives the "continental resolution" conclusion for latency; a documented deployment pattern rather than a universal property, and carrier topology varies and is not published |
| 7.6 | Radio access latency runs 20–80 ms | SUPPORTING. Feeds the same conclusion; varies by generation, radio state, operator and load, and the term is ambiguous between one-way, RTT and access procedure. **Tie to a specific technology and measurement** |
| `resource-requirements.md` §9 | A hostile installed extension is a larger attack surface than operator conduct | SUPPORTING. Comparative claim about two surfaces neither of which is measured |
| 3.3 | Infra will deploy "mostly in cloud datacentres", concentrated in "a handful of clouds" | SUPPORTING. Strengthens the case for making ASN/region visible; the concentration signal stands without the prediction |
| 6.2.5 | Bootstrap mutual adoption is a "likely accident" | SUPPORTING. Cycle prevention must work regardless of whether cycles are accidental or malicious |
| 12.2 | "Real early networks will be thousands to tens of thousands of nodes" | SUPPORTING. Characterises expected early operation; the anchor mechanism is stress-tested independently |
| 12.6.5 | "The industry direction is away from long-lived credentials" toward short-lived ones | SUPPORTING. Persuasive background; the local renewal mechanism does not depend on the trend |
| 12.7.1 | "Creating a new identity is cheaper than a rotation" | SUPPORTING. The stronger structural reason is that a Genesis identity has no accumulated history to carry across |
| 14.1.3 | 0-RTT "saves battery" and permits a lazy heartbeat | SUPPORTING. Heartbeat interval is one minute, provisionally; this affects tuning, not architecture |
| 14.1.1 | "A substantial minority" of connections will fall back to TURN relay | Drawn from general familiarity with WebRTC-style deployments, not measured for this topology. **Two mobile peers behind CGNAT is the worst case and the common case here**, so the true fraction may be much higher, which would put the infra economics of §16.6 back in question |
| 7.1 | Randomised motion prompts "constitute the liveness check" against print, replay and generated video | Presentation-attack detection is method- and attack-dependent. Motion and parallax are **inputs** to a PAD system, not a defence in themselves. **Needs evaluation of a named algorithm against a specified attack suite**, particularly for generated video |
| 7.5 | A face crop runs 30–80 KB | Depends entirely on dimensions, codec and quality. **State the assumptions and derive** |
| 7.5.1 | Ageing is modest for adults, severe for minors, "substantial in 24 months" | Degradation with age and particular difficulty with children are supported; the sharp threshold and the 24-month figure are not. **Kept by ruling** [author, 2026-09-02]: the tier needs a threshold, two years is a common one, and it is close enough on several axes, of which face ageing is only one — the figure locates a chosen threshold, it does not derive it (§7.5.1 says the same: a compromise, not an optimum on any axis) |
| B.1 | Face entropy makes fuzzy commitments' security margins weak | Depends on representation, entropy estimate and helper-data construction. **A design concern, not a settled result** |
| 16.6 | Infra costs ~$20/month retail, ~$5–7 marginal to an attacker | Budgeting assumptions. Cloud pricing varies by provider, region and commitment. **Specify configuration and date if used as threat-model inputs** |
| 1 | Account age and engagement are "cheap to manufacture" | The rejection of those scarcity mechanisms in favour of physical presence. No comparative Sybil-cost measurement |
| 1.2.4 | "Disaggregation defeats bulk collection" | The privacy mechanism's headline. The per-target half is registered above; the bulk half has no collection-cost model behind it |
| 1.3 | "Any SaaS supporting enterprise SSO is most of the way to being usable here"; federation "turns an integration project into a configuration task" | The SSO-adaptor adoption path. No representative integration has been exercised |
| 7.1.1 | "A large fraction of the nodes a party would like to nominate are inactive" at ceremony time | Probe-after-selection rather than advertise-and-select. An availability claim with no measurement |
| 11 | "A compromised resource leaks its own data, not the owner's archive" (also `resource-requirements.md` §1) | The credential gateway instead of a scoped archive-read API. A confinement conclusion stated, not demonstrated across interfaces and side channels |
| 3.2 | Span of control is "often quoted near 7±2" for interdependent work, with suitable spans running 2–3 to 20+ | One input to f = 10 (§3.2). Management guidance supports wide variation by managerial role and task; the specific figures are not established as a general empirical result |
| 7.5 | Capture failures within one session are "strongly correlated" | Feeds the multi-frame argument (§7.5). Dependence between similar frames is plausible and independence cannot be assumed, but the strength is unmeasured for this capture process |
| 13.7.1 | Social recovery "has a poor practical record", the usual failure being holders unreachable when needed | Argues against adopting it (§13.7.1). Studies examine trustee availability and recovery usability; none establishes this as the predominant failure mode |
| `resource-requirements.md` §4.1 | "A resource application can be any scale" via per-patron federation | Neighbourhood-scoped resources instead of wider protocol scope. No federated instance has been built |

The 2-year retention parameter (§7.5.1) partly rests on the ageing assumption
above, so its basis is weaker than the surrounding argument implies.

---

### 20.2 Load-bearing assumptions

**Distilled from the claims this design makes without establishing them.**
Most are rhetorical intensifiers or parameter choices. The thirty-two below are
different:
**each supports a design decision that would change if the assumption is false.**
None is currently validated. They are the list to attack first, and the natural
targets for simulation; the last column says what evidence would settle each. **Numbers are never reused**, so the gap at A20 is real
and a citation to it resolves to `change-log.md`, where it is recorded withdrawn;
A23 is superseded in place by A34.

| # | Assumption | What rests on it | If false | Evidence that would settle it |
|---|---|---|---|---|
| **A1** | **Human time is the binding resource for a presence-proof attack** | The entire Sybil defence (§17.3). Ceremony duration is priced in minutes precisely to meter it | If attackers can hire humans at scale cheaply, presence proofs are far weaker than §17.3 claims and the three-legged defence becomes two-legged | A measured attack-cost model comparing human ceremony time with capital/automation scaling, including wages, concurrency, collusion, and ceremony throughput. |
| **A2** | **Most traffic stays within the two-edge trust horizon** | The control/payload split (§12.6.3), f=10 affordability (§3.2), rarity of anchor lookups (§12.2), store-and-forward sufficiency (§14.1.4). **The direct payload path no longer rests on it** [author, 2026-10-24]: it is bound to contacts, not the horizon (§12.6.3) | Apex load, anchor load and push requirements change together, **and relay load becomes (traffic between parties who are not each other's contacts) + (traffic between contacts where traversal fails)**, so if this is wrong the infra economics of §16.6 collapse as well. The single most load-bearing behavioural claim in the document | Traffic telemetry or a representative workload model showing what fraction of payload/control activity falls inside a two-edge horizon. |
| **A3** | **Apex load scales with churn, not usage** | The f=10 cap surviving at scale (§3.2) | The fanout cap becomes a throughput ceiling and the social rationale collides with the plumbing again | A queueing/load model or simulation separating churn-driven control traffic from usage-driven traffic across the hierarchy. |
| **A4** | **Evaluation demand is much smaller than total activity** | Pull-not-push attestation (§15), the biggest scaling decision here | Backbone traffic grows with population. Note this is now framed as an implementation constraint (§15), which is enforceable — unlike the others | Measurements or a workload model comparing evaluation/query demand with total network activity. |
| **A5** | **Presence ceremonies are rare per user** | PQ signatures on presence records (§5), the ~35 KB budget, storage estimates | Record size becomes a real cost and the PQ exception needs revisiting | Field data or a credible usage model for ceremonies per user over time. |
| **A6** | **Verification querying will be routine** | The shared-identity defence (§7.3) | The attack succeeds most of the time. Also enforceable via client default rather than assumed | Client telemetry or a user study showing automatic verifier queries actually occur at the assumed rate in normal use. |
| **A7** | **Infra operators persist for years with their records** | Reliability weighting (§16.6), verification answerability (§7.4.3), the whole "infra silence is not excusable" argument | Infra participation stops being more evidentially durable and §7.4.3's distinction collapses | Longitudinal operator-retention data showing infrastructure identities and their records persist materially longer than ordinary participants. |
| **A8** | **Attackers cannot parallelise physical presence** | A1's teeth (§17.3) | Paid participants, simultaneous ceremonies and colluding witnesses would defeat it | An attack model or experiment establishing the practical concurrency limit on paid/colluding humans performing simultaneous ceremonies. |
| **A9** | **Cross-device face matching FRR is a few percent** | The aggregation rule and threshold design (§7.4.4); also §20.1 | A materially higher rate makes false accusation common; a much lower one makes single-negative policies safe | A specified face matcher, threshold, capture protocol, device mix, and dataset measuring cross-device false-reject rate. |
| **A10** | **Real social graphs are sparse, so honest operators never achieve theoretical packing** | The claim in §17.2 that attacker economics are *worse* than 1:1 for defenders | The cost symmetry becomes exactly 1:1, weakening §17.2's conclusion | Empirical social-graph degree/branching data and packing simulations comparing honest topology with the theoretical f-bounded maximum. |
| **A11** | **Ordinary users will meet face to face often enough for the network to work, and will treat it as worth doing rather than as friction to route around** | The whole Sybil defence, which only works if the mechanism is used (§7.1), and §6.1.1's requirement, which has no unattested fallback to degrade into. **Restated 2026-09-05**: encouraging frequent face-to-face meeting is a design aim [author], so this is not a friction the design hopes users absorb but the behaviour it is built to produce | Users route around the mechanism — meeting rarely, reusing old counterparties, or transferring rather than meeting wherever §6.1.1 allows it, and the face-to-face grounding thins to whatever the transfer path can carry. Note this is the honest-user mirror of A1: A1 prices the attacker's meetings, this one asks whether ordinary people take theirs | A field/usability study measuring ceremony completion, repetition, abandonment, and workarounds under realistic incentives. |
| **A12** | **The facts a composition attack would yield are already obtainable about the target user from existing sources** | The acceptance of composition risk in §19.1 as a *matched* rather than *new* exposure | For any user whose baseline exposure is lower — deliberate minimisers, activists, dissidents, people hiding from someone. The trade is not the one described, and the network creates exposure rather than matching it. **Known false for part of the population**; the question is whether it holds for the intended one | A comparative exposure study for the intended population showing the same relationship/location facts are normally obtainable from existing sources. |
| **A13** | **Users successfully retain and back up their transaction archive** | The second-factor property (§10.2), portability of history to a new subnet (§16.7), and the value of the chain at all | If archives are routinely lost, users arrive at every new subnet as fresh identities and accumulated standing becomes non-portable in practice. The security property survives; the usability does not, and §13.7.1's backup design becomes the whole story | Observed backup/restore success rates for the target client population, including device loss and migration. |
| **A14** | Reconstruction against a binary-output matcher needs **thousands to tens of thousands of queries** | §7.4.1's whole oracle-hardening argument — ceremony binding turns that count into weeks of staged meetings | Also §20.1. If the true count is orders lower, ceremony binding and rate limits do not price the attack out | A cited or reproduced hill-climbing/reconstruction attack against the specified binary matcher, with measured query complexity. |
| **A15** | **"A substantial minority"** of connections fall back to TURN relay | §16.6's infra economics via §12.6.3's direct path | Also §20.1. Two mobile peers behind CGNAT is worst case *and* common case here; a high fraction collapses the cost model | NAT/CGNAT traversal telemetry for the target device/network mix, measuring direct-path versus TURN fallback rates. |
| **A16** | Randomised motion prompts **constitute** a liveness check | Presentation-attack resistance for the whole ceremony (§7.1) | Also §20.1. They are *inputs* to a PAD system; if no algorithm delivers the property, print and replay attacks pass | Presentation-attack-detection evaluation of the specified randomized-prompt algorithm against print, replay, deepfake/generated-video, and relay attacks. |
| **A17** | **Face entropy is low enough** that fuzzy commitments have weak margins | Used to *reject* a mechanism that would retain verification capability without retaining biometrics (Appendix B.1) | Also §20.1. If false, the whole retention design could change. This is the only assumption used to close off an alternative rather than support a choice | A concrete face representation, entropy estimate, fuzzy-commitment/fuzzy-extractor construction, and security analysis including helper-data leakage. |
| **A18** | Ageing is modest for adults, severe for minors, **substantial in 24 months** | The two-year capture retention tier (§7.5.1) | Also §20.1 | Longitudinal face-recognition data by age group under the intended capture conditions, with error versus elapsed time. |
| **A19** | Infra costs **~$20/month retail, ~$5–7 marginal to an attacker** | §16.6's operator pricing and §17.3's static-addressing leg | Also §20.1 | A dated bill of materials and cloud-price survey for the assumed infra configuration, plus attacker consolidation/discount assumptions. |
| **A21** | **Patrons will administer resources.** Hold a connection to a wider system, host an instance, bind roles, carry availability | §11.0.1's federation pattern, and through it every resource application larger than one neighbourhood | The resource-layer sibling of A11: A11 says users tolerate ceremony friction, this says operators tolerate administration. If false, applications stay local or route around the network, and if they route around it, §1.2's product argument goes with them | Operator research or deployment evidence measuring willingness and ability to host/federate resources, bind roles, and maintain availability. |
| **A22** | Protocol-defined high-importance transactions occur **far less often than once per 100 seconds per user** | The capacity argument under the control-plane topology (§1) | If ordinary use is transaction-heavier than assumed, apex load ceases to be dominated by churn and A3 fails with it | A representative transaction-rate model or deployment telemetry for protocol-defined high-importance transactions per user. |
| **A34** | **A former patron's countersignature is adequate evidence in place of a meeting between the two new parties** | §6.1.1's second route, and with it every lateral and vertical shift (§6.2.3) — the alternative being that each such move costs a fresh ceremony | If a countersignature is materially weaker than a meeting, transfers become the cheap route into a horizon that §6.1.1 closed for unattested adoptions, and an attacker who controls one patron moves its subordinates under parties that never met them, where those parties' persons agree, one in-horizon step at a time (§6.2). **Replaces A23, whose premise — that proof of presence is optional — §6.1.1 removed on 2026-09-05**; the question moved rather than closed, from *what is an unattested edge worth* to *what is a vouched-for one worth* | A threat/evidence analysis or experiment comparing former-patron countersignatures with fresh meetings for resistance to malicious transfer/adoption. |
| **A24** | A user accumulates **a few hundred archive records per decade** | The claim that post-quantum archive size is operationally insignificant (§5) | An order of magnitude more makes the archive a storage and bandwidth problem, not a rounding error | A workload/lifecycle model or field data for archive-record accumulation per user per decade. |
| **A25** | An envelope past **~400 KB** is prohibitive rather than merely large | Keeping embedded evidence classical instead of hybrid (§5.1) | If that size is tolerable, the simpler uniform rule (everything hybrid) becomes available | Implementation benchmarks showing the operational/UX/memory/bandwidth cost curve around 400 KB envelopes on target devices and transports. |
| **A26** | A fuzzed profile discriminating **~99% of humans** is the right privacy/utility point | The biometric query representation (§7.5) | Too specific and it approaches court-grade evidence; too vague and verification stops working | A privacy/utility evaluation showing why the chosen fuzzed-profile operating point (~99% discrimination) is appropriate for both matching and privacy. |
| **A27** | A normal presence record carries **~10 logical signers, around 8 of them witnesses** | The ~35 KB record figure and the storage arithmetic that follows from it (§8.2) | Witness counts are a social artifact of how ceremonies actually run. Materially more witnesses and the size estimate moves proportionally; materially fewer and the corroboration the record claims is thinner than modelled | Observed ceremony data giving the distribution of logical signers and witnesses per record. |
| **A28** | **Package authors' incentive runs toward breadth** in permission defaults | The requirement that templates be inspectable in the predicate language (`resource-requirements.md` §7.3) | An economic claim about a party's motivation, asserted rather than argued. If authors default conservatively instead, the inspectability requirement addresses a problem that does not arise | Package-author behavior data (or an ecosystem study) showing default permission requests tend toward breadth. |
| **A29** | **Fabricating a whole fictitious graph is easy**, and convincing synthetic histories are within reach of a motivated party | §1.2.1's deniability property — if fabrication is harder than assumed, correlated evidence is *more* probative and the deniability shrinks | Asserted from the observation that a fabricator holds every key. Nobody has built one, and a graph that survives an evaluator with local reach may be considerably harder than one that survives a distant reader | A working synthetic-subnet construction and red-team evaluation showing the effort required to create convincing fictitious histories. |
| **A30** | **A remote evaluator cannot distinguish a synthesised subnet from a real one** | The same property, and §1.2.2's claim that the discount falls hardest on the classes least able to defeat it | Follows from A29 plus the absence of cold lookup. Untested against an evaluator applying statistical structure analysis rather than key-checking | A blinded evaluator study or statistical distinguishability analysis comparing synthetic and real subnets under the evaluator's allowed observations. |
| **A31** | **To an attacker accountable to no evidentiary standard, cryptographic attestation adds nothing** | §1.2.2's three-class taxonomy, and the conclusion that on-device encryption is the whole defence against that class | A claim about how such parties actually decide, asserted rather than observed. If signed evidence does shift their behaviour, the archive's non-repudiability costs more than recorded | Evidence about how the stated class of decision-makers treats signed versus unsigned evidence in actual decisions or policy. |
| **A32** | **A compromised resource leaks its own data, not the owner's archive** | The credential gateway instead of a scoped archive-read API (§11, `resource-requirements.md` §1) | Also §20.1. A confinement conclusion over every interface and side channel; if false, the read-surface question §11 claims to dissolve returns [author, 2026-09-02] | A complete interface/side-channel confinement analysis and adversarial test showing resource compromise cannot reach owner archive/state beyond resource data. |
| **A33** | **A relying party's clock is good enough to decide whether a staple has expired** | Whether a relying party takes the key it holds as confirmed current under §12.6.5, and with it the claim that short credential lifetimes do revocation's work beyond the horizon. Local timing is unconstrained and other mechanisms use it too — a witness declines a ceremony dated far from its own clock (`light-client-requirements.md` §1.2), so what singles this one out is not that it consults a clock but that a **security** decision turns on the answer | An adversary who can skew a victim's clock backwards extends a stolen credential's life at will, and expiry stops doing revocation's work for that victim. The error is asymmetric: skew forward costs only availability, so the dangerous direction is the one an attacker prefers, and a party has no second source to check its clock against | A clock threat model and target-device measurements establishing acceptable skew/tamper resistance for expiry decisions, including backward-skew attacks. |

**§20.1 and §20.2 are orthogonal registers.**
§20.1 records what is **unsourced**; §20.2 records what is **load-bearing**. A
claim can be both, and **A14–A19 and A32 are.** Which makes those seven the
highest-priority items in the document, since they are simultaneously
unvalidated and structural.
Neither register subsumes the other.

**Vignettes citing these assumptions**: A1 → V4 · A2 → V2 · A8 → V4 · A11 → V5 ·
A12 → V6. Changing an assumption obliges a check of every vignette citing it.

**A4 and A6 are different in kind from the rest.** They are things the reference
client can be *built* to satisfy rather than facts about the world. Converting an
assumption into a constraint is generally the cheapest way to discharge it, and
worth checking for the others.

---

## 21. Parameters

**Almost every value here is a chosen operating point rather than a derived one.** The exception is the soundness condition λ < 1/f, which follows from the arithmetic of §16.2 rather than from a choice — what is chosen is any particular λ satisfying it, and §16.2 records that satisfying it is necessary rather than sufficient. Every other
value is an unjustified quantitative claim in the strict sense: the document explains *why each parameter exists* and *what it trades
off*, and for none of them does it show that the number is right.

**That is the honest position for a design with no deployment**, but it should not
be mistaken for validation. Each of these is a hypothesis about an operating point,
and §20.2's assumptions are what would have to hold for the choices to be sound.
The parameters most exposed are those an attacker can probe (§21.1.1 sorts the
unset ones by that criterion, and the same reasoning applies to the set ones).

**Read the Basis column carefully.** Values are marked
**derived** only where the document supplies a calculation that produces them.
Most are **chosen.** A judgement with stated rationale, which is not the same
thing. `L`, `S`, `h_store`, `h_process`, the retention window, `min(n/2,10)`, the
image count, the geohash default and the currency lifetime are all **chosen**,
not derived.

| Symbol | Meaning | Value | Basis |
|---|---|---|---|
| f | Max subordinates per node | 10 | Span of control ~8 + headroom; Dunbar scale at a two-edge walk (§3.3) |
| L | Non-infra subordinate levels beneath an infra node | 2 | 110 users before infrastructure is required |
| S | Anchor **guideline** (subtree size) | ~500,000 | Not a status boundary, any ancestor may serve as anchor; caching is per-node policy (§12.2, §12.7.3). Yields ~120k widely-cached anchors at the 60B stress scale |
| h_store | Topology storage horizon | 2 | the 221-node horizon at f = 10, of which 110 are the node's own downline (§15.1) |
| h_process | Process-and-discard horizon | 3 | ~1,110 nodes of downline (§15.1) |
| — | Cross-tree peers per infra node | ≥2 **recommended** | For fault independence — hierarchical replication has cut 1. **Not required**: peering is voluntary and zero peers is a supported, degraded state (§6.3, §12.7.5) |
| λ | Trust decay per hop (if decay metric used) | < 1/f | Convergence requirement (§16.2) — **necessary, not sufficient**: f bounds subordinates, not §16.2.1's acquaintance degree |
| — | Verifiers sought per subject | min(floor(n/2), 10, \|candidates\|) | A reasonableness criterion — n is the subject's own claim (§8.1.2); candidates = distinct prior counterparties (§8.1) |
| — | Capture retention | 2 years | Schelling point; §7.5.1 |
| — | Images per capture | 3–5 **retained** | Guided variation, not burst; taken at prompts spread through the enforced duration, most samples discarded (§7.5) |
| — | Face-present ratio over the ceremony | ≥ 90% | The counterparty's continuous presence, enforced by each party for itself (§7.5) |
| — | Longest gap with no face | 20 s | Above it the meeting is abandoned; the sample lookback must exceed it (§7.5) |
| — | Location precision | geohash 3 (default) | ~156 × 156 km; precision 4 is ~39 × 19.5 km (§7.7) |
| — | Presence record size | ~35 KB | 10 ML-DSA-65 signatures + body; 26–48 KB across parameter sets (§5, §8.2) |
| — | Currency attestation lifetime | ~10 h | Security parameter, not a cache knob; Kerberos-anchored (§12.6.5) |
| — | Ceremony duration | **≥ 4 minutes**, witness-enforced | Meters human time, the scarce resource; measured by each witness from its own receipt of the request (§7.1) |
| — | Heartbeat interval | 60 s | **Provisional** [author, 2026-11-17]: the value a node advertises, to be retuned under heavy real-world use, the failover threshold moving with it (§14.1.2) |
| — | Heartbeat liveness threshold | 3 consecutive missed intervals | Below this a client does not fail over (§14.1.2); three minutes at the interval above |
| — | Default transport port | 7431/udp | Overridable per `NetworkPoint` (`wire-format.md` §9.2) |
| — | Delegated transport credential | 48 h each, a run of 45 | 90 days end to end. The run is what lets an instance serve while its operator's device is asleep, and is the horizon a seized store inherits (§12.6.5). Chosen, not derived |
| — | Anchor hysteresis | promote at S, demote at S/2 | So a boundary node does not flap (§12.2). The ratio is chosen |
| — | Board post, largest | 16 KiB | **Provisional** [author, 2026-11-23]. Rides a control frame, which bounds it at 64 KiB (`wire-format.md` §10.3) |
| — | Board queue per node | 100 MB | **Provisional** [author, 2026-11-18]: about 6,400 posts of the largest size, first in first out, with no time limit (§14.4) |
| — | Board pool per subnet, on a client | 50 MB | **Provisional** [author, 2026-11-18]: oldest first by the post's own date (§14.4) |
| — | Board reach, default | `+2/-2` | What a client offers before the writer changes it [author, 2026-10-27] (§14.4) |
| — | Board reach upward, base | 2 | What every member may post; each level of node-running downline adds one [author, 2026-11-18] (§14.4) |
| — | Anchor index budget | 25 MB | Sizes the keyhash-only index at ~6 MB for 120,000 anchors and rules out full keys at ~40× that, ~9.5× the budget (§12.2). Chosen |
| — | Maximum `finalized_at` − `started_at` | **24 hours** | Bounds chronology poisoning: every envelope signer's chain must clear a record's `finalized_at`, so an unbounded one freezes the victim and every witness. Structural, since it compares two fields in the record rather than either against a clock (`wire-format.md` §3.2) |

### 21.1 Unset parameters, the implementation checklist

**This table lists the design's parameters.** A bound that is optional or local
policy for a single component — a client's clock tolerance or cache lifetimes,
a node's rate-limit values or retry backoff, a buffer bound — lives with its
mechanism in that component's document and is deliberately not repeated here:
keeping two tables in sync is one more surface for error [author, 2026-09-02].

Grouped by what settling each requires.

**Needs a security argument.** Each of the following bounds an attacker, so a value chosen
for convenience buys convenience at the cost of the bound, and because an attacker
selects which deployment to attack (§21.1.1), the cost is borne by everyone rather
than by the chooser:

| Parameter | Section |
|---|---|
| ~~Peering flow capacity relative to a hierarchical edge~~ — **dissolved 2026-09-04** (§16.2.1): the metric distinguishes inside the horizon from beyond it, never edge kind from edge kind, so there is no ratio to set | §16.3 |

**Needs measurement under load.** Performance parameters, safe to tune:

| Parameter | Section |
|---|---|
| Queue **cap value** only. *(Retention, sibling replication, ceiling behaviour, crash-recovery copies and operator logging are all settled, §14.1.6)* | §14.1.6 |
| Replication depth beyond the floor | §3.4 |
| Contact-locator and negative cache TTLs | §12.5 |
| Resolution cache TTL, how long a cached intermediate address stays valid | §12.6.1 |
| Anchor caching threshold per node | §12.7.3 |
| Periodic re-score cadence for time-dependent predicates | §11.4 |

**Needs a policy decision.** Local, and legitimately different per node:

| Parameter | Section |
|---|---|
| Inactivity-decay function | §16.5 |
| Negative-evidence threshold and inconclusive band | §7.4.4 |
| Queued verifier-reply patience | §7.4.3 |

**Needs an encoding decision.** Wire-format work: **none remain.** The last was
capability parameter ids, resolved by deriving ids from namespaced names so that
nobody assigns them (`wire-format.md` §8.1). The heading is kept because the category
is real and the next unset parameter may fall into it.

#### 21.1.1 How provisional a provisional value is

**"Take a provisional value and tune later" is true of most of these and false of
some.** The distinction is whether a later change costs one operator a
reconfiguration or costs the network a flag day.

**Freely tunable, forever.** Each node chooses independently and may change its
mind; nothing coordinates. Anchor caching threshold, inactivity-decay function,
negative-evidence threshold, replication depth beyond the floor, cache TTLs, the
periodic re-score cadence for time-dependent predicates, and
the **queue's per-subordinate storage cap**. These are §16.1's pluggable-policy
territory and were never going to be fixed.

**Not on that list, deliberately.** There is no durable query log to set retention
for — only an anti-oracle counter expiring with the ceremony window (§7.4.1), and
**an undelivered message's retention is not tunable at all**: it is indefinite by
decision (§14.1.6), and what a node chooses is the storage cap, a different
quantity. The time a *delivered* message is kept for the identity's other
devices, and how often a node's key for a recipient rotates (§14.2.4.3), are
freely tunable and ship at thirty days and one day.

**Set by one side, obeyed by the other.** Heartbeat interval: the serving node
states it in `AttachAck`, changeable per relationship at the cost of a
reconnection. The queued verifier-reply patience is **not** in this class — it
is the querier's own patience, local policy, transmitted to nobody.

**Effectively fixed by first deployment.** A parameter hardens when **a party other
than its chooser depends on its value**, and hardens hardest when that party is an
adversary who can select which deployment to attack, because then the weakest value
deployed anywhere is the one that matters, and choosing well locally buys nothing.

**No unset parameter is currently in that class**: a current fact, not a permanent
property. The test for the next parameter added: **does someone other than its
chooser depend on it** — an attacker choosing where to attack, a peer parsing a
number, a consumer reading a published figure? Local performance knobs stay soft
indefinitely.

---

## 22. Open for v1

**Everything that must be settled before an initial release, gathered here so it need
not be reassembled from six registers.** What is wanted in a *later* release is §23;
nothing in that chapter blocks anything in this one.

**The identity, presence, routing, messaging and resource layers are
specified.** Every transaction, record, signature rule and encoding is
specified. What remains is parameter values, policy tuning, product behaviour, and one
implementation attempt.

**Nothing here blocks writing code.** The classification below says what each item
does block.

---

### 22.1 Blocks a subsystem — none

**Resource interaction is specified on both halves.** The catalog path —
registration, query and reply, entry lifecycle as local state (`wire-format.md`
§6), and the request/response path — `wire-format.md` §11's normative evaluation
order and refusal behaviour, with the role row consulted as a lookup.

---

### 22.2 Decide during implementation

- **Nine unset parameters** (§21.1), sorted in §21.1.1 by how provisional they
  actually are. **None is currently in the class that hardens on first deployment**,
  which is a change worth noting rather than a permanent property.
- **`§14.2.4`'s remaining caveats**: the split seal's composition wants an
  analysis of its own, and §5.2's crate maturity applies.
  **Payload-type demultiplexing is settled** [2026-09-30]: `wire-format.md`
  §7.10.1 registers the kind tag and its thirty-six values, the ceremony's own
  conversation (§7.1) among them and the arranging of an adoption after the
  record with it.
- **The canonical biometric profile** (§7.5) is settled but for its fuzzing
  algorithm. **Cross-client verification depends on the whole set**: a fuzzed
  profile one engine produces must be comparable by another's matcher, or
  verifier queries only work between clients sharing an implementation, which
  is why each part is a **standard** rather than a local choice [author,
  2026-10-13] — each decides what crosses the wire, or what another client's
  matcher must be able to read. **The extractor and matcher are chosen**
  [author, 2026-09-29]: OpenCV SFace, int8, with YuNet for detection and
  alignment — 112×112 input, a 128-dimension template compared by cosine
  distance, and Apache-2.0 for code and model weights alike. The rule that
  selected it: the model weights themselves must carry a permissive grant from
  their distributor, most published face models being trained on
  research-restricted data whatever their code licence says. **The template
  registry entry and the sealed store's AEAD parameters are chosen too**
  [author, 2026-10-16]: `face/sface-int8-v1` at version 2 (§7.5) and
  XChaCha20-Poly1305 with a stored random 24-byte nonce (§7.5.2.6). **The
  fuzzing algorithm has a candidate and waits on a measurement rather than a
  preference**: §7.5's target is discrimination from about 99% of humans, the
  reference client quantises the template to `int8` after seeded noise per
  component, and the noise figure is provisional until one has been measured
  against that target (CAP-016). **The matching
  threshold is not among them** [author,
  2026-10-13]: where a verifying client reads its verdict is internal to that
  client and enforceable by nobody (§1.1), and what travels is the verdict
  rather than the score, so an implementer may be more or less selective than
  the reference client — which documents its own pair, its reasoning and its
  prior art. *The channel and size question
  is closed: any channel carries 32 bytes.*
- **Queue cap value** (§14.1.6), freely tunable per node.

---

### 22.3 Open items held in other documents

**Not absorbed, because each belongs to its own document's authority** (Appendix A).
This chapter names them; the obligations stay where the party bound by them will look.

- **`wire-format.md` §13** — the queue cap value, which §21.1.1 classes as freely tunable.

---

## 23. Deferred to a later version

**Nothing here blocks anything.** These are areas the design does not address at all,
or addresses only to record that it will not — distinct from §22, which is open
questions about specified mechanisms that must be settled to ship.

**Deferred by decision is not the same as unanswered**, and the deferrals are kept
here rather than in Appendix B because a standing choice that could be revisited reads
differently from settled history. An appendix entry says *this was decided against*; a
line here says *this is not being built yet*.

### 23.1 Deferred by decision

- **Autonomous participation** and the attention question depending on it (§23.2). Not to
  be implemented in this or any intervening version.
- **Transaction types beyond the current six** (seven numbers allocated; type 6
  is a tombstone). ~~And multiple identities per client~~ — **built 2026-11-07**
  [author] and struck from here; it was a client-scope exclusion rather than a
  protocol limit, and the client scope changed.
- **Reviewing a candidate's presence records to form an initial trust state**
  (§16.7). Not in the initial release [author, 2026-11-09]: *"it demands a level
  of platform sophistication which an initial adopting public won't have and will
  in the near term just add complexity to the interface and dissuade adoption."*
  **Part of the fully realized design**, which is why §16.7 still describes it:
  what is deferred is the building, not the intent. The mechanisms beneath it
  stay — a presenter serves its own archive, a recipient verifies the structure
  of what it fetched — and until the review is built an evaluator's initial trust
  state is what §16.2 reads from its own copy, asking nobody. Revisiting it means
  the interface work, not a protocol change.
- **IPv6 endpoints and prefix-based reputation** (§4). v1 demands IPv4; the
  /64 unit, NLRI encoding and prior art are recorded with the deferral.
- **Hard-fork departure and forwarding** (§4). Not in v1: it needs a delivery
  notice that was never specified, is unenforceable, and costs a post-departure
  pointer. Revisiting it means specifying the notice and accepting the linkability
  window.
- **Upline queuing for an unreachable section of the tree** (§14.1.6). Not in
  v1: the mailbox is one node and siblings hold no queue state. If it is built,
  the shape is that a sender whose target's serving node is unreachable probes
  the siblings under the same grandpatron, or the grandpatron queues, and so on
  upward, and the queue gains **a second partition for non-local traffic**, so
  a higher-tier node holding for an unreachable section of its subtree does not
  become a denial-of-service surface against its own subordinates' traffic. A
  synchronised queue across siblings, or a hosted mail queue beside the node,
  would add cost and a correlated availability dependency for what it buys.
  Revisiting it means re-reviewing most of §14.

---

### 23.2 Autonomous participation, and attention as its denominator

1. **Autonomous participation. DEFERRED BY DECISION, not to be implemented in
   this or any intervening version.** To be revisited only if autonomous agents
   become a practical reality. The *delegated* case is closed regardless: §11.3
   makes a delegated agent a resource, so it consumes no subordinate slots,
   confers no down-line credit, and cannot accumulate standing of its own, not
   by rule, but because a resource cannot attend a ceremony. The open question, if
   it ever matters, is **what "presence" means for a persistent self-directed AI**
   bearing its own costs.
   One candidate is that persistent occupancy of specific physical hardware is
   the analogue of embodiment, which would make such a participant infra-tier by
   construction (§3.3). But hardware attestation depends on trusting a
   manufacturer, reintroducing exactly the global trusted party the design
   rejects. Unresolved.

2. **Attention as the denominator of agent trust. DEFERRED with autonomous
   participation above.** It is
   a question about autonomous participation, which is not to be implemented in
   this or any intervening version. Retained because the hazard is worth
   remembering if that ever changes. An agent that persuades its
   principal to physically meet someone demonstrates real substance, since the
   principal/agent relationship normally runs the other way (agent expends work
   to save human time). This makes agent standing denominated in human
   attention, the scarcest resource in the system, and therefore a good
   unit. **The hazard:** it rewards agents for spending their principal's time,
   which is adversarial to the principal's interest. Any such metric needs a
   counterweight, or agents optimise for pushing humans into meetings.

### 23.3 Multi-device

**Storage is solved; durability is a host property.** §13.7.1's envelope
encryption makes the archive safe in untrusted storage, so password managers and
consumer cloud sync carry it as an opaque blob — building private replication would
add new attack surface to duplicate a solved problem. Durability varies by host:
native storage persists until deleted, excepting cache locations the platform
may reclaim; a WASM runtime persists only as the host
configured it, since WASI confers no ambient filesystem access; browser storage
(OPFS, IndexedDB) is evictable under pressure unless persistence is granted.
Because the archive is a second factor (§10.2), a client that can be silently
evicted must treat §13.7.1's backup as mandatory rather than advisory, and tell
the user so. Practical limits: photo stores reach hundreds of MB, awkward for
attachment quotas, and **the reference client honours declared retention across
backup and restore** (§13.7.1's scan-on-import) — client behaviour, not a
guarantee anyone can check.

**Concurrent devices fork the user's own chain, and the fork is repaired by merge
rather than prevented.** §10 makes the archive a hash chain, so two devices
appending concurrently fork it silently — a semantic conflict no generic sync tool
can resolve, since back-pointers are countersigned and cannot be rewritten into one
sequence. The hazard is unintentional loss: a ceremony performed on one device
absent from the branch later presented, not deliberate partition, which §13.7
permits. §10.3's merge resolves it: a transaction following a fork carries
back-pointers to both heads, so concurrency is legal, **offline signing works**,
and the merge is self-describing — an evaluator learns the structure from the
record itself. Devices may share a key or hold their own; the choice is ordinary
key management, not an archive constraint.

**An infra operator is a multi-device user by construction**, and their instance is
one of the devices — a device of theirs rather than a server they hold an account
on, running different software in a different network role. **It does not hold
their seed.** An instance mostly runs on infrastructure its operator does not
physically control, so it carries a credential its operator's client delegates to
it for a window, and the key that signs as them stays on the device that performs
ceremonies. What the instance emits unattended, a subtree acknowledgement and a
currency attestation, it signs under that credential (`wire-format.md` §8.2); what
advances an archive it never signs [author, 2026-09-21]. **So this section is not an edge case for people who
own two phones**: it is the ordinary condition of everyone in §3.3's tier. *(Three prevention shapes — a single
primary device, a head-check before signing, published per-device key bindings —
are superseded; Appendix B.1.)*

**Two devices of one identity replicate on contact** [author, 2026-10-16],
**and contact means the local interface** [author, 2026-11-15]. Which device
holds what is settled above; what remained was how a person understands an
archive spread over several of them, and the answer is that mostly they
should not have to: a device that knows another is behind brings it to the
latest dataset — §10.3's merge where the two have forked, a plain append
where one is simply short — across `wire-format.md` §14.3.3's interface,
where the two are side by side on one LAN or on the ceremony's encrypted
link, and each holder acknowledges the hand-over on their own device. **Never
over the network, and never because a device presented a credential.** §10.2
makes the archive a second factor precisely because a key thief holds the
key and not the device; a carriage that sent the dataset to any device the
identity key had delegated to would hand the thief the branch §10.3 says
they cannot have, and the contacts and sealed captures with it. The local
carriage closes that path with the property §14.1 already rests on,
physical presence, and the acknowledgement is the one a ceremony already
asks of a person. No new permission arises: the subject is reading its own
archive.

**The latest dataset is the whole of it** [author, 2026-10-16]: the archive, the
derived view the client keeps beside it — contacts, held locators, profiles —
and the sealed captures; **and the nodes agreed to, with the addresses each
agreement names** [author, 2026-11-23], so the device given the dataset attaches
where the one that handed it does. Each is taken as the receiving device's
agreement, replacing its own for that node, and none it holds is withdrawn.
**Not the catalogue** [author, 2026-11-15]: rather than
one device's view of what is available replicated to another, each device
sweeps every patron it attaches to for the roles available now (§11.5), which
cannot fall out of step with what a sweep would show, and tells that node of
both devices as devices of the identity under it. The reason is that a
person's one ceremony device is not guaranteed: having several is ordinary, and
what is ordinary about it is that only one of them is powered up and on the
network at a time, so the device that is up is the only one that can be current
and the one that was down has to be caught up from it rather than from the
network. **The classes stay where this section puts
them all the same**, because what crosses is the dataset and not the identity
seed. **A new signing device is brought up by the person and not by another
device** [author, 2026-10-16]: the seed is restored by its holder, and no
object carries one over a contact. The delegated devices that hold a transport
credential acquire none either, so a device given the dataset and not the seed
can read everything and sign nothing under the identity's keys. How the holder
keeps it and puts it on a new device is the client's and not this document's
(`light-client-requirements.md` §2). **No capture seed crosses either, because
none is kept**: a capture key is derived from the identity when its subject
wants it (§7.5.2.6), so the device holding the identity can release for any
ceremony whose record it holds. The captures that cross are ciphertext: a replica of a sealed capture whose key its subject
has stopped releasing is as inert on the second device as on the first, so
replication copies the seal and **deletion remains the destruction of the key**
(§7.5.2).

**What is left for a screen is therefore the residual delta alone** — the
transactions one device signed while the other was offline or out of reach —
and presenting *that* is a product decision (`light-client-requirements.md`
§4.2, PRD-09). A device list enumerating what each holds is not what a person
needs when the devices keep each other current.

**Residual.** A user who never merges leaves branches outstanding, and an evaluator
seeing one branch sees a valid truncation — permitted and self-defeating (§10), so
no rule is needed; the reference client merges automatically on noticing
divergence, since the user has no reason to want otherwise. Replication weakens the
second factor arithmetically, and merging does not change that: **a user who syncs
their archive to three devices has three places to lose it from** (§10.2). **The
reference client holds that count down rather than warning about it**: it prompts
for a backup until one exists and offers the infrastructure tier until an instance
does, so the ordinary shape is a device and a store, with an instance beside them
for anyone in §3.3's tier. Past three is the unusual case by construction, which
is the whole of the shaping needed: a warning about replication a user has not
performed would be noise.

**Which device holds what is settled** [author, 2026-09-16; a desktop,
2026-11-18]. **The identity seed sits on the devices its holder put it on, and
nowhere else**: a device that performs ceremonies, and a desktop its holder
restores from the phrase. An instance and a terminal instrument each carry a
delegated transport credential instead, and so does a desktop paired from the
phone (`wire-format.md` §14.3.3). **A desktop is brought up either way**
[author, 2026-11-18]. Paired, it reads everything and signs nothing but a post
on a subnet's board [author, 2026-11-24], which enters no archive and which it
signs under its delegated key with the delegation beside it (§14.4;
`wire-format.md` §10.3.1), holds no identity seed and therefore **reopens no
sealed package** (`infra-client-requirements.md` §9.4), and **it
holds every identity the phone held at the pairing** [author, 2026-11-23], each
under a transport key of its own (`wire-format.md` §14.3.3); an identity removed
from either device afterwards stays on the other. **Its run is renewed by pairing
it again** [author, 2026-11-27], and what it holds carries over to the run that
follows rather than starting afresh. Restored,
it is a signing device of the identity as the phone is, knows only the nodes its
holder introduces it to, and receives what those nodes and its peers serve it
from then on (§6.3). Restoring is for the desktop the phone never shares a
network with — a workstation wired behind a firewall — where no local carrier
joins the two.

**An enrolled instance may be unassigned** (`infra-client-requirements.md`
§4.4): it holds a valid delegated credential from its operator without serving
any subnet yet, publishes no endpoint record, and waits until assigned by its
operator or selected as the serving node during an adoption as patron.

**A node introduces a restored device to the identity's place under it, by
the one record that put it there** [author, 2026-11-19, 2026-11-20]. The
identity's whole state — its peers, its meetings, its memberships elsewhere —
comes back from a backup or from a ceremony device and from no node, for the
reasons above. What a node holds of the identity is another matter: the
adoption that placed the identity under it, which both signed. The node answers
every attach by the identity with it (`wire-format.md` §8.2), and the device
checks both signatures itself and takes its position from the record's locator
as it would from its own archive, so the node is believed about nothing the
identity did not sign and nothing of anyone else's crosses. **A member whose
patron runs no node is answered by the node that serves them both** [author,
2026-11-25], with the adoption the member and that patron signed, which that
node keeps as the record in force for that relationship
(`infra-client-requirements.md` §4.3); the device checks it the same way, the
patron's signature under material the node's replay brings. The subnet's
profile and the node's siblings reach it as they reach any member (§14.1.2,
`wire-format.md` §7.11). **This returns standing and not history**, the distinction §10.2
draws for a rotation, and it reaches only as far as the subnets of the nodes
the device is introduced to. The catalogue follows from the same proof: a node
sweeps (§11.5) for the identity a device has proved, and not for a device it
has a record of.

**No per-capture deletion state has to be allocated**, because §7.5.2 makes a
capture decryptable only when its subject releases a key and **the ordinary
control is withholding rather than erasure** (§7.5.2.3): the retention the
record declares travels with the record, every device of theirs declines on the
same terms, and the decision is the subject's standing one rather than a secret
that has to agree across devices. **What a subject deletes to make a window
final is the archive itself** (§7.5.2.3), and that is ordinary cross-device
deletion with nothing special about captures in it — a device still holding
that window still holds the pre-commitments, so a sequestration reaches only as
far as the deletion did. **Archives, sealed
captures and caches go where the storage is**, §13.7.1's envelope being what makes
anywhere safe to put them, and a personal computer is the obvious place: a phone
is lost, broken and stolen, and neither the transaction record nor the captures
should go with it. Such a device, paired rather than restored, holds
ciphertext under the identity's own key, which it does not hold, rather than a
seal under a platform's key storage — **a cold store for the archive and the
captures rather than a live client for them**,
which is why it needs no enclave to be safe (P33). One restored from the phrase
holds the key as well, and its seal is the client's custody
(`light-client-requirements.md` §9), as the phone's is.

**A delegated device is nevertheless a payload endpoint**
[author, 2026-09-22]. A desktop's anticipated use is duplex interaction with
resources, and resource types used chiefly from a desktop are expected once the
network serves as a team's intranet, so a device that could read nothing sent
to its holder would forfeit the case it exists for. **It is an endpoint of the
identity and not of its own** [author, 2026-11-19]: a message is sealed to the
person and never to a device (§14.2.2), so a paired desktop receives the
identity's encryption key with its transport credential, across the same local
interface, and its serving node hands it what is queued as it hands any device
proving the identity. It reads every message and still signs nothing under the
identity's keys, and no sender learns that it exists.

### 23.4 Test vectors, and what a test suite would add

**The test vectors are canonical** (`test-vectors/`) [author, 2026-10-02].
They are spec-derived and generated, every computed value reproduced by a
second harness in another language over independent cryptographic
implementations, traced by ten clean-room implementation reviews against
independently written code, and regenerated under the specification pins
whenever the encoding changes. **That is the whole of the bar.** An
implementation is held to the corpus byte for byte (`functional_tests.md`
SCH-023), and a disagreement between a vector and a specification is a
finding against one of them. Both sides of the reproduction share an
author, so an interpretation both encode would pass both, which is what the
set's stated interpretations and the clean-room reviews exist to catch. Cross-artefact drift is this project's dominant failure mode, and the
pins are what hold the vectors to the specification rather than freezing
either. Vectors do not block *building*; they are what **demonstrating** that
two implementations agree rests on. **Tests written by the author encode the
author's misunderstandings**, which is why the set states every interpretation
it had to take, and why the reproduction and the reviews are the bar rather than
the author's own confidence.

**A test suite is the natural successor to §22.** Implementing a mechanism asks
*can this be written?* and stubs the error paths; a test suite asks *what should happen when the input is wrong?*, which is exactly where those
stubs were. Expect a different class of defect — boundary values, error paths, and
rules that conflict only on malformed input.

---

## 24. Suggested build order

1. Two nodes exchanging one authenticated message: transport and PQ KEM
   handshake, client dialling outward to a statically reachable infra node.
   **No NAT traversal needed for this step** (§14.1.1), control traffic is always
   client-to-infra. Everything else assumes this.
2. Adoption, departure and disavowal transactions + the local topology table.
   **Build the archive chain from the first transaction** (§10), back-pointers
   cannot be retrofitted onto records whose counterparties have already signed.
3. Anchor set gossip and the resolution sequence (§12.3).
4. Sibling replication, then cross-tree peering.
5. Reference flow-based trust metric + conformance test (§16.2, §16.4).
6. Proof-of-presence ceremony and record (§7–7.3).
7. Verification-by-query and the local face store (§7.2–7.3).
8. Rotation adoption (§9), depends on 7, since the local photo archives are
   the rotation substrate.
9. End-to-end payload encryption (§14.2) — **the split seal** (§14.2.4),
   composed from hybrid encapsulations the transport already uses. Independent of 1–8 and
   can proceed in parallel once transport exists. **Leaf-to-leaf only**: patron and
   resource endpoints are covered by step 1's transport handshake.
9b. **ICE for the direct payload path** (§14.1.1), with the serving infra node as
    STUN and TURN. The relayed path must work first: direct is an optimisation
    over it, and a substantial minority of connections will never get it.
10. Resources (§11): object, catalog, abuse reporting and the request path are
    all specified — a `ResourceRequest` stream on the existing session, ordinary
    HTTP on the node-to-service leg where one exists (`resource-requirements.md`
    §3, `wire-format.md` §11).

Existing stacks (libp2p, Iroh) can absorb step 1 if the novelty is elsewhere —
and it is. Prior art worth reading rather than rediscovering: **Secure
Scuttlebutt** (closest philosophical relative — gossip, local trust, no global
consensus), **Freenet's darknet mode** (friend-to-friend small-world routing),
**Advogato** (attack-resistant trust metrics), and **BGP** (internet-scale
routing on purely local policy, including its failure modes).

---

---

## Appendix A. Document conventions

### A.1 Where invariants live

**A security or fairness invariant is stated in role terms in this document; the
wire format states its encoding.** Both are needed, and they are not
interchangeable. A rule expressed only in terms of a message type or field name
dies silently when the identifier is renamed or the taxonomy changes. The test:
**would the rule still be true and still findable if every identifier in the
document were renamed?** The usual shape is *invariant in italics, then "Present
encoding: …"*.

**Generalising a rule can break §1.1.** Abstraction widens scope, and a wider rule
may reach past the enforcement boundary the narrower one respected. So apply the two
conventions in order: state the property, then **ask who would enforce the restated
version against whom** (§1.1). If the answer has changed, split the rule: keep the
enforceable part as a MUST and represent the rest as a visible distinction.

### A.2 The force of client requirements

The three requirements documents state obligations that **no party can check**
(§1.1's diagnostic returns *no enforcement available* almost everywhere in them).
**They are commitments, not enforceable rules**: a conforming label means the author
asserts them, not that anyone verified them. Where a requirement does leave a
visible artifact — an absent verifier response, a malformed record, a failing
signature; that is noted in place, and those are the only ones a counterparty can
act on. They are stated as requirements anyway, because a specification that omitted
them would leave an implementer to reinvent each decision, usually worse.

**They describe three software roles, not three populations.** An infra operator is
an ordinary participant who also runs infrastructure: their presence ceremonies,
catalog browsing and resource requests happen in a participant client like anyone
else's, so a complete operator deployment satisfies `light-client-requirements.md`
**as well as** `infra-client-requirements.md`. Reaching your own infra instance from
your own client is a user-interface matter and not a protocol one — the network sees
one node.

### A.3 What a client does without asking

**Infra operation is automatic.** Routing, queuing, acknowledging subtree
membership (§11.2.1), replication and issuing resource credentials all proceed
without user intervention. **Witnessing and
answering a verifier query are automatic too, despite resembling human acts**: the
witness's client observes a ceremony, tests the evidence and signs without pausing
for its operator's approval, and a verifier's client compares a profile
against what it already holds without asking anyone's permission (§7.1, §7.3,
§19.6). **A user
wanting less sets policy in advance rather than being interrupted** — the switch is
theirs, set asynchronously to any traffic it governs, which is §16.1's
pluggable-policy shape applied to attention instead of to trust.

**Hands-on authorisation is for two things only.** The first is **a live interaction
in which you are one of the people being present**: a presence ceremony, an adoption
on either side, and affirming in person that you recognise someone whose key is
rotating. The second is **an operator configuring their own node and resources** —
launching a resource, writing the predicates, setting the policies above.

**The test is whether your own presence is what is being claimed**, not whether the
act sounds like something a person does. A witness attests what its client saw; a
verifier attests what its client holds; neither is asserting that its operator was
anywhere. **A design that meters trust against human attention cannot spend that
attention on bookkeeping** (§1), and a user prompted routinely stops reading the
prompts.

### A.4 Normative vocabulary

§1.1 says the protocol can only compel where shared state exists, so:

| Term | Meaning | Test |
|---|---|---|
| **MUST / MUST NOT** | Enforceable from shared evidence. A violating implementation produces output a recipient can detect as invalid | Can a receiver *check* it from what is on the wire? |
| **The reference client…** | What our implementation does. Others may differ and remain conforming | Local behaviour, not checkable remotely |
| **The reference policy…** | What our trust metric does. Others may differ and remain conforming | Evaluation weighting, expressly pluggable (§16.1) |

**If a rule cannot be checked by a recipient from the evidence it holds, it is
not a MUST.** Write what the reference implementation does, and put the
distinction the rule was protecting into the schema so others can act on it.

## Appendix B. Decision log

Alternatives considered and declined, and conflicts resolved. Standing record —
read before re-proposing anything here.

### B.1 Rejected alternatives

| Rejected | Why |
|---|---|
| **Global DHT for routing** | Exposes every user device's route and interest graph to arbitrary strangers, violating the premise that distant/disjoint trees may be untrustworthy |
| **Routing solely along the tree** | Too fragile; a strict tree has minimum connectivity and any node failure severs its subtree |
| **Tier-based anchor definition** | Not merge-stable; every merge becomes a network-wide re-addressing event |
| **Lowering fanout for security** | Raises honest cost by at least the same factor (§17.2) |
| **Distance-decay as the default trust metric** | Diverges unless λ < 1/f; naive tunings are exploitable by a deep fake subtree |
| **Flooding attestations** | Backbone traffic would grow with total network activity |
| **Tradable token** | Introduces an asset to steal and an incentive gradient toward extraction |
| **Radio-environment co-presence (Wi-Fi/BLE set overlap)** | No timing binding, so scan data is freely forwardable and it provides no anti-relay property; the fraudulent party is physically present by construction anyway (§7.6.1) |
| **Network timing as a proximity proof** | 3 km is 10 µs of light travel against 20–80 ms of mobile radio latency, a noise floor ~3000× the signal (§7.6) |
| **Transfer as a distinct transaction** | The protocol has no concept of a node's set of patrons, so dropping an old one was never a network operation. Moving is adopt-then-depart, in either order (§6.2) |
| **A lateral/vertical shift transaction type** | An ordinary adoption whose counterparty is nearby. The trust-preserving property is derivable from topology, and a self-asserted flag would only be something to lie about (`wire-format.md` §4.2.1) |
| **Rotation as a distinct operation from adoption** | Archive ingestion is already optional in adoption, so rotation is just adoption where the presented archive belongs to another key (§9.0) |
| **An explicit haircut on inherited standing** | Redundant, a rotated key's trust is capped by its attesters' capacity, which is far narrower than the original's accumulated paths (§9.0) |
| **Delegated verification authority** | Verification is evidence, not authority; a signed "same person" fact is an input to an adoption someone else signs (§9.0) |
| **A second veto keypair per identity** | Superseded: there is no veto at all (§9.2). Retained because the original reasoning, a second key adds something to steal without adding a power anyone can exercise — survives the mechanism it was arguing about. A down-line member's attestation of its own root's key survives as an optional input to anchor caching for a root that has a down-line (§12.7.2), and a root without one propagates regardless; departure is self-punishing for a thief |
| **Biometrics in network state** | Irrevocable, fuzzing does not survive combination with timestamp and location, and it would invert the design's own metadata-resistance property (§7.2) |
| **A published trust-policy descriptor** | A node's account of its own policy is unverifiable, so a positive claim is what an attacker asserts; a bad-news-only variant generated attack surface (policy shopping) for documentation value this entry provides instead. **Per-observer trust has no consumer for a published policy** — a resource consumes its own owner's decision, evidence is pulled and evaluated locally |
| **Fuzzy commitments / secure sketches for retained verification capability** | The theoretically correct tool for verifying without retaining the biometric, and face entropy is low enough that their security margins are weak. Would have served §7.5.1's retention problem |
| **Multi-device fork prevention** (single primary device; head-check before signing; published per-device key bindings) | Superseded by archive merge (§10.3): divergence need not be prevented, only reconcilable. Each also broke a property the design needs — a primary can't do phone ceremonies, head-checks forbid offline signing, published bindings need maintenance and revocation |

---

### B.2 110 and 99 are two different quantities

These look like competing answers to one question and are not. **L = 2 stands**; what
differs is a single node's span against a large network's average.

| Figure | Meaning |
|---|---|
| **110** | Users a single infra node holds — two levels of non-infra, 10 + 100. Beyond it a node in that chain must run infrastructure (§3.3) |
| **99** | **Asymptotic** users per infra node in a large network — f^L − 1 |

**Why the yield falls below the span.** In a large network, infra nodes must also
serve as patrons to other infra nodes, and those overhead nodes carry no subtree of
their own. If the infra nodes form a tree of fanout f and depth D, only its leaves
carry subtrees:

- Leaf infra nodes: 10^D, each spanning 110
- Total infra nodes: (10^(D+1) − 1)/9 ≈ 1.111 × 10^D
- Ratio: 110 × 10^D ÷ (1.111 × 10^D) = **99.0**

Which is **f^L − 1** exactly, and is why it lands one short of a round power.
Convergence is fast and from above: **110 → 100 at D=1 → 99 by D=2.** Small networks
are therefore slightly *more* infrastructure-efficient per user than large ones.

**The levels do not compose**, and neither as of right nor as an operator
option is there a third. They are counted from the infra node; an infra node's
children do not each get their own two; and a node two levels down that wants
subordinates runs infrastructure (§3.3).
