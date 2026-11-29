# `crates/` — the RHTN implementation workspace

A Cargo workspace beside the specification, laid out by
`Robot/implementation-plan.md`.  The root documents are authoritative on every
protocol fact; code cites them and never the other way round.

| Member | What it is |
|---|---|
| `acceptance/` | The acceptance-test catalogue, its checker, and the stubs generated from it. Present from the start, so the tests owed are counted before any crate exists |
| `codec/` | `rhtn-codec`: deterministic CBOR validated on the received bytes, the §1.3 bounds, envelopes and signer sets, frames and the unsigned message families. No signatures, no state |
| `crypto/` | `rhtn-crypto`: hybrid identities, signing, and verification of envelopes, records, responses and presentations over what the codec parses. The corpus test lives here because it needs both, and X-Wing and the split seal a direct message is sealed with |
| `archive/` | `rhtn-archive`: the chain and its back-pointers, archive fetch and backward verification, the local topology table a node keeps of the bindings it has verified, the signed locator and the seal that closes a line, and the series chain a subject presents and a holder ranks, and the node key and the sealed objects the network carries without reading, and the resource objects: scopes, the owner-signed catalog entry, the abuse report, the query, the registration and the request with their replies |
| `transport/` | `rhtn-transport`: QUIC and TLS 1.3 sessions with raw-public-key mutual authentication, control frames, 0-RTT deferral, attach, heartbeats and failover, STUN Binding answered and asked on the QUIC socket, and the direct payload path: candidates, the dial race that is the connectivity check, and a connection that opens no session |
| `node/` | `rhtn-node`: what a node decides above the session — the topology store and the forwarding rule, the rootward memo, resolution and the anchor table, currency and its ladder, peering and replication, the mailbox on disk — and `LiveNode`, which binds them to real sessions and serves its own archive on request, and the node-key service: a rotating key per recipient, the one before it accepted for its grace and kept while anything sealed to it is queued, and the direct path per peer, gathered only inside the horizon, held or failed, with the relay otherwise; the catalog answered from entries registered over their owners' sessions, filtered at answer time; the gateway that evaluates a resource request in the normative order, parses and re-serialises the message, presents the credential, and ends a hosted session on a row change; and the package host's export list |
| `sim/` | `rhtn-sim`: an in-process multi-node harness with a datagram-level path that drops, delays, blackholes and replays, and the mesh the TLA+ models are restated over, and an emulated NAT with RFC 4787's mapping and filtering behaviours |
| `client/` | `rhtn-client`: the participant client above the session — the two constructions a ceremony fixes to the byte, the sealed capture store a compliant holder cannot open unaided, verifier selection by recognition, consent and key grants, the verifier's and the subject's sides of a query, record assembly and the checks a signer makes, the ceremony over device I/O behind an interface, and recovery: the meeting where a prior counterparty is its own querier, the adoption on both halves, and the subject's own lines sealed, reissued and proved by their chain; and payload confidentiality: a direct message sealed to the person and to a node key fetched for it, always through nodes, and the direct path or the relay for the rest, and the channel's dispatch; and the catalog view swept and cached, with a brokered service matched against its signed entry; and the client on a device that holds no seed (design §23.3), the identity's own acts refused there by name, its bundle carried unsigned to the ceremony device and back, and delegations issued on the device that holds the seed; and everything a restart would lose written as relations of its own, each its own blob, and restored whole or not at all, the horizon waking from its snapshot |
| `adaptors/` | `rhtn-adaptors`: `rhtn-client` bound to what is local to its process, for a light client beside its serving node and for a node that is a participant alike — the client on a thread of its own; the node beside it as its serving node; the direct payload path over the transport's socket, the client's own or the node's, with candidates offered as their own payload kind over the relay on the first send, a delivery bounded by the dial's time, and the relay and a held path each switchable by the person's override; a verifier hosted here answered on the request stream of the node hosting it, the subject's copy on the payload channel; and the courier that carries the rest. What the documents leave unwritten, a serving node's leg to a client attached over the wire and a client's hand-off of payload to relay, is a seam with the in-process implementation behind it |
| `policy/` | `rhtn-policy`: the reference flow metric over the graph an evaluator builds, the policy interface a node consults, and the conformance test that reports what a substitute policy gives up. `cargo run -p rhtn-policy --example report` prints the report for the reference and a decay policy |
| `cli/` | `rhtn-cli`: `rhtn`, the developer command line — `inspect` decodes bytes with the parser a node uses and prints the shape, the derived values and the verdict, saying unverifiable where it holds no key; `keys` mints and examines identities without ever printing a private half; `probe` attaches and asks only the three questions the wire calls read-only |
| `ffi/` | `rhtn-ffi`: the one boundary the mobile shells bind to — the client's operations outward, the platform's camera, channels and clock inward, and the value types that cross; a device holding a delegation and no seed started from the identity's material, its transport seed and the run its ceremony device signed, with delegation issuance and the bundle's signature crossing the boundary in either direction; the client's state written through the platform's storage object and read back whole at the next start, a backup exported and restored; the sibling cache kept across sessions and restarts, the serving node dialled first and the cached siblings where it is dark, failover after three missed intervals driven inside the kernel and shown as a status and an event, and maintenance on the kernel's own clock; the direct path on a socket of the kernel's own, gated to the horizon and to the person's override in both directions, and the catalog swept and shown; the whole surface annotated for `uniffi`, with a `harness` feature exporting a test node and identities for a binding's own round trip and `kotlin/RoundTrip.kt` driving the generated Kotlin against a real node. No decision is taken at the boundary that is not taken below it |
| `desktop/` | `rhtn-desktop`: the operator's desktop for standing up a node — the provider's own console in a window beside the steps for it, the token pasted back, tried once and kept by the kernel with the identity as the phone keeps it, and the launch driven from there. It links `rhtn-ffi` and the model and nothing else beneath them: what it takes from below the boundary is named in `rhtn_ffi::native`. **The window is behind the `gui` feature** and off by default, so the gate and a container with no desktop libraries build and test everything below it; `--features gui` needs the system web view's development files (WebKitGTK and GTK 3 here), which `crates/desktop/README.md` names |
| `daemon/` | `rhtn-daemon`: `rhtnd`, a node run from an operator's configuration — the file read strictly and refused rather than defaulted, the identity read and never minted, or, for an instance holding no seed (design §23.3), the operator's material, a transport key minted on the instance and a directory of credentials the operator's client signed, with the operator-signed endpoint record and anchor entry served in place of any of its own, and a standing acknowledgement policy (`acknowledge`) under which the node acknowledges adoptions below its subordinates as they arrive; the queue, the one-time pools and the topology store loaded before a session is accepted and written back on the way out, the upstream attached where one is named, and the operator's three views of what the configuration exposes |
| `conformance/` | The reviewer's conformance harness: tests written against the specification by a reviewer who saw neither this workspace's tests nor `Robot/`, moved here on 2026-09-22 so the gate runs them on every change and a reviewer's reproduction of a finding stays a regression for good. **We repair what stops a reviewer's test compiling and never what it asserts**; an assertion changes only when the reviewer changes it or the author withdraws it. The reviewer's reports at a commit are not tooling and are not in the tree |
| `model/` | `rhtn-model`: the nouns, once — the read model every client of the protocol shares (full identities, wire-level enums) rather than a copy of its own |
| `shell/` | `rhtn-shell`: what every shell computes before it draws, once — the rules and the words a screen needs from the model's nouns, with no state, clock, storage or network, carried in the ffi library and generated into the Kotlin binding beside the kernel's, so that the Android shell, the desktop and the shell written next hold no copy [author, 2026-11-29] |
| `engine/` | `rhtn-engine`: the reference client's biometric engine, SFace with YuNet for detection and alignment over `tract`, so one implementation serves every platform the kernel builds for |
| `launch/` | `rhtn-launch`: launching an instance at a hosting provider — the enrolment token, the configuration the instance cannot supply for itself, the once-run script, and the wait for the address — for the phone, the desktop and `rhtn node launch` alike; and, behind its `tls` feature, the HTTPS client over the system's trust roots that the desktop and the command line speak to a provider with, which the phone's library does not link |
| `reach/` | `rhtn-reach`: an operator's way to the machine their instance runs on — an ssh session opened with the host control key the seed derives, the administration surface's socket through it, and a command's output — for the phone's kernel and `rhtn` alike (`infra-client-requirements.md` §9.3) |
| `participant/` | `rhtn-participant`: `rhtnp`, a participant an experiment can drive. An instrument and not a product |
| `resources/` | `rhtn-resources`: what a host keeps for a package it hosts — its storage block and its log, bounded as the package declared, and the most it carries back from one (`infra-client-requirements.md` §9.3). The node runs no package itself: a hosted package is software its operator chose to run, in a container on a socket of its own (§9.2) |
| `testapp/` | `rhtn-testapp`: a test resource that asks a real client for every utility in turn, takes each answer back and verifies it, hosted on a bench node as a package |
| `mobile/` | The light client application: Kotlin on Android and Swift on iOS over `ffi/`. Not Cargo members; the gate runs the Android shell's unit tests where its toolchain is present (step 4c) and builds no APK. They live here because eight of the nine manual product entries are theirs, and an entry is marked by a marker in a file the catalogue's walk reaches |

Crates arrived in the plan's milestone order, `rhtn-codec` and `rhtn-crypto`
first.  Each one implements catalogue entries and marks them
`// acceptance: XXX-NN`; the stub count falls as the implemented count rises.

**The gate is `./check.sh`.**  It compares the specification pins (the code's
own, `spec-pins.json`, advanced only by `tools/pincheck.py --accept`, and the
vectors'), checks the catalogue, checks that the generated stubs match it,
checks the format at rustfmt's default width, lints, checks licences and
advisories against `deny.toml`, builds and tests the workspace, and bounds
the build cache (`tools/sweep.sh`), since cargo names every artifact by
hash and deletes nothing itself.  **Two halves, and the larger one is not
cargo-sweep's**: `incremental/` holds a session cache per crate per
fingerprint that nothing collects — every feature flavour and every
`--all-targets` pass leaves one behind for ever, and cargo-sweep does not
reach them — so `sweep.sh` keeps the two newest sessions of each crate and
anything touched in the last three days and removes the rest, then lets
cargo-sweep take whatever it can attribute to a build no longer current.
Only this workspace's own crates have sessions, dependencies being built
without incremental, so a prune costs one slower build of our own code.
It is
separate from `models/run-all.sh`, which runs on a different cadence, and it
fences cargo the same way that script fences the prover.  The reformat of
2026-09-22 is listed in `.git-blame-ignore-revs` at the repository root; set
`git config blame.ignoreRevsFile .git-blame-ignore-revs` once and blame reads
through it.

**Load tests.** TOP-46 fills what a holder keeps for a prerequisite that
has not arrived and checks the order at the ceiling. The production
ceilings (768 in `archive/src/topology.rs`, 256 in `node/src/store.rs`)
take about two thousand signed and verified records and about two minutes
each in debug to reach, so the gate runs the three tests at a reduced
ceiling, set by `Table::with_pending_ceiling_for_tests` and
`TopologyStore::with_pending_ceiling_for_tests` and never by a deployment,
and skips the production-size runs, which stay in the suite under
`#[ignore]`. `tools/load-tests.sh` runs exactly those: run it whenever
`archive/src/topology.rs` or `node/src/store.rs` changes and before any
release. `check.sh` does not run it.

**Robustness.** The gate runs DEC-01 and DEC-02: every proper prefix of every
accepted fixture, and 48 seeded mutations per fixture. The hours-long run is
`RHTN_FUZZ_SECONDS=3600 cargo test -p rhtn-crypto --test fuzz -- --nocapture`,
which stacks mutations and prints its seed. Coverage-guided fuzzing runs
beside it: `codec/fuzz/` holds five libFuzzer targets, one per decoder layer,
seeded from the accepted fixtures by `codec/fuzz/seed.py`; the gate runs each
for a bounded time with a memory cap when a nightly toolchain and `cargo-fuzz`
are present, and the long run is `cargo +nightly fuzz run <target>` in
`codec/`. Neither replaces the seeded runs, which are what the entries
specify; the guided search adds coverage on top.

**Field-test diagnostics** (`Robot/field-test-diagnostics.md`, milestone
M1). The kernel, the facade and the archive's held list raise `tracing`
events at the sites the plan's section 3 lists: the ceremony step by step,
the payload path, the verifier's and the subject's sides, the horizon, the
platform's callbacks, and one span with an `ffi.call`/`ffi.return` pair per
exported `Participant` method. Every field is built by `rhtn_client::diag`'s
constructors (`id8` truncates an identifier to eight hex characters; counts,
sizes and milliseconds are numbers; variants are names), and
`client/tests/diag.rs` runs a whole harness ceremony, a payload session and
a recovery under a collector and asserts that no eight-byte run of any seed,
capture key, consent, profile or session key it produced appears in any
rendered event.

*Two flavours, chosen by cargo features, and the releasable one is the
default.* `rhtn-client` and `rhtn-ffi` carry `default = ["releasable"]`,
and `releasable` enables `tracing/max_level_off` (and
`release_max_level_off`) together with `log/max_level_off` (and
`release_max_level_off`). In `tracing` 0.1.44 `STATIC_MAX_LEVEL` is chosen
by the most restrictive `max_level_*` feature set anywhere in the build
graph, since cargo unifies the one `tracing` crate's features across it;
with it at `OFF`, every `event!` is a comparison against a constant. The
`log` cap is needed because the workspace enables quinn's `log` feature,
which is `tracing/log`, and under it each `event!` keeps a second branch
that forwards to the `log` crate at runtime, gated by `log::max_level()`,
which is not a constant; capping `log`'s static level makes that branch
constant too, and nothing in the workspace installs a `log` consumer. The
one span, the facade's per-method `ffi.call`, is created only under
`span_enabled!`, since a disabled span made by the macro keeps its callsite
metadata by design. With all three in place the optimiser removes the
bodies, the field expressions and the callsite strings: a release build of
`librhtn_ffi.so` carries no event name (`strings
target/release/librhtn_ffi.so | grep -cE 'cer\.begin|ffi\.return'` is 0);
a debug build keeps the dead branches, as debug builds do, and is not the
releasable artifact. The field-test flavour is built with
`--no-default-features --features fieldtest` on `rhtn-ffi` (or
`rhtn-client`); it keeps the hooks, and `rhtn-ffi` installs
`rhtn_client::diag::json::JsonLines`, which renders each event as one JSON
line and hands it to the platform's ninth object, `Diagnostics`, as it
happens. The two features together are a compile error. Because feature
unification is what carries the choice, every workspace crate that depends
on `rhtn-client` other than a leaf (`rhtn-adaptors`, `rhtn-ffi`) declares it
with `default-features = false`, so the leaf decides; `check.sh` builds the
workspace with defaults and so gates the releasable flavour. The
`Diagnostics` object is handed over in both flavours, for one `Platform`
shape and one generated binding; `rhtn_ffi::device::Silent` is the no-op.

*The daemon and the instrument are leaves of the same kind* (milestone M2).
`rhtn-daemon` and `rhtn-participant` carry the same `default =
["releasable"]` and the same caps, and `rhtn-participant` names `rhtn-ffi`
with `default-features = false` so that the leaf decides; `rhtn-node` and
`rhtn-transport` take `tracing` unconditionally and inherit the choice.
`rhtn-cli` is a leaf too: its `default = ["releasable"]` passes the
choice to `rhtn-client` and `rhtn-daemon`, which it names with
`default-features = false`. `rhtn-desktop` links `rhtn-ffi` alone, with
`default-features = false`, so the desktop's own feature decides.
`rhtn_node::diag` is the node-side copy of the client's constructors
(`id8`, counts, sizes, milliseconds, and the renderers for `Decision`,
`MemoOutcome`, `Step`, `Replicated`, `Delivery` and `AckTaken`, written
out because their `Debug` prints whole keyhashes or the object itself);
`transport::session::Event::summary` does the same for the session log,
whose `Log::push` raises every event as `transport.session` whether or not
the log records, so a daemon needs no recording log, which would keep
every event for the session's life. The daemon's `[log]` table (`path`,
`level` in off, error, warn, info, debug, trace) is read by every build;
under `fieldtest` `rhtn_daemon::diag::install` opens the file for append,
writes the anchor line and installs `rhtn_daemon::diag::JsonLines` (the
client renderer, copied, with the level answered from `enabled`); under
`releasable` it says once on stderr that the build logs nothing. `rhtnp
--log <file>` is the same for the instrument, through the FFI's
`Diagnostics` object. **The anchor**: each file carries one `diag.anchor`
event whose `unix_ms` field is the wall clock at the `ms` it carries (the
daemon writes it as the file's first line; the instrument raises it once
the FFI's renderer is up, so it follows the first `ffi.call`), and `rhtn
diag merge <file>...` places every line of a file at `unix_ms + (line.ms
- anchor.ms)`, orders the files' lines together, prints the timeline, and
summarises: sources and anchors, the `cer` and `meet` layers' steps with
the time between them, every refusal and abort (by level, by name, or by a
field whose value begins `Refused`, `Malformed`, `Failed`, `Unbound`,
`Conflict` or `Abort`), and counts per layer and per event. A file with no
anchor is placed by its own `ms`, which sorts it first, and the summary
says so. `cli/tests/diag.rs` merges two fixture files;
`daemon/tests/fieldtest.rs`, under the feature, runs two `rhtnd` processes
with `[log]` tables and merges their files with every `Decision` visible.

