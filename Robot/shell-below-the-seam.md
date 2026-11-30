# Shell logic below the seam

**Why this file.** [author, 2026-11-29]: asked when the shell logic that exists
twice should move below the kernel seam, "Now"; and "I plan to implement the
iOS client from a fully tested and release ready Android client with all design
decisions frozen so that effort can focus only on the impedance between
platforms and not spawn design decisions for the project as a whole except
where strictly necessary."

**Where it goes.** `crates/shell` (`rhtn-shell`): no state, no clock, no
storage, no network; reads `rhtn-model` nouns and returns what a screen shows or
asks. English lives there. Carried in the ffi library
(`rhtn_shell::uniffi_reexport_scaffolding!`), generated for Kotlin as
`uniffi.rhtn_shell`, reached from the desktop as `rhtn_ffi::shell` (the
desktop's manifest still names `rhtn-ffi` and `rhtn-model` alone).

**What I told him wrongly** (2026-11-29, before the inventories): "six pieces
... written once in Kotlin and once in desktop Rust". Read against the code by
four read-only inventories:

| Piece | Kotlin | Desktop | Truly twice? |
|---|---|---|---|
| Relocation | `Relocate.kt`, 65 lines: rule, owner, host, question, answers | one inline rule (`main.rs`, the orb's mark); the question is never asked on the desktop | the rule only |
| Sizing | `Sizing.kt`, 237 lines, all pure | **none**: my grep matched CSS `box-sizing` | no |
| Offering | no pure object and no JVM test; the parser is already one (`client/src/offering.rs`, reached by both) | `offered()` in `main.rs` | the shell around the parser, and it differs |
| Threads | `Threads.kt` + `Front.kt` | `threads.rs` | yes, 15 differences |
| Acts | `Acts.kt`, all pure | `operate.rs` | yes, about 20 differences |
| Frame | `Frames.kt`, `ResourcePage.kt`, `Carrier.kt`, `Engine.kt` | `frame.rs`, `window.rs` | partly: the two engines differ by design |

## Order and state

| # | Piece | State |
|---|---|---|
| 0 | The crate, the binding, the JVM tests' access to the host library | done, `5b7ba5b9` |
| 1 | Relocation | done, `5b7ba5b9`: `shell/src/relocate.rs`, 4 tests; `Relocate.kt` removed; desktop calls `blocks` |
| 2 | Sizing | in the working tree: `shell/src/sizing.rs`, 8 tests; `launch_pickers` returns both lists with their lines and the words beneath, so the phone's screen sets adapters and no more; `Sizing.kt` removed. Not carried, the phone never calling them: `described`, `picked`, `whyAbsent` |
| 3 | Acts | done, `53d1be00` (21 crate tests, desktop's 5 act tests unchanged, 436 phone tests): `shell/src/acts.rs` with the declaration, the scoped lookup, the form (`opened`), the lists for a member and an expiry, `checked`, `next` and the screen's words; `Acts.kt` removed and `ActActivity` draws the form; the desktop's `operate.rs` re-exports the types and keeps adapters for its page. Not shared, and why: the desktop's `form` (it zeroizes the body), its page HTML and scripts (its view), and its sentences about what it brings (the phone refreshes the runner by itself before a host-key act and the desktop does not, a behaviour and not a wording) |
| 4 | Threads | done, `e7e96262`: `ffi/src/threads.rs` (5 tests), six `Participant` calls, `Storage` with `append`/`size`/`read_at` (no default bodies: uniffi refuses them on an exported trait, so nine Rust test shells and the round-trip fixture implement them); `Threads.kt` is the six calls, `desktop/src/threads.rs` the window's use (4 tests) with `unverified` held in memory; `Desk` takes `dm/<name>` and no other directory; the Kotlin round trip appends, pages and reads the index through the binding. `light-client-requirements.md` §9's 2026-11-14 sentence ("the application's conversation store is the first use of it") restated: the store is the kernel's own. **Told to him with the old words quoted** |
| 5 | Offering | done, `28a4936d`: `shell/src/offering.rs` (what is shown, what the two fields start as, the hints the install opens with, the words; 2 tests); the phone's screen draws it, and shows the kernel's own refusal sentence where it had shown the binding's `reason=` in front; the desktop shows the phone's narration and sends a port where the offering suggests none (7460) |
| 6 | Frame | done: `shell/src/frame.rs` holds label, methods, header names, request rule, header escape, delivery words, undelivered reasons, sheet, `styled`, page policy (`showing`, `runs`, `said`, `asking`, `says`, `script_asks`, `provenance`, `engine_status`, `node_going`, `resource_going`), and shared 16 MiB `MAX_BODY` [author, 2026-11-29]; `ResourceAnswer`, `PageShape`, `ResourcePage`, `UtilityAsk` moved to `rhtn-model`; desktop enforces `MAX_BODY` and delegates `engine_status` and `script_asks` |
| 7 | The desktop's own pairing exchange and seed derivation | done: BIP-39 phrase generation/validation and HKDF-SHA256 seed derivation unified in `rhtn_shell::phrase` (zeroizing intermediate buffers, exported via UniFFI); `desktop/src/phrase.rs` delegates to `rhtn_ffi::shell::phrase::from_words`; `desktop/src/pairing.rs` already delegates all crypto/framing primitives to `rhtn_ffi::native::local` and `Participant` (its remaining code is the desktop-only TCP listener side) |

## Threads: where it goes (designed and built 2026-11-29)

Not `rhtn-shell`, which has no storage. `light-client-requirements.md` §9 has
the threads among what the kernel persists and seals, and today each shell keeps
its own store and borrows `Participant::seal`/`unseal`. So the store goes into
the kernel, behind the ffi:

1. `ffi/src/device.rs` `Storage` gains `append(name, bytes) -> bool`,
   `size(name) -> u64`, `read_at(name, at, len) -> Option<Vec<u8>>`: raw, as
   `AndroidShell.files()` already does them for `Threads.Files`
   (`AndroidShell.kt`), and as `desktop/src/threads.rs` does with `std::fs`
   (`platform.rs`'s `Desk` is the desktop's `Storage`).
2. A kernel module (in `rhtn-ffi`, beside `client.rs`) ports `Threads.kt` as it
   is, the phone being the reference: names `dm/index`, `dm/people`,
   `dm/<peer>`; label `"<by>/dm/<peer>/@<at>"`; frame `[len][sealed][len]`
   big-endian; `PAGE = 50`; the page walk and the settlement fold (the message's
   own reason kept where the settlement has none); written through the platform's
   storage RAW and sealed under the application key, which is what
   `Participant::seal` uses, so the bytes on a phone stay what they are.
3. `Participant` methods: the index (read, write), the people (read, write),
   append, page. Records and pages as uniffi types.
4. Kotlin `Threads` and `Threads.Files` go; `Front.kt` calls the participant.
   The desktop's `threads.rs` goes; `main.rs` calls the participant, which also
   gives each identity its own store (the shared-directory fault).
5. Not carried: `decodeLegacy`/`migrateThreads` (no migration before release).
6. Later, its own slice: `Front.kt`'s in-memory conversation model, which the
   desktop has no twin of and a third shell would have to write again.

Phone behaviours that carry under "Android wins" [author, 2026-11-29: "Yes,
continue on those assumptions."]: a message that could not be kept is shown and sent;
"unverified" does not survive a restart.

## Frame: the plan (2026-11-29, not built)

Three steps, each its own commit, smallest first.

1. **What both shells already agree on**, into `rhtn_shell::frame`: the origin's
   label (the digest input, 31 bytes as 62 hex, the validation and both error
   sentences; each shell still writes its own scheme and suffix round it, since
   the engines differ), the five methods, the header names `rhtn-carried` and
   `rhtn-undeclared`, the method-and-path rule with its two refusals, the header
   escape, the three reasons, the delivery words, the stylesheet and `styled`.
   The digest is SHA-256: the shared crate has no dependency for it and the
   phone uses the JVM's, so either the crate takes `sha2` or the label is the
   kernel's to compute (`rhtn_ffi::native::sha256` exists; whether it is exported
   to Kotlin was not confirmed).
2. **The phone's page policy**, which the desktop has in other words or not at
   all: `showing`, `runs`, `said`, `asking`, `frameSays`, `provenance`, the
   script question, `engineStatus`, the two navigation rules. These read the
   kernel's `ResourceAnswer`, `PageShape` and `ResourcePage`, which are ffi
   records and which `Gateway.kt` copies by hand (`Shape`, `Page`, `Answered`,
   `Ask`). The shared crate cannot name ffi types, so **the records move to
   `rhtn-model` first**, which `Robot/implementation-plan.md`'s model section
   lists as owed from its first stage.
3. **What stays per shell and why**, said in each: the proxy and its secret
   (phone), the custom scheme and the client content-security policy (desktop),
   the engine preferences, the injected script's publication.

Not decided by "Android wins" and to put to him when reached: the desktop
declines a live session where the phone supports one, and the phone bounds a
body at 16 MiB where the desktop has no bound. Those are features one shell
lacks, not two wordings of one rule.

## Differences found, by piece

File and line for each are in the inventories as they were returned (not kept;
re-derive by reading before acting on any).

### Threads (`Threads.kt`/`Front.kt` against `desktop/src/threads.rs`)

Agree: labels, `[len][sealed][len]` framing, `PAGE = 50`, the `dm/...` names,
delivery names, the page walk, index defaults.

1. JSON key order differs (Kotlin writes in a fixed order, the desktop
   alphabetical); each parses the other. "To the character" in `threads.rs` is
   not true of the plaintext.
2. Control-character escapes differ; both parse both.
3. **Settlement fold**: Kotlin keeps the message's own reason where the
   settlement has none; the desktop replaces both.
4. `settle` decoding: Kotlin accepts negative and fractional; the desktop does not.
5. Non-UTF-8 plaintext: Kotlin never fails; the desktop marks the page broken.
6. `before` past the end of file: the desktop clamps; Kotlin returns a broken page.
7. `unread` parsing differs at the edges.
8. **`unverified`**: the desktop persists it in the people file; Kotlin holds it
   in memory and a Kotlin rewrite of the file drops it.
9. People write policy: the desktop skips an unchanged write and prunes
   defaults on write; Kotlin always writes and prunes on read.
10. `direct`: the desktop always writes true and never reads it; Kotlin tracks it.
11. **Append failure**: Kotlin shows and sends the message anyway; the desktop
    refuses ("not kept, so not sent").
12. Error types (Boolean/null against `Result<_, String>`).
13. Earlier pages: Kotlin holds pages in memory; the desktop re-reads each draw.
14. A thread with no messages: Kotlin lists one; the desktop lists on arrival or send.
15. Locking: Kotlin appends under one lock; the desktop's append has none.
- **Likely desktop defect, read and not run**: every identity's `Threads` is
  built over one directory, so identities share `dm/index` and `dm/people`
  and the last writer's replaces another's. Android scopes per identity.
- Kotlin only: the legacy single-file format (`decodeLegacy`, `migrateThreads`);
  no migration before release (memory), so it goes.
- Strings differ: "unsent: …" against "not sent: …"; "Press and hold their orb"
  against "Double-click their orb" (a platform difference that is right).

### Acts (`Acts.kt` against `desktop/src/operate.rs`)

Agree: the vocabulary string, the kinds, `brings`, tiers, most refusals and
their wording, `body`'s order and the `several` split, `form`/`escape`.

1. `Declared.act`: Kotlin has no resource scoping, so with two resources it
   validates against the first's; the desktop looks under the named resource.
2. Number parsing of bounds differs at the edges (floats, negative `max`).
3. `about` is read by Kotlin only and used by neither.
4. `refused` for text: Kotlin counts UTF-16 units, the desktop scalars.
5. `refused` for expiry: Kotlin refuses empty, the desktop accepts it (both
   callers skip empties first).
6. `body`: the desktop validates inside it; Kotlin validates in the activity.
7. `bounced`: no query is null in Kotlin and "" on the desktop.
8. `hints`: Kotlin tests the still-escaped key; the desktop decodes first.
   Duplicates: Kotlin keeps the last, the desktop all.
9. `unescape`: Kotlin accepts a sign in `%XX` and mangles astral characters.
10. `people`: the desktop has no hinted entry, so a suggested member nobody
    holds is dropped; de-duplication differs.
11. Expiry: Kotlin offers "as suggested: …" for a hinted value; the desktop
    loses a hinted `until`. Kotlin computes seconds at selection, the desktop
    at submit.
12. Choice: Kotlin starts unselected (field omitted); the desktop's select has
    no blank option, so the first literal is always sent.
13. `resource` prefill: the desktop fills it from the section; Kotlin from hints only.
14. Tier: Kotlin parses `advanced` and uses it nowhere, which is no gap: the
    phone lists acts by showing the node's own page, which folds them
    (`daemon/src/operator.rs`). The desktop folds them on its own page.
15. Status: Kotlin treats non-2xx as refusal; the desktop only 200 as ok.
16. Wording: "this client" against "this desktop".
- Side finding, unverified: `client/src/offering.rs` and
  `daemon/src/administration.rs` each hold another `unescape`, slicing a `str`
  at `i+1..i+3`, which may panic on a multibyte character after `%a`.

### Offering (`OfferingActivity.kt` against `offered()` in `desktop/src/main.rs`)

1. Refusal text: Android shows the binding's `reason=` in front of the
   kernel's sentence; the desktop shows the sentence bare.
2. Port: Android always sends one, defaulting to 7460; the desktop sends none
   where the offering names none.
3. What is shown before the act: Android narrates the name as a claim, the
   image, authority, port and the whole manifest; the desktop says one line
   and leaves the manifest in the form field.
4. Android lets authority and port be edited on its own screen first.
5. Android asks which instance; the desktop window is one instance already.
6. Empty paste: Android reopens the paste screen silently; the desktop says
   "paste the offering first".

### Sizing

No twin. The kernel already orders regions by concentration; Android discards
that order and re-sorts with capability first. `described` uses the default
locale. "Crowded" is `nodes > 0`, set in the ffi.

### Frame

Agree: the origin's digest input and label length, the five methods, the header
names, both refusal messages, the escape set, the three reasons, the styling
wrapper and the sheet's 18 rules, the delivery words.

Differ, most of it by engine: the origin's scheme and suffix
(`http://….localhost` against `rhtnr://….rhtn.invalid`); the desktop has a
client content-security policy and the phone none (the engine switches script
off instead); 3xx becomes 200 on the phone and is kept on the desktop; the
phone adds a default charset; the phone styles only the first page; outside-
origin requests are 403 on the phone and an empty 200 on the desktop; the
consent question's words differ and the desktop's comment calls them "the
phone's words"; the live session is declined on the desktop; the phone bounds
a body at 16 MiB and the desktop has no bound; the injected script's request
function is the same and its publication differs.

Stale: `Frames.resource` is cited in `window.rs` and `Frames.kt` and no longer exists.

## For the author, one at a time

| | Question | State |
|---|---|---|
| S1 | Where the two copies disagree, which is the reference: Android (which iOS is built from), or each difference on its own? | **decided 2026-11-29: "Android wins"**, with three examples in front of him (a message not kept is sent anyway; a grant validated against the first app's roles; the tier read and ignored). So the shared function does what the phone does. **What that does not settle**: a phone behaviour that is a defect by the documents or by an earlier ruling of his is reported as a defect and not carried silently (Acts 1, the grant validated against the wrong app's roles; Acts 14, the tier he asked for on 2026-11-28 and the phone never drew) |
| S2 | Threads 11: a message that could not be kept is sent anyway (phone) or not sent (desktop) | settled by S1: the phone's |
| S3 | Threads 8: whether "unverified" survives a restart | settled by S1: the phone's |
| S4 | Acts 14: the Maintenance fold on the phone | **no gap, and I told him there was one, twice** (2026-11-29). The phone lists a node's acts by showing the node's own page, and that page folds them: `crates/daemon/src/operator.rs` sorts advanced acts last under `<details><summary>Maintenance</summary>`. The Kotlin field was unused because nothing in Kotlin lists acts. Corrected to him |
| S6 | Acts 1: with two apps on a node the phone validates a grant against the first app's roles | **decided 2026-11-29: "Look under the named app"** |
| S5 | Offering 2 and 3: the default port, and what is shown before the act | settled by S1: the phone's |
