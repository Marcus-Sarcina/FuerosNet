# Future features

**The single consolidated list of post-v1 and planned future features** [author,
2026-11-29]. Previously future items were split across this file,
`Robot/burn-down.md`, `Robot/deferred-decisions.md`, and `network-design.md`
§23.1. Protocol-level deferrals remain authoritative in `network-design.md`
§23.1 (root documents never cite `Robot/`); everything else — and an index to
`network-design.md` §23.1 — is consolidated here. Open parameter decisions for v1 stay in
`Robot/deferred-decisions.md`.

A feature leaves the open set when it lands (marked **built** with date;
`change-log.md` records the commit) or when the author withdraws it (kept as a
tombstone so section numbers are never reused).

Every section reference names its document, since `Robot/refcheck.py` resolves an
unqualified section number against the citing file's own headings.

## Status index

| § | Feature | Status |
|---|---|---|
| 1 | Consolidated universal QR scan interface (`rhtn_shell::scan`, `ScanActivity`) | **Built 2026-11-29** |
| 2 | Launch pickers constrain each other (`Sizing`) | **Built 2026-11-06** |
| 3 | Enrolment form fills itself from unenrolled instance row | **Built 2026-11-29** |
| 4 | Attach form fills itself / member learns node without cable | **Built** (by sections 1, 5, 6 of this file & adoption-carried node) |
| 5 | Known node on attach screen is selectable (`AttachActivity`) | **Built 2026-11-29** |
| 6 | Side channel for node invite from patron's handset (SMS composer) | **Built 2026-11-17** |
| 7 | Socket-backed package storage block with project quota | **Built 2026-11-15** |
| 8 | Third-party federation on a port of the package's own | **Post-v1** |
| 9 | Per-resource storage growth monitoring against baseline | **Post-v1** |
| 10 | Automatic volume growth (client-driven upkeep + provider resize) | **Post-v1** |
| 11 | Fixed-size volume attached at launch | **Post-v1** |
| 12 | Presence-record archive review UI (`MET-12`) | **Post-v1** (`network-design.md` §16.7, §23.1) |
| 13 | DigitalOcean token launch flow (`B-45`) | **Post-v1** |
| 14 | iOS client and iOS background failover (`B-27`, `CER-55`) | **Post-v1** (after Android/Desktop/Node freeze) |
| 15 | Android Web Push / UnifiedPush doorbell client (`B-27`) | **Post-v1** |
| 16 | Per-party direct-path refusal / blacklist | **Post-v1** (`network-design.md` §12.6.3) |
| 17 | Protocol-level deferrals index (`network-design.md` §23.1) | **Post-v1** |

---

## 1. One scan interface, for everything a code can carry — **built 2026-11-29**

**Built** (`rhtn_shell::scan::ScanKind`, `scan_classify`, `scan_classify_text`;
Android `ScanActivity.kt` reachable from Options → *Scan a code*): reads one QR
code or pasted `fueros://` link, classifies package offerings, node invitations,
desktop pairing offers, and ceremony codes without asking the user ahead of time,
and dispatches to the corresponding confirmation screen. Nothing is acted on
automatically. What follows is the original specification.

**Asked for alongside the package offering**: *"we'll want to build that out with
accepting a locator or a meeting invite into a consolidated QR scan interface."*

**Today there are two readers and no front door.** `QrCamera` (zxing, with the
focus and exposure work already done) is instantiated in `MeetActivity` for the
ceremony's optical exchange and in `ResourceActivity`, each for its own screen's
purpose. Nothing scans a code **outside** a flow that was already underway — so a
person holding a code has to know which screen to open before they can read it,
which is backwards.

**What one interface would take.** The dispatch already exists in two places and
needs no new parsing:

| What the code carries | What reads it now | Where it should land |
|---|---|---|
| an `AnchoredIntroduction` — somebody's key and locator with the anchor it names and where that anchor answers (`wire-format.md` §2.4), which is what a code handed over at a meeting carries [author, 2026-10-13] | `Kernel.takeIntake`, **called from no screen** | the contact, taken |
| a bare `Introduction` (`wire-format.md` §2.3) | the same call, which decides by parsing | the same |
| a node's `EndpointRecord` (`wire-format.md` §7.6) | the same | a node this client can reach |
| a package offering, `fueros://install?v=1&…` (`rhtn_client::offering`; `infra-client-requirements.md` §9.4) | `OfferingActivity`, reached by a tapped link or a paste | the install screen, pre-filled |

**The shape that follows.** One camera screen, opened from the shell rather than
from inside a flow; it reads a code, asks the kernel what it is, and takes the
person to the screen for that kind. `Kernel.takeIntake` is explicit that the kernel
decides by parsing *"so a person scans a code without being asked what kind it
is"* — and that rule should hold across the package offering too, which is the
whole of what consolidating means here.

**What it must not become.** A scanner that acts on what it read. Every one of
these is untrusted content from outside the client: an offering fills a screen its
reader confirms (`light-client-requirements.md` §10), and an introduction is taken
as a contact and not as a relationship. The consolidation is of the *reading*, not
of the consent.

**Also owed with it**: the meeting invite's own path. D2's optical exchange
(`Robot/light-client-screens.md` section D) is a live handshake between two phones
and is not this; what a scan should take is the card one of them hands over
(`Kernel.ownCard`), which is made and never read by a screen today.

---

## 2. The launch screen's pickers constrain each other — **built 2026-11-06**

**Done** (`Sizing`, `OperatorActivity.narrowPickers`, `SizingTest`): a region
narrows the sizes to those offered there, a size narrows the regions offering
it, whichever was chosen first stays chosen, and both the ordering and an
absent combination say why rather than only hiding — `light-client-requirements.md`
§9's rule, since a silent reordering is a refusal in disguise.

**And the sizing it is indexed on** [author, 2026-11-05]: 2 GB recommended,
1 GB the floor, **both marked**, from design §3.2's `f = 10` ceiling — a node
serves at most ten members, so 80% is eight. The arithmetic and the confidence
of each term are in `Sizing`'s own documentation, including the author's
correction that the bench node carries no traffic, hosts nothing and has
served no resource call, so its 12.7 MB is a floor and not a measurement of
load.

**One thing it turned up, ruled and fixed** [author, 2026-11-06]: `queue_cap`
counted content while the disk it consumed was block-dominated. The cap now
means the disk, counted in blocks.

### As it was asked for [author, 2026-11-02]

**Asked for from the bench**: *"the 'fetch regions and sizes' control on the
launch screen populates every size and every region, but many combinations result
in a rejected request for that size not being available on that region. If there
is a way to query currently available instance sizes by region, that would be
helpful."*

**There is, and the client already has the answer in hand.** This wants no new
request and no new provider call: **both adapters already parse which regions each
size is offered in**, and it already reaches the shell.

| | where the availability comes from | what is kept |
|---|---|---|
| DigitalOcean | `/v2/sizes` returns each size with its own `regions` array | `Size.regions`, parsed, and sizes marked unavailable are dropped |
| Hetzner | `/v1/server_types` returns each type with `locations`, each flagged `available`; the prices' locations where a type carries no list | `Size.regions`, the unavailable locations filtered out, and a deprecated or non-x86 type dropped |
| the ffi | `LaunchSize.regions` | carried |
| the shell | `Launch.Size(…, regions: List<String>)` | **held and not used** |

So the gap is only in the drawing: the two pickers are populated independently
from lists that already know how they intersect. **The work is to make one
constrain the other** — picking a region narrows the sizes to those offering it,
picking a size narrows the regions, and whichever was chosen first stays chosen.

**And to say why a combination is absent rather than only hiding it**, which is
this project's rule for every other refusal (`light-client-requirements.md` §9:
a refusal renders its reason). A size that exists but is offered nowhere the
operator can reach is a different fact from a size that does not exist, and an
operator comparing prices will want to know which they are looking at.

**One thing to check before trusting it.** A provider's own list is a statement
about the catalogue and not a reservation: DigitalOcean can still refuse a
creation for capacity in a region that lists the size. So the constraint removes
the combinations that are *known* wrong; a refusal at creation stays possible and
must keep arriving in the provider's own words, as it does now.

---

## 3. The enrolment form fills itself — **built 2026-11-29**

**Built** (`OperatorActivity.kt`): each unenrolled or stalled launched instance
row offers an **Enrol** button that pre-fills the surface address, stored
enrolment token, and endpoint into the enrolment form and opens the collapsible
*Maintenance* section while still requiring proof verification and operator
confirmation. What follows is the original specification.

**Asked for from the bench**, after enrolling a machine whose launch had not
enrolled it: the form had to be filled by hand, and **the one field an operator
cannot fill is the token** — their client minted it, keeps it, and never shows
it, so a launch that got as far as creating a machine leaves them with a form
they are unable to complete.

**Everything it wants is already held.** This is population, not retrieval:

| field | where its value already is | what the form does today |
|---|---|---|
| the instance's surface | the instance row the launch wrote (`instances`, first column) | defaults to `10.0.2.2:7449`, a development address |
| its enrolment token | `token:<surface>` in the operator preferences, written by the launch (`rememberToken`) and read by `tokenFor` for a renewal | **blank, and unobtainable by the operator** — no screen shows it |
| credentials | — | `7`, which is right |
| the address to publish | the machine's address, and `QUIC_PORT` beside it | blank, which signs no endpoint record at all |

**So the shape is: enrolling is an act on an instance, not a form beside one.**
An instance in the list that holds no run already offers *Renew its run*, which
refuses because there is nothing to renew (`Kernel.enrol` says so). The same row
should offer **Enrol it** where the run is absent, filling the surface from the
row, the token from the store, and the published address from the row's own
machine — leaving the operator the choice of how many credentials and the one
tap. The hand-entry form stays for an instance this client did not launch, which
is what it was written for.

**Two things to keep while doing it.** The proof must still be checked before
anything is signed — the whole point of the exchange is that a stranger at that
address gets no signature (`infra-client-requirements.md` §8.3) — and the
published address is a choice rather than a default: a machine reachable at an
address its provider gave is the ordinary case, and an operator behind their own
routing may want another. Fill it; do not fix it.

**And it would have been noticed sooner with the launch's own silence fixed**
(UX-024): what sent an operator to this form was a launch that created a machine
and could not enrol it, which is now a verdict with a cause rather than a form
to fill in the dark.

---

## 4. The attach form fills itself, and a member learns the node without a cable [author, 2026-11-02]

**Asked for from the bench**, with the harder half named in the same breath:
*"we'll need to figure out how to obtain server information on the other phones
without side-loading."* Filling the form on the operator's own device is
bookkeeping; getting the same two values onto a subordinate's phone is a
protocol question.

**The form wants two things** (`AttachActivity`): the serving node's **identity
keyhash**, 64 hex — not its transport key, which is what the screen already
shows beside *detached* and is a different value — and an address it answers on.
A member with one and not the other attaches to nothing.

### On the operator's own device: already held

| field | where it already is |
|---|---|
| the node's keyhash | **it is the operator's own identity**: a delegated instance speaks as its operator, so this device's own keyhash is the answer |
| the address | the instance row the launch wrote, with `QUIC_PORT` rather than the surface's port |

So for the one device that launched the instance, this is the same shape as
feature 3: an act on the instance row — *Attach this device to it* — rather than
a form beside it. **The two ports are the trap**: the surface answers on 7449
and the node on 7431, the row holds the first, and an attach to it waits
forever. Whatever fills this must take the address apart and put the right port
back.

### On a member's device: the protocol already carries it

**This is not a new mechanism and should not become one.** `wire-format.md`
§2.4's **anchored introduction** is *"somebody's key and locator together with
the anchor that locator names and where it answers"* — which is exactly these
two values, and `Kernel.takeIntake` already parses it, and `Kernel.ownCard`
already makes one. What is missing is only a screen that reads one, **which is
feature 1 of this list**: the consolidated scan. So the answer to the question
asked is that feature 1 delivers it, and the two should be built together.

**Three paths, and what each is good for:**

- **A code from the operator's phone, scanned by the member** (feature 1). Works
  with no network between them and no infrastructure at all, which is the case
  that matters: a member who can reach no node cannot be *told* where one is by
  the network. This is the bootstrap.
- **A re-signed endpoint record through the topology** (`wire-format.md` §4.4,
  §7.6; `infra-client-requirements.md` §4.4). This is how a member learns that a
  node they already reach has **moved** — the record is re-signed at a higher
  counter and travels on the attach replays. It covers every address change
  after the first, and covers nothing before it.
- **At the meeting itself.** The card handed over in D2 already carries the
  anchor and where it answers, so a member adopted *after* an instance exists
  learns of it as part of being adopted and needs none of the above. **The four
  bench phones met before this instance existed**, which is exactly why they
  need the bootstrap now.

**What must not be built**: an address typed by an operator into somebody else's
phone, and nothing that makes a member's client trust an address because a
message said so. An introduction is signed; a scanned code is confirmed by the
person holding both phones. Those are the two warrants, and a bare address in a
notice is neither.

---

## 5. A known node on the attach screen is selectable — **built 2026-11-29**

**Built** (`AttachActivity.kt`): each known node is rendered as a clickable
button that populates the node keyhash and address fields (with `QUIC_PORT`
rather than the administration port) while keeping manual entry available for
unknown nodes. Automatic re-attach for unchanged known nodes is handled by the
kernel. What follows is the original specification.

**Found on the bench**, re-entering the same sixty-four hex digits for the third
time: *"it's displaying on the screen as a known node, but it is not selectable
so a manual entry is again required."*

**The screen already knows.** `AttachActivity` reads `Kernel.instances()` on
every visit and draws `Attach.roll(...)` into a `TextView` — the node's keyhash
and where it answers, the two values the fields below want, **rendered as text
nobody can touch**. The roll's own empty-case line says *"Type where a node
answers below"*, which is the right instruction when nothing is known and the
wrong one the moment something is.

So this is the same shape as features 3 and 4 and should be built with them: the
values are held, and what is missing is that **reading them off a screen and
typing them back in is the operator's job today**. Each known node becomes a
control; tapping it fills both fields; the fields stay editable, because a node
this device has never heard of is still the case the form was written for.

### What the tap is for, which decides when there must be one

**Ruled** [author, 2026-11-03]: *"future state should have automatic re-attach on
any known current node for which the connection information has not changed. The
requirement for a human tap is to prevent stealth insertion of a node the user did
not choose."*

**So the consent is about the choice of node, not about the act of attaching.**
That is a sharper rule than the one this entry first carried — which had the tap
guarding the session itself, on the grounds that attaching publishes this device's
payload material — and it reverses the default in the common case:

| | what happens |
|---|---|
| a node this device already chose, connection information unchanged | **re-attach, with no tap**: nothing is being chosen that was not chosen before |
| a node this device has not attached to before | **a tap**, because this is the choice |
| a node already chosen whose **connection information has changed** | **a tap**, because a changed address is exactly the shape a substitution takes |

**And it is what the design already does one level along.** A client fails over to
a cached sibling without asking (`light-client-requirements.md` §4): that list was
pushed by the node the user chose, so following it is not an insertion of anybody.
The rule above is the same principle stated generally — a node reached on the
authority of a choice already made needs no second consent.

**Two consequences worth writing down now.**

- **An automatic re-attach must do what an attach does**, the replay included.
  Tonight's finding was that a reconnect pushes an endpoint record and a
  delegation and **no transactions**, so the teaching happens only on an explicit
  attach. Make re-attach automatic without fixing that and a node that drops out
  stops being taught, silently, with nobody tapping anything.
- **A newer record with a different address is the change, not a detail.** This
  entry first said the newer counter should simply win; under the rule above it
  wins the *display* and not the attach — it is precisely the case that wants the
  human, and a client that quietly followed a re-signed record to a new address
  would be doing the thing the tap exists to prevent. What makes it safe to show
  is that the record is signed; what makes it want a tap is that the operator is
  entitled to know their node moved.

**And the two ports are the trap again** (feature 4): an instance row holds the
administration surface's port and an attach wants the node's. Whatever fills these
fields takes the address apart and puts the right port back, or the operator waits
out a timeout for a reason the screen did not explain.

**And the roll should say which it is.** A node known from a signed record, a
node this device is attached to now, and a node typed in by hand once are three
different kinds of knowledge, and an operator choosing between two of them is
entitled to know which they are looking at.

---

## 6. A side channel for a node invite, from the patron's own handset — **built 2026-11-17**

**Built** (`OperatorActivity.sendInvitations`, `InviteActivity.kt`,
`light-client-requirements.md` §1.5): member phone numbers cross optionally at
the meeting, and the patron's client formats invitation links into the system
SMS composer one at a time without requiring `SEND_SMS`. What follows is the
original specification.

**Asked for** [author, 2026-11-03]: *"we'll need a side channel for distributing
server invites. It might make sense to capture an email or phone number along with
the adoption and use that to push an invite any time the patron sets up a node.
Phone number for an SMS push would probably be best since that way the data can
stay on the patron's mobile device and be used directly from there."*

**What is sent is an object this design already has.** `wire-format.md` §2.4's
anchored introduction is *the key and locator with the anchor that locator names
and where it answers* — the node's keyhash and its address, which is precisely
what the attach form wants (feature 4) and what the scan reads (feature 1). So
this is a **third carrier for one object**, not a third object: a code on a
screen, a card at a meeting, and now a message to a number. Whichever arrives,
`Kernel.takeIntake` already parses it.

**The instinct to keep the number on the handset is the whole of what makes it
safe**, and it should be written down as the rule rather than the implementation:

- **No gateway, and nothing of the project holds a number.** The message goes
  through the handset's own messaging, composed by the client and handed to the
  system by intent. The project ships no SMS service, registers no sender, and
  learns nothing — which is the same posture as the provider credential, pasted
  and never registered to the author (`no-shipped-provider-secrets`).
**Corrected** [author, 2026-11-03]: *"No, don't do this. I want the required
click-throughs and exposure of network plumbing to be minimized… If the patron
has adopted people into a subnet then he has decided to give those people access
to his node that serves that subnet."* This entry first had the patron confirm
each message, on the grounds that it was the moment they noticed what they were
telling people. **That reasoning was wrong about where the consent is.** The
decision to give those people access was made at the adoption; the invite is the
plumbing that carries it out, and **a plumbing step presented as a decision is a
decision the user has already made, asked again** — see the rule now at the head
of `light-client-screens.md`.

**So it sends without asking.** One consequence to weigh rather than discover: on
Android a message sent with no interaction wants `SEND_SMS`, which the store
treats as restricted and which routes the number through this application
instead of through the system's composer. The number still never leaves the
device, but *this* code touches it, where the composer route meant it did not.
If that permission is unwelcome, the carrier has to change — a share intent
without a chooser is not available, so the alternatives are the code at the next
meeting (feature 1) or an address the member supplied for the purpose.

**An invite is not a warrant.** The attach rule stands: the tap guards the choice
of node (feature 5). A message is spoofable, forwardable and arrives from a
network nobody here controls, so what it does is **fill a screen its reader
confirms** — exactly as a package offering does. A client that attached because a
message said so would be doing the thing the tap exists to prevent.

### The decision inside it, which is the author's

**Capturing a number at adoption is capturing personal data at a ceremony**, and
this project has rules about that: retention windows on captures (design
§13.7.1), the retention scan that runs on import and expires a capture on its
*subject's* declared window (OPS-018), and `network-design.md` §19's disclosure discipline. A phone
number held by a patron about every party they adopted is a contact graph with
identifiers in it — the kind of aggregation design §19.8 names.

| | What it gives | What it costs |
|---|---|---|
| **a. Capture a number at adoption, optional, with a retention window** | the patron can reach every member the moment they stand up a node, which is the case that prompted this | personal data about others on the patron's device, under the capture discipline: a window, an expiry, a disclosure, and a scan that removes it |
| **b. Capture nothing; the member scans a code at the next meeting** (feature 1) | nothing to hold, nothing to expire, nothing to leak | a member is unreachable until they are next in a room with their patron, which for a node stood up between meetings is the wrong answer |
| **c. Capture an opaque address the member supplies for this purpose** — a push token, a throwaway number, an address they chose | reachable without a number that identifies them elsewhere | a thing to define and carry, and most members will supply the number anyway |

**One property worth weighing on a's side**: a number taken at an adoption is
**corroborated by presence**, since the ceremony is metered against physical
presence — unlike one typed in from anywhere. That is a stronger provenance than
most address books have, and it is the reason this capture is not quite like
others.

**And whichever way it goes, two things hold.** It is **optional** — a member who
declines gives nothing and is reached by code at the next meeting — and it is
**the patron's to delete**, visible where the rest of what they hold about that
member is visible.

---

## 7. A socket-backed package has nowhere to keep its data [queued, author, 2026-11-04] — **built 2026-11-15**

**Built** as the host's block: the runner mounts a filesystem of the package's own, bounded by a project quota, and the node tells the instance `rhtn-block` (`infra-client-requirements.md` §9.3, PKG-020). What follows is as it was asked for.

**Specified and not implemented.** `infra-client-requirements.md` §9.3 gives
each hosted instance a storage block — *"a durable region of your own
storage, provisioned per instance when you bind it and destroyed only by an
operator's act, never by a reload; **flat files under names of the package's
choosing**; a byte ceiling the package declared and you enforce on every
write; `sync` as the whole of the durability discipline"* — and
`resource-requirements.md` §3.3 delivers `rhtn-block` and
`rhtn-block-bytes` on the relationships exchange so an instance is told
where its block is.

**The wasm path has it; the container path does not.** RSC-63 serves a
sandboxed package its block *as bindings*, which a host function can do
without any filesystem, and DMN-35 provisions the block and the log. Both
are implemented and neither is about containers. But
`packaging/package-runner.sh`'s `start` runs a socket-backed package

    podman run -d --name <name> --restart=always --network=host \
      --read-only --tmpfs /tmp --cap-drop=all --security-opt=no-new-privileges

with **nothing mounted**, so the flat files `infra-client-requirements.md` §9.3 promises have nowhere to
go and anything the package writes dies with its container.

**The ceiling is the hard half.** `infra-client-requirements.md` §9.3 makes it the host's to enforce *on
every write*, and a bind mount gives a host no way to see a write at all. A
loopback filesystem image sized to the declared ceiling, mounted per
instance, would enforce it exactly and bound what one package can take from
a small VM — which matters, since the author's point about VM storage is
that it is limited [2026-11-04]. The alternatives are a filesystem quota,
which ties the node to the host's filesystem, or periodic checking, which
is not "on every write".

**Why it is queued rather than open**: the author has said to burn down owed
features, and this is one — written down, relied on by
`resource-requirements.md`, and reachable the moment a hosted package tries
to keep anything. It is not on the acceptance catalogue's owed list because
the two entries that name a block are satisfied by the wasm path, so nothing
currently counts this as missing.

---

## 8. Third-party federation on a port of the package's own [author, 2026-11-26]

**Asked for as a future release feature**, when the operator's `relate` act
was built (B-09): *"it should still be possible for a resource with a non-FN
federation function to take an open port on install and use it for
federation ... we should not try to enforce all federation to go through our
permission structure."* He chose for now that no new mechanism is built, and
asked for declared support to be listed here.

**What already holds, so nothing is enforced today.** A package on a socket of
its own runs on its host's network (`package-runner.sh` starts it with
`--network=host`; `infra-client-requirements.md` §9.2: it "has its own
network"); a declared port is not a confinement (`infra-client-requirements.md`
§9.3, of the media port); a launched node sets no firewall; and design §11.0.1
leaves instance-to-instance connection to "the resource application ... in its
own architecture". The built-in plane (`/.rhtn/relationships`, envelopes,
`relate`) is what the core applications use.

**What declared support would add**, on the media port's pattern
(`infra-client-requirements.md` §9.3, PKG-023): the port named in the
manifest so the operator reads it at installation; a clash with the node's own
ports or another package's refused, naming which; and the instance told where
its port is reached, as `rhtn-media` tells a media port's addresses.

**Open when it is taken up**, each his: TCP, UDP or either; one port or
several (XMPP between servers uses 5269, Matrix 8448); and whether ports below
1024 may be declared, which the media port refuses and an ActivityPub server
in practice wants (443).

---

## 9. Storage growth is watched, per resource, against what is expected [author, 2026-11-28]

**Asked for as a future release feature**, in place of a ceiling on the count
of files a package's block may hold (review F04): *"I think the proper rule is
to monitor storage and file growth periodically and establish an expected
baseline of proportional growth across resources. Some packages will be more
data-intensive than others and some will be more used than others in a
particular team. The thing to trigger on is when either one of the resources
is growing far faster than expected (a possible attack) per unit time or when
the projected growth is likely to run up against instance limits (normal
growth, but necessitating an upgrade)."*

**So two triggers, and they mean different things.**

| Trigger | What it suggests | Who needs to know |
|---|---|---|
| one resource growing far faster than its baseline, per unit time | a possible attack, or a fault | the operator, as something to look at |
| projected growth meeting the instance's limit | ordinary growth | the operator, as an upgrade coming; or section 10, which makes it nobody's act |

**What exists today.** Nothing measures. No code in the node, the runner or
the launch reads how full a filesystem is or how many files it holds (searched
2026-11-28). What bounds storage is a ceiling and not a reading: a block's
bytes (`infra-client-requirements.md` §9.3, the manifest's `block_bytes`, 64
MiB unasked), enforced by the node on its block surface or by an ext4 project
quota where the runner could mount a path (PKG-020); and a log's bytes. The
byte ceiling stays [author, 2026-11-28: "Only the file-count ceiling for
now"]. A package's memory, processors and processes are bounded as a share of
the machine (PKG-026).

**What it would take.**

- **A reading, taken periodically, per resource**: bytes and files, for each
  package's block and log, and for the node's own state; and the filesystem's
  own free bytes and free files, which is the instance limit the second
  trigger projects against. Where a block is a path under a project quota the
  kernel already keeps both counts per project (`repquota -P`); where it is
  the node's surface the node writes every byte and can count.
- **A kept series**, long enough to say what is usual for this resource on
  this node. The baseline is per resource and per node: his point is that
  packages differ and teams differ, so no figure ships.
- **The two tests** over the series, and what is said when either trips.
- **Somewhere it is said.** The operator's surface, and a notice to the
  operator's client the way other things that wait for a person arrive.

**Open when it is taken up**, each his: how often a reading is taken; what
"far faster than expected" is (a multiple of the baseline, and over what
window); how far ahead the projection looks; what a resource with no history
yet is compared against; and whether the first trigger only tells the
operator or also does something, such as stopping the package.

---

## 10. A node's storage grows by itself [author, 2026-11-28]

**Asked for as a future release feature**: *"Auto-scaling storage seems like a
better approach than upgrading nodes since it reduces operator admin actions,
incrementally ramps cost with use rather than impose cliffs, and allows the
user to use an appropriately sized CPU/GPU/memory instance for their
(relatively low) traffic even if their team accumulates a lot of media and
records over time."* And the constraint on it: *"there would need to be no
operator action in the auto-scaling solution, just a notification ot the
operator that their storage pool had grown."*

**The providers do not do this for us** (their documentation, read
2026-11-28). DigitalOcean's volumes are resized by an API call or in its
control panel, growth only, 1 GiB to 16 TiB, $0.10 per GiB a month, billed
whether attached or not; the filesystem is then expanded on the machine. Its
"autoscale" is of the count of Droplets in a pool, and of the storage of a
managed database. Hetzner's volumes are the same shape: resized by API up to
10 TB, the filesystem expanded by hand (its FAQ). So this is section 9's
second trigger, a provider's resize call, and a filesystem grown on the
machine, joined up.

**What exists to build on.** The launch drives two providers through one
trait (`rhtn_launch::Provider`: `launch`, `standing`, `destroy`); a machine's
first boot is a script that reports itself (`packaging/first-boot.sh`); the
runner is the one program an instance may ask its host for
(`packaging/package-runner.sh`), with verbs added by a signed refresh; and an
operator's client already visits its instances with nobody asked whenever the
identity attaches (`Upkeep.kt`, OPS-038).

**What it would take.**

- **Section 11 first**: the storage that grows is a volume attached at launch.
- **A provider call that resizes it**, on the trait, for each provider.
- **A runner verb that grows the filesystem** to the volume's new size.
  DigitalOcean's how-to says to unmount first and its features page says a
  resize needs no power-off; ext4 ordinarily grows mounted. **Not tested**:
  try a mounted grow on a bench machine before relying on it, since the other
  answer is a short stop of the node and its packages at every growth.
- **Section 9's projection** to say when, and by how much.
- **The notice** to the operator that the pool grew, and what it now costs.

**Who buys the storage: the operator's client, when it attaches, with
nobody asked** [author, 2026-11-28]. Buying storage needs the provider's
credential, which the operator's client holds and nothing else does: the node
is given no way to reach its host or its provider, so that a seized instance
cannot. Put to him as that or a credential on the machine, he chose the
client: *"Our general guideline is to impose as few actions on the operator as
possible after they have authorized the first instance of a thing. There are
many implications to participating in the network or in operating a node, but
for the most part these things are a bundle. The documentation should describe
them, but the UI is not there to nag users about cuation and responsibility
once they have made the consequential decision to join/adopt/launch/etc."*

So the visit OPS-038 already makes reads the projection, resizes the volume,
asks the runner to grow the filesystem, and says afterwards that the pool
grew. No credential goes on the machine. **What that leaves**: growth waits
for the operator's identity to attach, so the margin section 9 projects
against has to be longer than an operator is ordinarily away.

**Also open, each his**: the step a growth takes (a fixed amount, or a
proportion); a ceiling on what may be bought with nobody asked, and what
happens at it; and that neither provider shrinks a volume, so deleting data
never lowers the bill.

---

## 11. A volume of a fixed size, attached at launch [author, 2026-11-28]

**Asked for as a lesser future release feature**, on its own or as section
10's first step: *"We will benchmark real world use after release and possibly
add a fixed volume at launch even without monitoring or autoscaling if the
vendor-provided proportions of compoute to storage prove to be inappropriate
to our project."*

**What it would take**, the same on both providers:

- **Create the volume and attach it as the machine is made**: one more call
  to the provider, and the volume named on the call that creates the machine.
  `rhtn_launch::Plan` gains a size for it and the launch screen a way to
  choose one.
- **Mount it at first boot**, before the node starts, where the node's state
  and the packages' blocks live. A volume this project formats can be mounted
  with project quotas, which is what the runner needs to give a package a
  block as a path (PKG-020).
- **The token.** DigitalOcean's walkthrough names custom scopes for the
  droplet, image, regions and sizes (`DIGITALOCEAN_TOKEN_STEPS`); a volume
  needs the block-storage scopes beside them, and a token already made lacks
  them. Hetzner's tokens are read and write for a project and need nothing.
- **Destroy.** A volume outlives its machine and is billed unattached, so
  destroying a machine must say what becomes of its volume.
- **A move.** `node-send` and `node-receive` copy the state and the blocks to
  another machine, and would go on working unchanged.

**Open when it is taken up**, each his: the size, and whether the operator
chooses it; and whether destroying a machine deletes the volume or keeps it.

---

## 12. Presence-record archive review UI (`MET-12`) [deferred post-v1, author 2026-11-09 & 2026-11-29]

**Deferred from v1** (`network-design.md` §16.7, §23.1). Reviewing a candidate's
presence records before forming an initial trust state is part of the full
design, but deferred from the initial release to avoid premature UI complexity.
The underlying protocol and kernel hooks (archive serving, structural
verification, `ArchiveView` fetching) remain built and tested; `MET-12` is
deferred alongside this entry until the review UI is taken up post-v1.

---

## 13. DigitalOcean token launch flow (`B-45`) [deferred post-v1, author 2026-11-29]

**Deferred from v1** (previously `B-45` in `Robot/burn-down.md`). The
DigitalOcean provider adapter and token walkthrough exist in `rhtn-launch`, and
live end-to-end validation of the DigitalOcean token flow remains on hold post-v1
while Hetzner covers the v1 launch path.

---

## 14. iOS client and iOS background failover (`B-27`, `CER-55`) [deferred post-v1, author 2026-11-17 & 2026-11-29]

**Deferred until Android, Desktop, Node, and `rhtn-ffi`/`rhtn-shell` are
complete and frozen**, so iOS work deals strictly with platform impedance rather
than moving features. Includes:

- The Swift shell over `rhtn-ffi` (`crates/mobile/ios/`).
- `CER-55` (platform-specific ceremony capture on iOS).
- iOS failover cadence (`Robot/deferred-decisions.md`): because iOS does not
  keep background connections alive, failover target cycling on cold open must
  finish within a user's glance (seconds rather than the 3-minute kept-session
  threshold).

---

## 15. Android Web Push / UnifiedPush doorbell client (`B-27`) [deferred post-v1, author 2026-11-17]

**Deferred from v1** (`Robot/deferred-decisions.md`). The node-side RFC 8291
`aes128gcm` doorbell (`crates/daemon` `doorbell::Bell`) is built and verified
against RFC vectors; Android push registration and the choice of default
UnifiedPush server (`ntfy.sh`, author-hosted, or user-supplied) are deferred
post-v1 while Android's kept foreground session, sibling/grandpatron failover,
and SMS composer invitations cover v1.

---

## 16. Per-party direct-path refusal / blacklist [deferred post-v1, author 2026-10-24]

**Deferred from v1** (`network-design.md` §12.6.3, `Robot/deferred-decisions.md`).
Direct paths currently admit any held contact; the transport already honours a
local refusal (`TRV-08`), so adding a per-party blacklist is a local table and
UI screen with no wire change.

---

## 17. Protocol-level deferrals (`network-design.md` §23.1)

Authoritative definitions stay in `network-design.md` §23.1 (root documents
never cite `Robot/`). Summarised here so every post-v1 item is reachable from
one place:

- **Autonomous participation and attention-denominated agent trust**
  (`network-design.md` §23.1, §23.2) — not to be implemented in this or any
  intervening version.
- **Transaction types beyond the current six** (`network-design.md` §23.1) —
  seven numbers allocated, type 6 is a tombstone.
- **IPv6 endpoints and prefix-based reputation** (`network-design.md` §4, §23.1)
  — v1 requires IPv4.
- **Hard-fork departure and forwarding** (`network-design.md` §4, §23.1) —
  unspecified delivery notice and post-departure linkability window.
- **Upline queuing for an unreachable section of the tree**
  (`network-design.md` §14.1.6, §23.1) — requires non-local queue partitioning
  and re-review of `network-design.md` §14.
