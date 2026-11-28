# Second-round reassessment: operational complexity and target audience (2026-11-28)

Received from the reviewer and filed unedited. The author's question is first and the reviewer's response follows it.

## The author's question

I'd like you to re-assess the conclusion around operational complexity and target audience mismatch looking at the past few weeks commits and any notes or change records, considering as context that the author is attempting to wrestle the inherent complexity of managing infrastructure and interacting with a distributed system into an "on rails" experience as much as possible. Much of the added code complexity has been undertaken to redce the number of UI elements and routine administration tasks the user will have to engage in.

In this frame, where it is not the complexity of the system but the complexity of the user's necessary mental model of the system which is being minimized, how well is this goal being pursued? How might it be pursued better? What opportunities are there to catch and handle variability automatically while preserving the foundational architectural commitments of the project? Hpw can what has been built be implemented more elegantly without exposing more networking and software internals to the technically naive user or operator?

## The reviewer's response

Ran list November commits and review notes
Analyzed ux-review.md:L1-74
Analyzed light-client-screens.md:L1-200
Analyzed future-features.md:L1-200
Analyzed silence.rs:L1-200
Ran inspect Nov 1-18 commits and automation-focused commits
Analyzed acts.rs:L1-250
Analyzed OperatorActivity.kt:L1-250
Analyzed Acts.kt:L1-200
Analyzed Relocate.kt:L1-65
Analyzed acts.rs:L251-520
Analyzed OperatorActivity.kt:L251-550
Analyzed operator.rs:L1-160
Ran check whether credential renewal is automatic or manual in code
Analyzed OfferingActivity.kt:L1-120
Analyzed NodePageActivity.kt:L1-150
Ran check background automation hooks in Attachments, OperatorActivity, and Desktop

That reframe is well-founded, and inspecting the **315 commits since 2026-11-01** alongside [light-client-screens.md](file:///home/aspiringsavage/Documents/FuerosNet/Robot/light-client-screens.md#L36-L103), [ux-review.md](file:///home/aspiringsavage/Documents/FuerosNet/Robot/ux-review.md), and [future-features.md](file:///home/aspiringsavage/Documents/FuerosNet/Robot/future-features.md) substantially revises my earlier conclusion.

My first pass judged the *underlying system stack* as though operators had to manage each piece manually. In reality, the November commit history shows a sustained, explicit campaign to keep **distributed-systems plumbing invisible** under the two-question rule recorded on 2026-11-03 ([light-client-screens.md](file:///home/aspiringsavage/Documents/FuerosNet/Robot/light-client-screens.md#L36-L60)):

> *Is something being chosen that was not chosen before? Could this go somewhere the person did not intend? Where both are no, it happens... Where the plumbing fails, say so; where it works, say nothing.*

Evaluated strictly against **that** standard — minimising the user's necessary mental model while preserving no-central-operator, no-global-state, and user-held-keys invariants — here is an honest reassessment.

---

### 1. How Well the "On-Rails" Goal Is Being Pursued

**On the member side, very well; on the operator side, further along than the spec alone suggests, though still half-built.**

Several November additions are genuinely strong examples of absorbing protocol/infrastructure complexity into software so the user never learns the underlying concept:

- **Unified single-tap server trust ([Relocate.kt](file:///home/aspiringsavage/Documents/FuerosNet/crates/mobile/android/app/src/main/kotlin/com/comptus/fueros/Relocate.kt#L53-L64), `2425c531`, `6ddeef83`, `1041ae12`):** First invitations and server relocations share one interaction — proved silently in the background, failed invitations hidden from members (reported only to the patron), and surfaced on the subnet orb as one plain question (*"Accept"* / *"Do not connect"*).
- **Zero-copy-paste onboarding (`f9675282`, `14b3c7ea`, `d98eb86c`, `84886a15`, `26c28b68`):** Adoptions carry the patron's (or grandpatron's) serving node automatically; desktop pairing and 90-day re-pairing work by scanning a QR code while preserving conversations and settings; unassigned nodes can be launched before a subnet exists and attach themselves at the first adoption (`d3a6cc13`).
- **Silent background maintenance already working:** Witnessing and verifier queries run in the background with no UI; sealed packages reopen unasked on ordinary attach via `AttachAck` field 8 + Control Frame 8 (`8a78c385`, `25301cf5`); the host runner refreshes unasked before any act that needs it (`c4ec12e2`); OS security patches run unattended ([launch/src/lib.rs](file:///home/aspiringsavage/Documents/FuerosNet/crates/launch/src/lib.rs#L137-L139)).
- **Guided cloud choices without a broker (`Sizing`, [OperatorActivity.kt](file:///home/aspiringsavage/Documents/FuerosNet/crates/mobile/android/app/src/main/kotlin/com/comptus/fueros/OperatorActivity.kt#L838-L867)):** Cross-constrained region/size pickers prevent impossible combinations, mark 2 GB recommended / 1 GB floor, and even annotate providers with *"N of the parties in your horizon already run there — crowded, and still yours to choose"* — turning §18.1's provider-concentration problem into a one-line picker cue instead of an essay.
- **Safe failure recovery for server ops (`09a5e5ba`, `e1f0322a`, `e5e2bca7`):** In-place node upgrades pull before replacing and roll back automatically if the new container fails; live migrations auto-re-sign records and automatically destroy the target VM if transfer fails.

---

### 2. Where the Implementation Still Breaks Its Own Rule

Even accounting for the planned pre-launch UX/copy pass ([ux-review.md](file:///home/aspiringsavage/Documents/FuerosNet/Robot/ux-review.md)), the current code leaks internal abstractions in five specific places:

1. **Automation is wired to *opening a screen* rather than to *normal network attach*.**
   - [light-client-screens.md](file:///home/aspiringsavage/Documents/FuerosNet/Robot/light-client-screens.md#L102) explicitly specifies that **credential run renewal** happens automatically with no screen involved. In actual code, nothing renews runs in the background — [OperatorActivity.kt](file:///home/aspiringsavage/Documents/FuerosNet/crates/mobile/android/app/src/main/kotlin/com/comptus/fueros/OperatorActivity.kt#L251-L273) admits `// a run is 45 × 48 h and nothing renewed it` and exposes a manual `"Renew its run"` button.
   - Similarly, `assertHorizon`, `readdressIfMoved`, and `sendInvitations` only fire when the operator opens `OperatorActivity.drawInstances()` ([OperatorActivity.kt](file:///home/aspiringsavage/Documents/FuerosNet/crates/mobile/android/app/src/main/kotlin/com/comptus/fueros/OperatorActivity.kt#L175-L203)). An operator who simply uses their chat app for 90 days without visiting the Operator screen will let their subnet's node expire and fall behind on horizon updates.
2. **Restoring from seed phrase breaks node administration on Android.**
   - Because remote HTTP acts authenticate with a locally generated token kept only in Android `SharedPreferences` ([OperatorStore.kt](file:///home/aspiringsavage/Documents/FuerosNet/crates/mobile/android/app/src/main/kotlin/com/comptus/fueros/OperatorStore.kt#L224-L248)), a patron who loses their phone and restores from their phrase loses their admin tokens — even though their phrase already derives the identity and host SSH keys! (Desktop avoids this by tunnelling over the derived SSH key, which Android does not do.)
3. **The declared-acts surface (`acts.rs`) leaks raw data types into the UI.**
   - [acts.rs](file:///home/aspiringsavage/Documents/FuerosNet/crates/daemon/src/acts.rs#L185-L518) currently exposes **18 flat acts** mixing routine patron choices with internal plumbing (`reload`, `stop`, `runner-refresh`, `running`, `acknowledge`).
   - Worse, its closed `Kind` vocabulary lacks semantic user types, forcing operators to face raw 64-hex `Kind::Keyhash` fields (`resource`, `owner`, `instance`, `presents`), raw Unix-epoch timestamps (`until: "in seconds since the epoch"`, [acts.rs](file:///home/aspiringsavage/Documents/FuerosNet/crates/daemon/src/acts.rs#L376-L379)), raw loopback port numbers (`port`, [acts.rs](file:///home/aspiringsavage/Documents/FuerosNet/crates/daemon/src/acts.rs#L256)), and 0-based list indices (`at: 0..high` for `grant-narrow` / `grant-drop`, [acts.rs](file:///home/aspiringsavage/Documents/FuerosNet/crates/daemon/src/acts.rs#L396)).
   - Likewise, [OperatorActivity.kt](file:///home/aspiringsavage/Documents/FuerosNet/crates/mobile/android/app/src/main/kotlin/com/comptus/fueros/OperatorActivity.kt#L450-L469) keeps a raw developer enrolment form (`10.0.2.2:7449`, 64-hex token, `"credentials, 48 hours each"`) and `"Show this identity's node-control ssh key"` on the primary screen.
4. **First-boot failure still drops the operator onto a raw SSH command.**
   - [launch/src/silence.rs](file:///home/aspiringsavage/Documents/FuerosNet/crates/launch/src/silence.rs#L135-L137) diagnoses *"machine up, node did not start"* cleanly, then tells a non-technical phone user to run `ssh root@<ip> 'cloud-init status --long; podman ps -a; podman logs --tail 20 rhtnd'`.
5. **The consolidated QR scanner ([future-features.md §1](file:///home/aspiringsavage/Documents/FuerosNet/Robot/future-features.md#L16-L55)) is still unbuilt.**
   - A regular user holding a QR code (contact card, package offering, ceremony exchange, or desktop pairing) still has to know *which screen* to navigate to first, forcing them to learn the app's internal taxonomy before scanning.

---

### 3. Opportunities to Catch & Handle Variability Automatically (Preserving Architectural Commitments)

All of the following keep zero central servers, zero global state, zero third-party key custody, and §8.3's self-describing node boundary intact:

1. **Generalise the `AttachAck` silent-reopen pattern into an *Attach-Driven Operator Maintenance Loop*.**
   - You already proved this pattern works cleanly with sealed packages (`AttachAck` field 8 → silent Control Frame 8). Reuse that exact attach hook for everything that passes the two-question rule:
     - **Automatic run renewal:** Have `AttachAck` (for the operator's own identity alone) include `run_ends_at` and `subtree_count`. Whenever `< 15` days remain on the 90-day run, the phone silently signs and sends the next 45-credential batch — no button, no screen, no expiry cliff.
     - **Automatic `AnchorEntry` re-signing & horizon delta push:** Whenever `subtree_count` crosses the re-sign threshold or local horizon rows changed since the last attach, sync automatically on attach instead of inside `OperatorActivity.drawInstances()`.
     - **Silent sealed-package wake after unattended OS reboots:** Since `unattended-upgrades` can reboot the VM overnight and lock sealed packages, let the node ring the operator's existing wake/doorbell endpoint on boot when sealed packages are waiting — allowing a background attach to reopen them automatically without manual intervention (or, if wake is off, notify the operator concisely: *"Your server restarted — open Fueros to unlock \<App\>"*).
2. **Move post-enrolment administration onto the operator's pinned QUIC session.**
   - This is the single highest-leverage simplification in the entire architecture — it fixes **two P0 security bugs** and **three UX/variability hazards** at once:
     - Eliminates cleartext HTTP port `7449` after initial bootstrap (no cleartext runner SSH key, no cleartext token rotation, no `--network=host` loopback takeover, no second firewall port).
     - Eliminates the per-device `SharedPreferences` admin token: any device restored from the operator's seed phrase immediately authenticates to the node over pinned QUIC and administers it seamlessly.
     - Unifies Android and Desktop onto **one** administration transport (eliminating Desktop's SSH-tunnel dependency for routine acts while keeping SSH purely as a break-glass recovery shell).
3. **Make first-boot cloud-init self-healing and self-reporting.**
   - Wrap `apt-get` and `podman pull` inside cloud-init in bounded retries with backoff (absorbing transient mirror/registry hiccups automatically).
   - Write the current bootstrap phase (`installing-engine`, `pulling-image`, `starting-node`, or `failed:<reason>`) to a minimal one-shot status file served until `rhtnd` binds (or readable via a tiny single-purpose pre-boot listener). Then `silence.rs` can offer *"Image download failed — Retry or Destroy & Relaunch"* instead of dumping an `ssh root@...` command on a phone screen.
4. **Auto-allocate internal container plumbing on the node.**
   - On `install`, let the node automatically pick an unused internal loopback/bridge port rather than requiring `port` in every offering and install form; auto-fill `owner` = current identity and mint `resource` automatically unless upgrading an existing install. That removes port-collision errors and two hex fields from the user's sight.
5. **Handle cloud-provider API token expiry gracefully.**
   - Store provider tokens in Keystore/Keyring and detect HTTP 401/403 from DigitalOcean/Hetzner inside `rhtn-launch` as a structured `TokenExpired` verdict that sends the operator straight back to the guided token walkthrough with their provider pre-selected, rather than surfacing a raw provider JSON error.

---

### 4. Implementing What Exists More Elegantly Without Exposing Internals

1. **Extend `acts.rs`'s closed `Kind` set with two semantic types (`Member` and `Expiry`) and a `tier` (`Routine` vs. `Advanced`).**
   - This preserves §8.3's self-describing node-declared contract (third-party nodes and packages still declare their own acts with no hardcoded per-version client screens), while letting the client render:
     - `Kind::Member` → a contact / subnet picker (never a 64-hex `Keyhash` input);
     - `Kind::Expiry` → *"Forever / 7 days / 30 days / Pick date"* (never *"seconds since the epoch"*);
     - `tier: Advanced` → tucked behind an expandable *"Advanced / Maintenance"* drawer (`reload`, `stop`, `runner-refresh`, `acknowledge`, manual enrolment `10.0.2.2:7449`, raw SSH key copy), leaving the main operator screen clean: **Servers · Apps & Permissions · Move / Destroy**.
   - Similarly, attach `grant-drop` and `grant-narrow` directly to each rendered grant row by grant ID rather than asking the user for a 0-based list index (`at`).
2. **Pull duplicated "on-rails" logic into a shared Rust client-shell layer behind `rhtn-ffi`.**
   - Right now, every UX rail you build (`Threads` sealed storage, `Acts` declaration parsing/hints, `Frame` CSP/origin/bridge, `Offering` pre-fill, `Relocate` rules, `Sizing` + horizon-crowding) is implemented twice "to the character" in Android Kotlin and Desktop Rust (and will be a third time for iOS Swift).
   - Moving these pure, platform-agnostic state machines into Rust behind `rhtn-ffi` (alongside `rhtn-model` and structured `Refused` error enums in place of 222 prose strings) shrinks both shells into thin native renderers, eliminates Android/Desktop feature drift, and removes the last wire-parsing leak in Kotlin ([Provision.kt](file:///home/aspiringsavage/Documents/FuerosNet/crates/mobile/android/app/src/main/kotlin/com/comptus/fueros/Provision.kt#L230-L247)).
3. **Ship the single universal `"Scan"` entry point ([future-features.md §1](file:///home/aspiringsavage/Documents/FuerosNet/Robot/future-features.md#L16-L55)) + post-install permission prompt.**
   - One scan button on the rail dispatches contact cards, package offerings, desktop pairing codes, and ceremony invites by parsing.
   - Immediately after an offering installs cleanly, chain straight into a one-tap permission step (*"Who in \<Subnet\> can open \<App\>?"* — offering the package's declared templates or *"Everyone in \<Subnet\>"*) instead of ending on a dead-end notice saying *"nobody may reach it yet"* ([light-client-requirements.md](file:///home/aspiringsavage/Documents/FuerosNet/light-client-requirements.md#L1994-L1997)).

### Bottom-Line Reassessment
The author's strategy — absorbing massive distributed-systems and DevOps complexity into the software so ordinary users interact with a Discord-like rail, one-tap invitations, QR codes, and guided pickers — is **sound and already visibly paying off** in the November codebase. The remaining gap is not philosophical; it is architectural unfinished business: finishing the shift from **screen-triggered** to **attach-triggered** automation, moving post-bootstrap admin onto the **pinned QUIC session**, replacing the last raw protocol inputs (`Keyhash`, Unix epoch, loopback `port`, SSH debug commands) with **semantic pickers and self-healing boot**, and unifying the duplicated rail logic below `rhtn-ffi`. (The two truly non-automatable adoption ceilings that remain outside this layer are the **4-minute continuous-camera ceremony UX** and the **absence of an iOS client**.)
