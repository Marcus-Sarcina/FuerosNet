# Resource — requirements

**What a package must do to run on an infra node and be reachable through it.**
Companion to `network-design.md`, which is authoritative on protocol; this document
is authoritative on what a resource must implement.

**Split of responsibility.** Operator-side *obligations* — what a node must do to
host, confine, and bind roles — are in `infra-client-requirements.md`. This document
states the **resource's side of the same boundaries**: what a package must declare,
tolerate and accept. Where both documents discuss packaging, sandboxing or roles,
they are describing the two halves of one interface, not repeating each other.

Design rationale is in design §11.

**This document states no protocol rules of its own.** Where it repeats one for context it cites the section that owns it, and the cited document governs on any disagreement. It cites design sections rather than
restating them, because a restated fact is one that will drift.

**On the force of these requirements**: commitments, not enforceable rules —
`network-design.md` Appendix A.2 states why, once, for all three requirements
documents. Where a requirement leaves a visible artifact, that is noted in place.

---

## 1. How a resource is reached

**The infra node is the front door; the resource is behind it.**

This is an authenticating gateway — a reverse proxy where the node carries the
resource's traffic, a broker where it authenticates and hands off (§3).
Implementers have priors for that arrangement, which is the whole benefit claimed
for it, and the novelty stays confined to *how the gateway decides*, which is
where the novelty belongs.

**The resource never reads network state.** The infra node evaluates access and
presents the result as a credential; the resource sees an authenticated principal
holding roles, exactly as a SaaS product sees a user arriving through a corporate
gateway. A compromised resource therefore leaks its own data, not the owner's
archive.

This dissolves the read-surface question rather than answering it: a resource
never reads owner state directly, so no read-scoping interface — a
security-sensitive surface — needs to exist at all.


## 2. What the gateway presents

The credential a resource receives, and the whole of what it knows about a caller:

| Field | Contents |
|---|---|
| **Principal** | A **pairwise identifier**, `SHA-256("rhtn/1:pairwise" \|\| resource_keyhash \|\| user_keyhash)` — stable per user per resource, and not the user's network keyhash (design §11.0.2) |
| **Roles** | The role names this principal currently holds, from those the package declared (§7) |
| **Audience** | The relying party it was minted for. **An authorisation assertion is valid only there; one naming a different party MUST be rejected** (design §11.0.4) |
| **Validity** | The session. Role changes end the session rather than mutating it (design §11.4) |

**A resource sees nothing else.** No topology, no archive, no keyhash, no
membership predicate, and it cannot ask. The node evaluated access; the resource
receives the result.

**Per-user functionality works normally**: the principal identifier is
deterministic, so ownership, history and preferences behave as with any stable user
id. Most applications need to distinguish users holding identical roles, and this
does.

---

## 3. How a request arrives

**There are two legs, and only the second speaks HTTP on the wire**, and conflating them produces a
claim that cannot hold: HTTP/3 is selected by ALPN token `h3`
at QUIC connection establishment absent some other selection mechanism
(RFC 9114), while the client's session already
negotiated `rhtn/1`. You cannot layer standard HTTP/3 onto that connection.

| Leg | Transport | Framing |
|---|---|---|
| **Client → node** | The existing `rhtn/1` QUIC session | A `ResourceRequest` on a **new bidirectional stream**, request type 6 (`wire-format.md` §11), not a stream-0 control frame. No HTTP transport — the application request rides inside the frame as a serialized HTTP/1.1 message (`wire-format.md` §11) |
| **Node → resource**, *where the node carries the traffic* | A local socket for a package hosted on the node; **HTTPS, required**, where it crosses a network | **Ordinary HTTP**, carrying the headers below |

**The second leg often does not exist at all.** design §11.7's
default is **broker rather than proxy**: the node authenticates and hands off, and
the user's client connects to the service itself. **Do not assume a client's
resource traffic passes through its node** — a light client runs on an
ordinary network-enabled device and can make its own outbound connections, and an
adaptor that makes the node a third-party authenticator to a directly-attached
service is exactly the single sign-on shape §10 describes.

**Where the node does carry the traffic, HTTPS is required wherever that leg crosses
a network**, and plain HTTP is permitted only on a local socket to a package the
node hosts itself. The node already reads the request — it inserts the credential —
so what the far leg protects is everyone *else*: an operator relaying to a resource
elsewhere must not put an authenticated principal and an application body on the
open network.

**The node is a reverse proxy that authenticates; the resource is an origin server
behind it.** And the proxy's two sides speak different protocols, which is what a
proxy is for. Nothing requires the client's transport and the resource's transport
to be the same, and requiring it was the error.

**The credential travels as request headers**, inserted by the node:

| Header | Contents |
|---|---|
| `rhtn-principal` | Pairwise identifier, base64url (§2) |
| `rhtn-roles` | Role names held, comma-separated. **May be empty** |
| `rhtn-audience` | This resource's keyhash, a request naming another MUST be rejected |
| `rhtn-session` | Session identifier, so a resource can correlate requests and notice a session ending |

**The roles you receive are application actions.** `discover` and `connect` are
reserved for the node's own evaluation (design §11.4) and never appear here — a
request reaching you is what a `connect` grant looks like, and you are not present
for a discovery decision. **Do not expect them, and do not treat their absence as a
missing grant.**

**So `rhtn-roles` may be empty, and that is not an error.** `connect` is the
gate and it is spent getting the request to you; the application roles are what you
were given on top of it. **An empty list means a caller the node admitted and to whom
the operator has granted nothing further**: decide for yourself what that principal
may do, exactly as you would for any role set you do not recognise. It does not mean
the node failed to populate the header.

**Header encoding.** No value carries characters needing escaping:
`rhtn-principal` and `rhtn-audience` are base64url keyhashes, `rhtn-session` is
a base64url opaque identifier, and `rhtn-roles` is RFC 9110 list syntax — a
comma-separated list of role names, each an HTTP `token`, the comma being the
list delimiter rather than part of any name. **base64url here is RFC 4648 §5 without padding**: no trailing
`=`, since a strict parser given the other spelling rejects bytes that decode
identically, and one of the two had to be named. **Role names are `[a-z0-9_-]`, 1–32 bytes, matched
byte-for-byte** — no case folding, no escaping, and no comma admitted. **They
form a set** [2026-09-02]: duplicates carry no meaning and a conforming node
does not emit them. **A principal holds at most 64 application roles per
resource** [2026-09-02] — bounding the header near 2 KB, inside common HTTP
stack limits, and the bound is enforced where it can be seen: a node refuses
to *materialise* a row it could not encode, so the operator hears about an
over-wide role assignment at configuration time and no request-time failure
code exists, because none can occur. **Their
order is not significant and carries no information**, so do not key a cache on the
header's bytes; match names, not the string.

**A session identifier is opaque to you and unique within the issuing node.** Do not
parse it, do not assume a width, and do not treat it as globally unique — it
identifies one node's session and nothing else.

**It is also per resource.** One caller's session with a node yields a
*different* identifier for each resource it reaches, on the same reasoning as the
pairwise principal (design §11.0.2): an identifier common to two resources would
re-link the same caller across them and undo the separation the principal was
derived to create. Two resources comparing notes learn nothing from it.

**You are not notified when a session ends.** There is no teardown message on the
hosting path; you observe it as requests ceasing to arrive under that identifier
(design §11.4). **Do not hold state that requires a close signal.**


**Responses are ordinary HTTP.** The node relays them; it does not interpret them.

**One request, one answer, and nothing of a browser's around it** [author,
2026-11-24]. Where a member's client frames your page (§3.4), what reaches the
frame of your answer is its status, its declared type and charset, its
`content-security-policy` and its body; every other header stops at their
client. So **a redirect is not followed**: answer with the page you would have
sent them to. **No cookie is kept and none is sent**: who is asking is in the
headers above, on every request. **No connection is upgraded or held open**
(`wire-format.md` §11.2): say that something waits with a notice (§3.3). And
**an answer is one message, whole**, within the bound `wire-format.md` §11
sets: 16 MiB, head and body together, and your host takes no less from you
[author, 2026-11-24]. One past it reaches nobody: the asker is told you are
unavailable, and your operator is told why. **What is larger than one message goes as parts**: a file as numbered
parts the page fetches in turn, audio or video as segments of a few seconds
each, played as they arrive. That is how large and continuous content is
carried, and nothing in it asks more of the path than a `GET`.

**What must arrive as it happens goes through a channel you declared**
[author, 2026-11-24, 2026-11-25]. A call, or a broadcast watched as it is made,
is neither one answer nor parts fetched in turn, and it does not pass your host:
a member's client opens a real-time connection for it inside a live session the
person approved (§3.4), **whether or not anything of theirs is sent**: watching
is a live session too. **Say in your manifest (§8) where your pages stream**, so
that your operator reads it before deciding to trust you:

- **a port you hold on your host's own machine** (`media_port`), whose address
  your host tells you (§3.3's `rhtn-media`);
- **endpoints elsewhere**, each named (`media_endpoints`);
- **your members' own devices**, one to another (`media_members`), where the
  endpoints are ones you verified as belonging to members you authorise.

**These are your statements, and your operator's judgement is what holds you to
them.** A member's client gives a page a real-time connection for the session
the person approved and for its seconds; it cannot confine where that session's
datagrams go, and does not pretend to (design §1.1). **Agree a session by
requests like any other**, an offer and an answer each one request, **and that
is where you learn who it is**: nothing on your port passed your host, so no
header there says who is sending and no budget of yours is counted. What you
accept on it is yours to tie to a principal you were given on the path above.
**Whoever a session reaches sees the address the member's device sends from**:
you on your port, which on the path above only your host sees, and another
member on theirs, as two members who message each other directly already do
[author, 2026-11-25]. The port is on your host's machine so that one machine is
all an operator runs: when your members outgrow it they take a larger one, and
are never asked to keep a second service for your media.

### 3.1 The header-spoofing hazard

This pattern has one characteristic failure, so both halves are
stated as requirements:

- **The node parses the HTTP message and re-serialises it; it does not forward your
  caller's bytes** (`wire-format.md` §11.2). Anything ambiguous is rejected rather
  than normalised, and exactly one message is emitted per request. **You receive what
  the node's parser produced**, which is what makes the header replacement below
  meaningful.
- **An authenticating intermediary MUST remove every caller-controlled value in the
  namespace it uses for trusted identity or authorisation assertions, before
  inserting its own.** Present encoding: the node strips inbound `rhtn-*` headers.
  A client that sets `rhtn-roles: admin` and has it forwarded has defeated the
  entire gateway.
- **A component behind an authenticating intermediary MUST NOT treat
  intermediary-asserted metadata as authentic unless it can verify the path the
  request arrived by.** Present encoding: do not trust `rhtn-*` headers on any path
  other than the gateway's.
  If a resource is reachable directly — bound to a port, on a shared host. It must
  either refuse such connections or ignore the headers on them. **Being behind a
  gateway is a deployment fact, not a property the resource can verify from the
  request.**

**Where a resource cannot guarantee it is unreachable except through the node**, it
should require a shared secret established at package installation, so
gateway-inserted headers are distinguishable from client-supplied ones. **The
secret is the one your host started you with** [author, 2026-11-15]: handed over
as an argument at your start, presented by the node as `rhtn-secret` on every
request it relays to you (`wire-format.md` §11.2), and the same one you present
to your host's surface (§3.3), one secret both ways. Read the node's `rhtn-*`
headers on a request that presents it and on no other; answer a request that
does not as you would an anonymous one.

### 3.2 Why HTTP rather than something purpose-built

- **HTTP is what the resource end already speaks.** The node-to-resource leg is a
  fresh connection regardless, to a local socket or an external vendor, so HTTP
  there costs nothing a bespoke protocol would save, and buys every existing
  server, library and debugging tool.
- **It is what resources already speak.** SaaS, local services and the IdP plugin
  case (§5) all expect HTTP, and the plugin needs it regardless for SAML or OIDC.
- **The request path carries no trust** (design §11.0.3), so nothing here needs
  signing, canonical encoding or domain separation. A purpose-built framing would
  buy properties this path does not require.

### 3.3 What arrives from your host, on paths that are its own

**Paths under `/.rhtn/` are the node's** [author, 2026-10-26]. The node refuses a
member's request naming one before it reaches you; **a target with more than one
reading is refused outright** [2026-10-27] — a percent-escape of an unreserved
character or of a path separator, or a dot segment — because a path the node and
your router read differently is a path neither of them decides, and
`PUT /%2erhtn/envelope` was such a path. Every control request also carries
`rhtn-control: node`, and a member's `rhtn-*` headers are stripped before the node
inserts its own (§3.1), so **a member cannot forge one through the gateway**. It is
the one door you already have — the same authenticated hop, the same parser's
output — carrying what your host has to tell you rather than what a member asked.
No host binding is added for it (§9, `infra-client-requirements.md` §9.2): a
package that runs on a port of its own and one that runs in the sandbox receive it
alike.

**What that does and does not settle.** For a package in the sandbox it is
conclusive: nothing but the node can call you. **A resource holding its own port
is reachable by any local process that can open it**, and for you §3.1's rule
stands unchanged — being behind a gateway is a deployment fact, not a property you
can verify from a request. Bind where only the node reaches you, or require the
secret §3.1 describes. Neither the path nor the header is a secret, and reading
either as proof of origin on a port anyone can open would be the header-spoofing
hazard §3.1 exists to name.

**Your response's `rhtn-*` headers are dropped on the member path** [2026-10-28].
The node strips the namespace on the way out as it strips a caller's on the way in
(§3.1, `wire-format.md` §11.2), so do not answer a member in it and do not expect
one to arrive: it is reserved for what a host says, in both directions. Your
answers on the control paths above are a different exchange and keep theirs.

**Three exchanges travel there today**, the hosting side of the application
federation your package may take part in. Each carries `host` as the authority the
operator bound and `rhtn-audience` naming you.

| Request | Carries | Your answer |
|---|---|---|
| `PUT /.rhtn/relationships` | the instances your operator configured yours to federate with: a patron's instance, subordinates' instances, named kin, each a resource keyhash; **and what your host provides you** [2026-10-30], as headers — `rhtn-host`, the surface versions it offers; `rhtn-block` and `rhtn-block-bytes`, where your storage block is and its ceiling; `rhtn-log` and `rhtn-log-bytes`, your log and its retention (`infra-client-requirements.md` §9.3); `rhtn-notices`, where you say what waits for a member (below) [author, 2026-11-23]; `rhtn-media`, where the machine your media port is on is reached, where you declared one and your host publishes an address: your port at each of its addresses, as `address:port`, space-separated (§3) [author, 2026-11-24]; and `rhtn-secret`, what you present to reach any of them | 2xx once taken; it is repeated until then, and again whenever they or the host's facts change. **Nothing else is delivered to you until you take it** [2026-10-27]: a directive is acted on under a snapshot of who may send you one, and until you answer you have accepted no snapshot |
| `PUT /.rhtn/envelope` | one **envelope** from a related instance, with `rhtn-origin` (that instance, hex) and `rhtn-relation` (`patron`, `subordinate` or `kin:<name>`, the node's reading of your operator's configuration) | 2xx to take it, which the node remembers; the body may carry envelopes to send (below) |
| `GET /.rhtn/outbox` | **the items the node has taken**, as `?taken=a,b` [2026-10-27] | 2xx with `{"emit": [{"item": …, "to": …, "envelope": …}, …]}`, empty where you have nothing to send; `to` is `patron`, `subordinates`, `kin:<name>` or one related instance in hex |

**An envelope is one instance's claim about one record**: `origin` (the instance,
a resource keyhash), `record` (its local identifier), `schema`, `revision`
(strictly ordered per record), `digest` (SHA-256 of the body), `state` (`live` or
`withdrawn`), `path` (the instances it crossed, transport metadata), and the body
where live. **It carries no signature, and the node that hosts its origin vouches
for it** [author, 2026-10-27; 2026-11-16]: what the receiving node checks is that
the node delivering an envelope is the node hosting the instance the envelope
claims, which is a hosting node speaking for its own instances — as it does in any
case, since it runs their code and holds their store. Authorship within the
instance is your application data, attributed by the pairwise principal's local
label, never a network identity. **One consequence to design around: an envelope
travels one hop.** It cannot reach you forwarded, because the node delivering it
must be the origin's own, and you may emit only envelopes your instance
originated. **A live envelope carries its body**
[2026-10-27]: nothing offers a record and lets you fetch it afterwards, so a live
envelope without one is refused rather than taking the record's revision and
suppressing the complete copy behind it.

**What the node has already decided before an envelope reaches you**, per
(`origin`, `record`): a different digest at a revision already held is a
*conflict*, kept for the operator and delivered to nobody; the same revision again
is a duplicate and a no-op; a newer revision supersedes and is delivered; an older
one is discarded; and a withdrawal is a tombstone that no replayed older live copy
undoes. What you keep of a record is yours, in your own store; the node keeps
identities, revisions and digests, bounded.

**Name what you emit, and keep it until the node says it has it**
[2026-10-27]. Each emitted item carries an `item` of your own — `[A-Za-z0-9._-]`,
at most 64 bytes — and **the next outbox poll names, in `?taken=`, every item the
node has custody of or has already carried**. Until you see yours there it is
still yours: keep it in your own store and offer it again, and **an item re-offered
while the node holds it is the same item**, not a second emission. This is the only
exchange that can tell you, which is why it carries it: serving a poll is not an
acknowledgement, and an item dropped when the poll was served would be an item lost
before anyone had taken it.

**What that is worth, stated as what it is** [2026-10-27]. **Delivery is at least
once, in revision order, and you must be idempotent.** The node retries an envelope
you did not take, and an acknowledgement can be lost on the way back, so **the same
revision can arrive twice** and applying it twice must cost nothing. What the node
does promise is the ordering: **an older revision is never delivered after a newer
one you have taken** — a queued older snapshot is superseded, and one in flight
when a newer is taken is discarded rather than retried behind it — so a stale live
copy cannot follow the withdrawal that replaced it. **A record the node gave up
on** after retrying is stopped and shown to your operator with the reason; offering
the identical envelope again queues it afresh, so neither of you has to invent a
revision to retry one. **This holds whatever stopped it** [2026-10-27]: a
relationship withdrawn and a configuration that moved while a directive was being
handed to you stop work the same way, and what the node remembers of such a record
says *stopped* rather than *waiting* — so the identical envelope offered next is
not mistaken for a duplicate of something still owed to you. **A 2xx of yours is where custody ends** [2026-10-27]: until you answer one, the
node holds the envelope where a restart finds it, and after you answer it is yours
and the node forgets it. A node that keeps no such store says so on its operator's
page, and `infra-client-requirements.md` §9.2 tells it not to federate that way. **What the node remembers of a
record after you have taken it is the watermark** — revision, digest, state —
which is the replay protection, so a withdrawn record's older live copy is refused
across a restart as well as within a run. **Keep what you have applied in your own
store**: that is what makes a redelivery harmless, and a redelivery is what you get
when an acknowledgement is lost.

**Who may hand you an envelope is your operator's configuration and nothing
wider.** An envelope from an instance that is not a configured relationship is
refused at the node, and one you emit to an instance that is not one is held and
never forced through. **A relationship removed revokes the work it authorised**
[2026-10-27]: an envelope waiting to reach you from an origin that is no longer a
relationship is stopped, as is an emission addressed to one, and both are shown to
your operator with the reason. **The relation you are told is read when the
envelope is handed to you**, not when it arrived, so it is never a relation your
operator has since withdrawn. A directive binds only within its own relationship;
what a directive means, what to apply, what to report and what your members are
shown of it — including who set a policy — is your application's to decide and to
make legible.

**Two exchanges go the other way.** The first is how you keep anything [author,
2026-11-05]. `rhtn-block` and `rhtn-log` name a surface of your host's, not a
path on its filesystem: a package in the sandbox reaches its block as a binding
it imported, and you reach the same block by asking the host, so one
implementation enforces the ceiling for both of you
(`infra-client-requirements.md` §9.3). **Present `rhtn-secret` on every
request** — the secret your host started you with, the one it presents to you
(§3.1) [author, 2026-11-15]; it is what says which instance is asking, so there
is no instance to name and none you could name. Against `rhtn-block` you may list your files, and
read, write, `sync`, size or remove one under a flat name of your choosing;
against `rhtn-log` you may write a line, which your host stamps, **and nothing
else** — the log is for your operator to read and not for you to read back. A
write that would carry you past `rhtn-block-bytes` is refused with the ceiling
named, and `sync` returning is what says your bytes are on stable storage.
Your host binds this where only its own machine reaches it, which is a
deployment fact and not a thing you can verify: **the secret is the whole of
what authorises you**, as §3.1 says of the one running the other way.

**Unless your host mounted you a filesystem of your own** [author,
2026-11-15]: a package on a socket of its own that declared a block is given
one where the host can bound it, and then `rhtn-block` is a path inside your
container rather than an address — bounded by the host's filesystem at
`rhtn-block-bytes`, a write past it failing as your operating system fails
one — and the surface's operations are not there against a path. Your host
tells you which you have, and nothing else about it changes.

**The second is how a member learns that something waits for them** [author,
2026-11-23]. **You keep the count**, since the member reads in you and you know
what they have read, on whichever of their devices: nothing of read state is kept
anywhere else. Tell your host the latest for a member with `PUT
<rhtn-notices>/<principal>?count=<n>`, presenting `rhtn-secret` as above, the
member named by the principal you were given for them (§2) and the body one line
of text, at most 128 bytes, to go beside the count — or nothing. **The latest
replaces what you said before, and a count of 0 withdraws it.** Your host keeps
only that, puts it on that member's page at the node (`wire-format.md` §6.9) and
on no one else's, and tells each session the member holds there that their page
changed; their client then shows the count on your launcher, rolls it into their
subnet's, and shows your line where they allowed you to notify them (§3.4's
`notify`). A principal that is no member granted you here is refused, and so is a
line that is empty, too long or more than one line. **Your host keeps them in
memory**, so say every count again whenever it next tells you your relationships:
that is how a host that restarted learns them back. A package in the sandbox says
the same through the `rhtn/1:notices` binding (`infra-client-requirements.md`
§9.3), with no path and no secret.

### 3.4 What you may ask of a member's client

**A member's client frames your page so that it reaches you and nothing of
theirs** (`light-client-requirements.md` §8) [author, 2026-11-15]: an origin
of its own per resource and per identity that opens it, every load and
navigation inside it carried by the kernel to you and every other one answered
with nothing, storage of its own, **and what your page stored as one identity
is not there as another** [author, 2026-11-26],
and **script only where your page declares it** — a `content-security-policy`
naming `script-src`, which the frame's engine then holds you to — **and the
member has allowed it**, asked once per resource. A page that runs is given one
object, `rhtn.request(method, path, type, body)`, carrying a request to you
with a body, since a frame's engine hands the client a request's method and
path and never its body; a `GET` the page makes of its own origin is carried
as it is. **A page sets no header** [author, 2026-11-24]: the request carries
the type you gave it and nothing else of the page's choosing, so depend on no
header a page would have to send, and take what you need in the path or the
body. No bridge into the client, no reach to the device. **And no route out
but to you** [author, 2026-11-25]: a socket, a transport over datagrams, a
peer connection or a connection opened ahead of use reaches nothing from a
page, in whichever window or worker it is opened; what must stream goes
through a channel you declared, which your operator could read before
trusting you (§3). **What this is against is content that rides in your pages
without your meaning it**, a tracking pixel grown up, in an application its
operator had every reason to trust; it is not against you [author, 2026-11-25].
A package written to deceive is its operator's to judge and its community's to
vet. So a capability
of their device — a scan, a photograph, a place, a tag read, a
signature — is not yours to take from a page; **you ask for it, in one typed
ask, and their client answers** [author, 2026-10-30]. The kernel on their
side reads the ask, puts it to the person, and composes the answer; what
reaches you is submitted application data, exactly as a form would be.

**To ask, answer a request with `content-type: application/vnd.rhtn.utility+json`**
and one JSON object. Nothing else is read as an ask: a client never inspects
a body to find out whether it might be one. **Any request may be answered
so, one your own page made among them**: the question then takes that page's
place in front of the person, and the page is given nothing of it.

| Field | What it is |
|---|---|
| `utility` | one of `scan`, `capture`, `location`, `check-in`, `tag`, `sign`, `live`, `notify`, `export`, `import` (`light-client-requirements.md` §8.1 says what each asks the person for) |
| `ask` | what it is for, in your words, shown to the person whole and marked as yours; at most 280 bytes |
| `retention` | how long you keep what you get, in your words, shown the same way; at most 280 bytes. **A statement the client cannot hold you to**, and shows as such |
| `return` | a rooted path on this resource the answer is posted to; never under `/.rhtn/` |
| `token` | your own name for the ask, `[A-Za-z0-9._-]`, at most 64 bytes, echoed back so you know which was answered |
| `payload` | `sign` only, required: the exact bytes to be approved and signed, as hex, at most 64 KiB |
| `precision` | `location` only, required: the geohash length wanted, 1 to 12 |
| `media` | `scan`, `capture`, `import`: the media types you take, at most 16 |
| `channel` | `check-in`, `tag`: `nfc` or `qr`, where you mind |
| `seconds` | `live`: the duration wanted |

The whole ask is at most 16 KiB. **An ask the client could not read gets
no answer**: it is shown to the person as unreadable and nothing is posted,
so a return path that is never reached means you asked badly, not that the
person is slow. Ask once per answer; what you answer the post with may be a
page or another ask.

**A live session is the page you answer its approval with** [author,
2026-11-25]. Ask `live` with the seconds you want; where the person agrees,
what you answer the post with is framed with a real-time connection, which
your pages have at no other time (§3), and it is that page which opens the
session, through a channel you declared. It may ask its frame's engine for the
camera and the microphone as any page would, and is given them in a session
and never outside one. **When the seconds are up, or the person leaves the
page, the connection is taken away and the page is loaded again without it**,
so serve at that path what a member should see once a session is over, and
ask again for another. A member's client shows that a session is live for as
long as it is.

**The answer is one `POST` to your return path**, `multipart/form-data`,
composed by the kernel and not by any page — so its parts are these and in
this order, each once:

| Part | What it carries |
|---|---|
| `utility` | the name, as asked |
| `token` | yours, echoed |
| `at` | when the person answered, milliseconds since the epoch, by their clock |
| `outcome` | `given` or `declined` |
| `reason` | where declined: why, in words — the person said no, or their device has no such utility. **A refusal is an answer; treat it as one** and do not ask again in a loop |
| `result` | where given and there is something to carry: a file part under its media type with `filename="result"` for a scan, a capture, a file or a tag's bytes; a text part for a place or a tag's text. Absent for an approval — a signature, a live session, a standing permission, an export taken |
| `digest`, `key`, `claim` | where the utility signs (`capture`, `sign`), hex: SHA-256 of the result — of your `payload`, for a signature — the public half of the application key for you, and an Ed25519 signature |

**Verify a claim over the CBOR array** `["rhtn/utility@1", audience, utility,
token, digest, at]`: the tag as text, your resource keyhash as 32 bytes, the
utility's name, the token, the digest as 32 bytes, and `at` as an unsigned
integer — with the key the answer carried. **What it proves, and what it
does not.** The key is the device's application key *for you*: expanded for
one audience, so the same device shows another resource another key and
the two cannot be matched; **it is not the member's network identity and
cannot be tied to it**, by design (`light-client-requirements.md` §8.1). A
claim says that a device holding that key produced the result for you, for
that ask, at that time; it names no person, it is not a presence claim, and
a device restored from its phrase signs under a new key — keep the key
beside what it signed, and expect it to change. The audience is inside the
signature, so a claim shown to you was made for you.

**What you cannot ask for.** Nothing reads a sensor without the person's
act at the moment of asking; a place is given once, at the precision they
agreed to, and no history of places exists to ask after; a signature is an
application signature under the key above and never the ceremony's, and
`sign` is authorised by the device's own unlock where it has one, which is
the device vouching the holder to itself and not to you. A result is bounded
by `wire-format.md` §11's message bound of 16 MiB, carried as a sequence of
frames where it is larger than one: the client shrinks a capture to fit, so
ask for the size you need.

---

## 4. What a resource is

**Physically:** a package running on the same infra node as the network services.
For an external service, **the conforming component is the local adaptor or
gateway.** The vendor's own system sits behind it and conforms to nothing here.

**Logically:** a black box exposing a set of **roles**, accepting the infra node's
credential to access those roles.

**Three categories, all the same mechanism:**

| Category | Example | Notes |
|---|---|---|
| **Local application** | Team datastore, tracker | Uses the infra node's own storage and compute |
| **Gateway** | Homeserver bridging to another distributed system | See §11 — re-concentrates what the architecture disaggregates |
| **External service** | Commercial SaaS | Sees the inbound connection as it would a user arriving via a corporate intranet gateway. **The vendor need not join the network** |

The third case is the one a commercial vendor can act on without joining anything: a vendor
consumes subnet membership as a credential without participating. That is a far
easier adoption story than asking vendors to join, and probably deserves its own
vignette.

### 4.1 Wider reach is federation, not wider scope

**A resource is neighbourhood-scale; a resource application can be any scale.** A
**resource application** is the wider system your package is one instance of (design
§11.0.1). §7.1.1 bounds a resource to its owner's trust horizon. **That is not a ceiling
on what can be built**: a subnet-wide or cross-subnet service is **many local
instances**, each hosted by a patron, each administering its own team, with the
resource application handling instance-to-instance connection in its own
architecture. It is the same shape as
§4's gateway category at a different scale — one mechanism, not two.

**What this means for a package author.** Do not design for a single wide-scale
deployment and expect the network to express its access control; it never sees a
wide-scale audience. Design for one instance, and let the application federate.
**The federation exchanges of §3.3 are offered, not required** [author, 2026-11-26]: a
package on a socket of its own has its own network (`infra-client-requirements.md` §9.2)
and may federate in a protocol of its own, on a port of its own, with instances the node
knows nothing of.

**design §11.0.1 carries the argument**: the three properties that follow from
this, and the cost, which is that every patron running an instance becomes an
operator.

> **Assumption — resource-layer sibling of A11.** *Patrons will actually do this
> work.* A11 says ordinary users tolerate ceremony friction rather than routing
> around it; this is the same claim one layer up, about operators rather than
> participants. If patrons will not administer resources, the federation pattern
> does not happen and applications either stay local or route around the network —
> and if they route around it, the network's whole product argument (design §1) goes
> with them. **Belongs in design §20.2 when this propagates.**

## 5. Conformance: extension support is not arbitrary-program support

**Distributing a server that accepts extensions does not mean it accepts any
program.** A resource must be built or adapted to this network's requirements:
tolerate the sandbox, expose legible role definitions, accept the infra node's
credential. **There is development overhead to make a given service work here, and
it should be stated plainly rather than discovered.**

**The constraint is what makes the model work, not a concession.** A package that
cannot declare its roles gives predicates nothing to bind to (§7); a package that
cannot tolerate capability-based confinement cannot be contained (§9). Accepting
arbitrary binaries would forfeit both properties, and they are the ones the whole
design rests on.

**Four adaptation paths, with very different costs:**

| Starting point | Path | Cost |
|---|---|---|
| **New software** | Built to the package contract directly | Lowest, the contract is the target |
| **Existing local software** | Port: package format, role declaration, sandbox tolerance | Moderate. The sandbox is the part most likely to require changes, since it constrains filesystem and network access the software may assume |
| **Existing SaaS** | Adaptor brokering the gateway credential to the vendor's own auth | **Potentially very low; see below** |
| **Existing distributed system** | Homeserver or bridge (§4's gateway category) | Highest, and inherits §11's operator asymmetry |

**The SaaS case is much cheaper per vendor than a bespoke integration, and this
matters for adoption.**
The shape is identical to enterprise single sign-on: an identity provider asserts
a user with attributes the service reads as roles or groups, there being no claim
vocabulary every service shares. **The vendor
needs only the standard protocols it already supports.** The infra node is simply
an unusual IdP, and role assignment (§7) maps onto group claims the vendor already
understands.

**Someone must write the identity-provider plugin for the infra server, and that is
largely a one-time cost rather than a per-vendor one.** One conforming IdP package
covers the standard federation surface for any SaaS supporting SAML or OIDC.

**It does not reduce per-vendor work to zero.** Vendors differ in claim mappings,
tenant configuration, provisioning expectations (SCIM or otherwise), proprietary
policy hooks, and occasionally commercial restrictions on which identity providers
they will federate with. **Standard federation support turns much of an integration
project into configuration** where a vendor supports it well. It does not make one adaptor work unchanged
everywhere.

The burden still falls mostly off the vendor, which is what makes the commercially
legible case (§4) the cheapest of the three to reach.

### 5.1 What cannot be ported: software that must own the user's device

The hard limit is **not** server-side. A service needing raw hardware, kernel
modules or unrestricted host access simply is not a candidate for hosting inside
the infra node, and that is an ordinary packaging constraint.

**The unportable class is software requiring privileged access on the *user's*
device.** The exemplar is **an online game with a kernel-level anti-cheat
component.** The network can broker identity; it cannot broker *"install a rootkit
on your machine."* That request sits entirely outside what this network mediates,
and no adaptor bridges it.

**The incompatibility is philosophical before it is technical**, which is why no
amount of engineering closes it. Anti-cheat exists because **the game does not
trust the player** and needs adversarial inspection of their machine to function.
This network's whole premise is that trust flows from real relationships between
people who have met. A system whose security model requires treating the user as
the adversary is **running the design's central assumption in reverse**, and would
not become compatible even if the sandbox permitted it.

Same category, for scoping expectations: DRM requiring hardware attestation,
anything depending on remote attestation of the client platform, software requiring
exclusive control of a secure element.

### 5.2 The middle band: systems that resist brokered login

Between the SSO case and §5.1's rootkit case, both above, sits a
band of systems whose **session-creation** resists brokering. These are not
philosophical incompatibilities; they are concrete mechanisms that assume a direct
vendor-to-user relationship.

**First, a distinction §5's "broker" category blurs — auth path versus data
path:**

| | **Broker (auth path only)** | **Proxy (data path)** |
|---|---|---|
| What the gateway does | Authenticates, then hands off | Carries all traffic |
| Vendor sees | The user's own connection | **The infra node** |
| Privacy from the vendor | Low, the vendor sees the user directly | High — user IPs hidden |
| §11 exposure | Low | **High, the node becomes a content chokepoint** |

**Default to brokering.** Proxying hides users from the vendor, which some
operators will want, but it makes the infra node a data chokepoint — precisely what design §14.2
works to prevent for payload, and it breaks the systems below.

**What resists brokering specifically:**

- **Vendor-issued client credentials.** MTLS where the service is its own CA,
  device-bound tokens, per-client API keys. **The gateway has nothing to present**,
  because the secret was issued to the user by the vendor and the gateway is not in
  that relationship.
- **RP-bound credentials** — WebAuthn and passkeys are scoped to a **relying-party
  ID**, with the client-data origin authenticated and checked separately. A gateway
  that transparently preserves the vendor's origin does not inherently break this;
  **one that substitutes its own RP ID or origin does**, which is the entire point
  of the binding. In practice a broker that terminates the vendor's origin cannot
  proxy the ceremony.
- **Client-fingerprint or IP-bound anti-fraud.** Under proxying, every user of a
  subnet arrives from one address and looks like one machine, which reads as
  exactly the pattern such systems exist to flag. **Brokering avoids this; proxying
  makes it worse the more successful the subnet is.**
- **Proprietary or undocumented auth.** Not impossible, just bespoke per vendor,
  which forfeits §5's one-plugin-serves-everyone economics.
- **Stateful sessions with server affinity**, where a session cannot be resumed
  through a different path.

**The useful test is narrower than §5.1's.** That one asks *does this require
adversarial access to the user's machine?* This one asks: **does session creation
assume a credential or property the gateway does not and cannot hold?** If yes, the
service is reachable only by the user connecting directly, which the network can
still help with, by carrying identity and discovery while staying out of the
session itself.

*(design §7.8 does define optional client-integrity attestation, but deliberately as
**evidence a party may weigh**, never as a gate. A resource could ask for it and
weigh its absence; it cannot compel it, and that is the same distinction design §1.1 draws
everywhere else.)*

**Two conformance levels worth distinguishing**, because they have different trust
properties:

- **Hosted package.** Runs inside the infra node's sandbox, uses its storage and
  compute. Fully contained by §9.
- **Broker.** A thin adaptor that authenticates a principal and hands off to an
  external service. **The sandbox constrains the broker, not the service behind
  it**, so §11's asymmetry applies: the user's data goes somewhere the infra node
  does not control and cannot vouch for.

---

## 6. Registration versus the catalog page

| | `CatalogEntry` (design §11.5) | Catalog page |
|---|---|---|
| **What** | Network-layer registration | Session-time view |
| **Signed** | Yes, by the owner | No — served over an authenticated session |
| **Propagates** | **Not at all** — held by the hosting node and returned on request (design §11.5) | Not at all |
| **Uniform** | Yes, same for everyone | **No — personalised, names the viewer's roles** |
| **Purpose** | Makes a resource addressable: reachable point-to-point, or able to call out to a node | Discovery, and the front door for locally-hosted interaction |
| **Required** | **No** | For any resource a user interacts with |

**A locally-hosted application may need no `CatalogEntry` at all.** You reach it
by asking your infra node. A gateway, or a resource that initiates contact with
nodes, needs the signed registration because something must route to it.
**Publishing an entry is a deployment decision, not a property of being a
resource.**

**Consequence:** `discover_scope` is a filtering rule the node applies when
answering, and is **no part of the entry**. An owner may *request* one when it
registers (`wire-format.md` §6.2), and the host may narrow or ignore it; nothing
carries it to an asker, because receiving an entry is what qualifying looks like.
**Nothing propagates** — the node returns what an asker may see and omits the rest
(design §11.5), so there is no second path needing the scope on the wire.

---

## 7. Roles, and what the accessing user sees

**The infra node determines which connected nodes hold which roles**, from its
pluggable local trust algorithm plus per-resource configuration.

**Roles are declared by the package manifest.** The package says what roles exist;
the operator binds predicates to them; the client evaluates. So a package cannot
invent a role after installation, and an operator cannot grant a role the package
does not understand. It also gives the UI something concrete: a role list with
bound/unbound state, so *"you installed this and have not decided who may use it"*
is visible rather than a silent default.

### 7.1 Predicates, not membership lists

Group taxonomies are **per-resource, local data, not network objects**. No shared
record type is needed.

Assignment is by **predicate over data the infra node already holds.** Topology
and archive within its horizon. The predicate language therefore needs no new
state; it is a query language over existing data, and that bounds what it can
express, which for a security-critical component is a feature.

Affordances the UI should offer:

- All my direct clients
- All my clients and grand-clients
- Every node at [relative tier] with [trust above threshold]
- Every node in my trust horizon that joined before [date]
- **Named individual nodes.** See §7.1.2

**Access changes without anyone acting.** A node joining the subtree gains access;
one departing loses it; one crossing a tenure boundary gains it silently. Under a
*relative* rank predicate a membership change also moves the line for everyone else
(§7.2.1), which is the one case where a join changes somebody other than the joiner. **This is
correct.** Access follows the org chart, and it extends design §11.2's departure
warning to a wider surface. None of it produces an event anyone sees.

**design §11.2 states the general rule**, including what happens to in-flight state
when an owner moves. It is a protocol fact and belongs there; this section describes
what an implementation does with it.

#### 7.1.1 Membership is the outer gate

**Above the patron level, admission is a decision separate from membership.** The
node may present a principal whose adoption is valid and whose membership is
current, and still refuse it because the host has not acknowledged that node's
subtree (design §11.2.1). **A resource never sees this**: it receives a principal
and roles, or it receives nothing. The distinction matters only for understanding
why a structurally valid member may be absent.


**Current membership in the resource owner's trust horizon is a precondition for all
resource access.** It is not one predicate among others; it is the gate every
other predicate sits behind. **No grant of any kind reaches outside it.**

Consequences, all simplifications:

- **Departure revokes everything the node controls, uniformly.** For a hosted
  package the node terminates the session, so access ends at once. For a brokered
  external service, membership gates *establishment* only, an existing session
  continues on that service's terms, which is what choosing that service means
  (design §11.2).
- **No stale-grant accumulation.** Individual grants are not exceptions to
  positional access: a departed node cannot hold named roles while its predicate
  access lapses, which would be backwards from what either party expects.
  Membership as the outer gate removes the case entirely.
- **It is enforceable rather than advisory.** The infra node evaluates membership
  from topology it already holds, before consulting any predicate or grant.
- **It bounds the resource layer to neighbourhood scale.** A resource serves at
  most its owner's two-edge neighbourhood — 221 nodes at f = 10 (design §15.1). This is consistent with design §11.4's
  scope vocabulary topping out at `dunbar`, and it means **resources are
  neighbourhood-scale by construction**, not subnet-scale or network-scale.

**Resource access eligibility is one of the horizon's jobs**, and design §15.1's
table carries it as one. That table is also the argument against tuning *h* for
this reason alone: it is the most over-loaded parameter in the design, and a
change made here moves seven other things.

#### 7.1.2 Individual assignment within the org

**Roles must also be assignable to named individual nodes.** Inside the
membership gate, never outside it. Predicates cover the general case; individuals
cover the contractor who fits no group, the one person needing write access, the
exception that would otherwise force a predicate to be contorted around a single
node.

Because membership bounds them, individual grants raise only ordinary permission
hygiene: a node still in the org may hold a role it no longer needs. Worth showing
grants separately from predicates with the date each was made, so an operator can
review them, but this is ordinary permission hygiene rather than a structural hole, and expiry should
stay optional since some named grants are permanent by intent.

**External consumers are a different direction and unaffected.** A SaaS vendor
accepting a credential (§4, §13) is not *accessing a resource*; it is consuming an
assertion made about an org member by that member's own infra node. The vendor
need not be in the org, or in the network at all.

### 7.2 Trust thresholds as rank, not raw score

**Tuning a metric's parameters and having access follow is the feature**, not a
hazard: you re-tuned because you wanted that effect.

**Switching metric *families* is different.** design §16.1 makes the algorithm pluggable,
and a threshold of 0.6 under a decay metric has no defined counterpart under a flow
metric. The predicate evaluates without error against a number that now means
something else, and the operator's intent was "be more Sybil-resistant", not
"change who may use the datastore".

**Fix: express thresholds as ranks or percentiles.** *"Top 20% of my Dunbar org"*,
*"above the median of my direct clients"*. Every metric produces an ordering, so
rank-based predicates survive a metric change intact where raw scores do not. No
friction, no confirmation dialog, and it matches what operators actually mean,
since they are rarely thinking *0.6* and usually thinking *the people I trust most*.

#### 7.2.1 Predicate classes, and what each one depends on

**A predicate is a macro, not the mechanism.** What authorises a request is a
materialised table — one row per resource per member of the trust horizon, consulted as a
lookup (design §11.4). The predicate is how an operator writes that table quickly; it
expands at configuration time into assignments the operator can see and adjust. The
classes below differ in **what an assignment depends on besides the member**, which
is the whole of their security difference.

- **Structural** — *all my direct clients*, *clients and grand-clients*, *every node
  at a given relative tier*. Depends on the member's position relative to you.
  Nobody else's arrival or departure changes the answer for a given member.
- **Tenure** — *joined before [date]*. Depends on the member's own history. Same
  property: population-independent.
- **Named** — *these individuals* (§7.1.2). Depends on nothing but your choice, and
  is the form every other class is sugar for.
- **Absolute rank** — *my ten most trusted*. Depends on the member and on the nine
  above them. A node added below the line cannot change who is above it; a node
  added above can displace someone, which is the predicate working.
- **Relative rank** — *top 20%*, *above the median*, any quantile. **Depends on the
  size of the population.** This is the one class whose result a third party can move
  without out-ranking anybody.

**Why relative rank is different.** The cutoff is a fraction of a count, so anyone
who can enlarge the population *below* the line raises everyone above it. An org of
100 with the line at the top 20 admits its 25th member once 25 further members exist
beneath them, and the trust metric is not wrong at any point: it rates the added
members as worthless, which is exactly why they land at the bottom and lengthen the
queue. **The predicate never asked how trusted anyone was; it asked where they stood
in a line.** So a relative predicate's soundness rests on the acknowledgement policy
that decides who enters the horizon (design §11.2.1) rather than on the trust metric,
and those two settings are one decision rather than two.

**A relative predicate also has to be re-scored across the table, not per member.**
design §11.4 re-evaluates when a node enters or leaves the horizon; for the classes
above that means scoring the entrant and dropping the leaver's rows, but a quantile
moves for *everyone* when the count changes. An implementation that scores only the
changed member leaves rows that no longer follow the predicate: stale in both
directions, granting where the line has risen and withholding where it has fallen.

**What contains this is the size and character of the org, not a rule.** The table
is bounded and small (§3's vocabulary), and its members are people the operator has
at least passing acquaintance with; that is what the horizon is sized for. Moving a
quantile enough to matter means unfamiliar names appearing in a list the operator
reads while binding the role. **Statistical manoeuvring is a weak attack against a
population you recognise individually**, which is the reason the predicate language
is allowed to stay this simple.

### 7.3 Shrink-wrapping is a security requirement

**Because §4.1 makes every patron an operator, the administration must be
close to automatic** or the assumption above fails. Strong defaults, comprehensible
templates, *"let my org access this app in the typical way"* as a single click.

**But a permission default is a security decision**, and defaults are where most
real-world permission failures live. Three constraints follow:

- **Templates ship with the package**, because the package author knows what
  "typical" means for their application. Nobody else can write a sensible default
  for a service they did not build.
- **The package author's incentive runs toward breadth.** Their application works
  better with more users and fewer refusals, so an unexamined shipped default will
  tend to be more permissive than an operator would choose. This compounds §8's
  supply-chain problem: shrink-wrapping means **trusting the package author's
  judgment about access**, not merely their code.
- **Templates must therefore be expressed in the predicate language** (§7.1), not
  as opaque configuration. Then they are inspectable, editable, and diffable — an
  operator can see that *"typical"* means `dunbar` rather than discovering it
  later, and the client can render what a one-click choice actually grants **before
  the click, in the same vocabulary the operator uses elsewhere.**

The goal is one click for the common case with the grant legible in that same
click, not one click that hides the grant.

### 7.4 What the accessing user sees

**The roles they hold, not the predicates that granted them.**

The predicate is the operator's business and may encode judgments they would rather
not publish. But a user who cannot distinguish *denied by policy* from *broken*
will report bugs that are not bugs, and will have no idea that departing a patron
cost them access.

**Role names are visible strings and they leak.** A role called
`clinical-records-write` says something about the service and about whoever else
holds it. This is P15's shape one level down, the resource set fingerprints the
owner, the role set fingerprints the *user within it*. Not a reason to withhold
roles; a reason for operators to choose names knowing they are public to those who
can see the resource.

**Its icon is a file your package delivers at installation, and your host
shows it from then on** [author, 2026-11-23, 2026-11-25]: *"The resource can
deliver an icon image to the node during installation in the same way a
desktop application creates it's desktop or start menu icon. The image becomes
a host system resource and doesn't require execution of the application to be
displayed."* A member's client badges the launcher it shows for a resource
with that image (`light-client-requirements.md` §8), and a resource that
delivered none is shown by its mark. Where it goes in your package is §8's.
**`GET /favicon.ico` is your host's to answer and never reaches you**
(`infra-client-requirements.md` §9.4): it is asked for a person who has
opened nothing of yours, and nothing of yours runs to answer it.

---

## 8. Packaging

Distributed as a container and/or VM image, so it must be set up at the OS level to
load additional packages.

**This puts software supply chain on the security-critical path for the first
time.** Signing, provenance, update channel and capability declaration are all now
questions this project has, and they are questions about *distribution* rather than
protocol.

**It also creates a trust relationship the trust model does not represent:** a
subnet's members trust their patron's judgment about which packages to run. Nothing
in design §16 expresses that, and it is not obviously reducible to the existing
metric.

**Declare what you need in the manifest.** Storage, compute, hardware capabilities, a
persistent address, anything a requesting client must supply. **A node that cannot meet
those requirements cannot host you, and remains conforming**, so does a user device
that cannot use you. That is ordinary capacity rather than a defect on either side.
Declaring it here makes the mismatch visible before installation instead of at first
request, which is packaging hygiene rather than something the protocol enforces. The
operator's side of the same fact is `infra-client-requirements.md` §9.

**A package on a socket of its own runs under a share of its host's machine** [author,
2026-11-28]: half the machine's memory, half its processors and 1024 processes
(`infra-client-requirements.md` §9.3). What that comes to depends on the machine your
operator chose and is no figure a manifest declares; past the memory you are stopped and
started again.

**Carry your icon in your image, at `/rhtn/icon.png`, `/rhtn/icon.jpg` or
`/rhtn/icon.webp`** [author, 2026-11-25]. Your host reads the first of the
three it finds out of the image at installation, without starting you, and
keeps it (`infra-client-requirements.md` §9.4). The file's name says its type
and nothing is sniffed; it is a plain file of 1 byte to 64 KiB, a profile
image's formats and bound (`wire-format.md` §7.11), and one that is not is
no icon. It is replaced when you are installed again and is not a line of
your manifest. A package a host runs from a directory puts the file beside
its manifest instead, named as the manifest is with that extension.

**What the manifest says of its host** [author, 2026-10-30], beside the roles and
the bindings it imports: **`host`**, the surface versions you tolerate
(`infra-client-requirements.md` §9.3; `rhtn/host@1` today), absent only in a
package written before the surface had a version; **`[budget]`**, what you ask to be
bounded at — `block_bytes`, `log_bytes`, `jobs`, `requests_per_minute`,
`job_seconds_per_day` — each absent where you do not use the binding, each your own
claim that the host enforces and names when exceeded (a request past
`requests_per_minute` your host answers for you, as an HTTP 429 with a
`retry-after`, and your member reads it as yours [author, 2026-11-15]); and **`fetch`**, the
destinations you may reach outward, each `https://host` or `https://host:port`
exactly and nothing with a path, a wildcard or the node's own machine in it —
delivered with the package so the operator reads it at installation, and replaced
whole by an update, since an allow-list a package could grow at run time is no
list; and **where your pages stream** (§3): **`media_port`**, the one UDP port
you hold on your host's machine for a live session, 1024 or above [author,
2026-11-24], refused at installation where your host or another package it
hosts already holds that port; **`media_endpoints`**, the endpoints elsewhere,
each `host:port` with the host a name or a public address, at most 16; and
**`media_members`**, set where your pages stream between your members' own
devices [author, 2026-11-25]. The last two are your statements to your
operator, checked for their shape and for nothing else. A host that offers none of your versions, or cannot keep a block, refuses you
at installation with the reason; one that can tells your instance where its block
and its log are on the relationships exchange (§3.3) — a filesystem of your own
where the host can bound one, its surface otherwise [author, 2026-11-15].

**What your block is protected by at rest is your host's, and no more**
[author, 2026-11-22]. Whoever holds an image of the machine, a snapshot or
a backup reads what the node reads, so data that must not be readable from
one is yours to keep sealed where the node cannot open it — unless your
operator sealed your storage when they installed you
(`infra-client-requirements.md` §9.4), which keeps it from an image and
leaves you unavailable after a restart of the machine until they return.

---

## 9. Sandboxing

**A plugin inside the infra client is inside the trust boundary.** The design works
hard to ensure a patron sees metadata and not content (design §14.2); run outside
a sandbox, a hostile or compromised extension would see everything the node sees.

The current threat model assumes the **operator's conduct** is the risk. It has no
model for **code the operator installed**, which is a different and probably larger
surface.

**This is a second, independent argument for a WASM target.** The first was
portability. This one is that the component model is **capability-based.** A
plugin receives exactly the host bindings it is granted and nothing else, which is
the shape needed for untrusted extensions running beside privileged state. This
argument survives the correction to the storage claim that undermined the first
one.

---

## 10. The node is an identity provider

**A resource trusting the node's assertion means a compromised node can mint any
principal with any role.**

This is the same trust a corporate gateway holds, and it is expected. But it is a
**new** concentration and it should be named: previously a compromised patron could
eclipse and observe (design §18.4). It can now also **impersonate its subordinates to
every resource they use.**

The design states carefully that a patron cannot forge its subordinates'
transactions. This is a place where it can effectively forge their **access**.

---

## 11. Gateways

A homeserver relaying to another network **sees that traffic**. Its operator is
socially trusted, a neighbour, a subnet member, but **socially trusted is not
accountable**, and they become the obvious target for anyone wanting that subnet's
external activity.

**design §11's permission model runs the wrong direction for this.** It is entirely about
the *owner* controlling who may access. Nothing helps a *user* evaluate an operator
they are about to route external traffic through. For team tools that asymmetry is
fine. **For gateways the user takes the larger risk and has the least support.**

---

## 12. Ownership and hosting are separable

A light client cannot host a service. It is not reachable. Its resource therefore
runs on its **serving infra node**, whose operator can decline to host it and sees
its traffic regardless.

design §11.2 states where they execute, a light-client owner's resource runs on
its serving infra node, and treats that as a **deployment fact separable from
ownership**. What follows from it is that a move changing the serving node forces
the resource to migrate.

---

## 13. External consumers

**Deliberately out of scope**, on design §1.1 grounds: the network has no shared state
with an external consumer, so it cannot define what a credential means to them. A
marketplace deciding what *"member in good standing"* is worth is doing **policy**,
and policy is theirs. Building a credential schema into the protocol would be the
same overreach as mandating a trust metric.

**Nothing new is needed.** A credential granter is a resource that reads its
owner's state — via the gateway, per §1, and emits something signed. The external
consumer's root-of-trust decision (*which resource keys do I accept?*) stays where
it belongs.

**Out of scope for the network.** An external consumer is not in the graph and
cannot compute a flow metric, so it needs its own root-of-trust decision, which
issuers do I recognise? That sits **between the patron and the resource**, and is
the responsibility of whoever writes the IdP plugin (§5), not of this protocol.
Consistent with per-observer trust rather than a violation of it.

---
