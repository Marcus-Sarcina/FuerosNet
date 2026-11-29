# Infrastructure client — requirements

**What an infra node operator's software must do.** Companion to
`network-design.md`, which is authoritative on protocol; this document is
authoritative on operator-side behaviour. Resource conformance is in
`resource-requirements.md`.

**It is not the whole of what an operator runs.** An operator is an ordinary
participant who also runs infrastructure, so their presence ceremonies, catalog
browsing and resource requests happen in a participant client and are governed by
`light-client-requirements.md` (design Appendix A). This document covers the server side
only.

**Your node runs unattended.** Design Appendix A.3 (*What a client does without asking*) is
the rule: serve, queue, acknowledge, replicate and issue credentials from standing
policy, hold an adoption awaiting your operator's countersignature with the rest of
what is queued for their client until it next attaches, so that it signs it then
(design Appendix A.3), and interrupt your operator only for a live two-person act or
for configuring their own node.

**The infra node is the front door.** It serves sessions, holds queues, issues
currency, hosts resources, and decides who may use them. It is the one component
holding both topology and trust state, which is why role assignment belongs to it
and to nothing else.

**This document states no protocol rules of its own.** It cites design sections rather
than restating them.

**On the force of these requirements**: commitments, not enforceable rules —
`network-design.md` Appendix A.2 states why, once, for all three requirements
documents. Where a requirement leaves a visible artifact, that is noted in place.

---

## 1. Serving

- **An instance serves one subnet** [author, 2026-10-15]. Its position is in
  one (`wire-format.md` §2.3 field 4), and so is everything it serves, holds
  and forwards for its subordinates; an operator who serves two subnets runs
  two instances (design §3.3). Nothing here is partitioned by subnet because
  nothing here spans two.

- **Accept attachment from any node whose nearest infrastructure ancestor is this
  node**, and from siblings' clients in failover (design §14.1.2).
- **Hold the key material of everyone you may admit, and hold it from the
  records** [2026-11-12]. A client binds at the handshake by a key you have
  pinned (`wire-format.md` §8.2, §4.1: full `KeyMaterial` on first contact,
  pinned thereafter), so an identity you have not pinned cannot attach
  whatever its position. Your operator and the peers you were started with
  are pinned at start; **every identity a record you hold introduces is
  pinned when the record arrives and again when you start**, from the
  records you kept — a member invited to serve from you (`light-client-
  requirements.md` §2) is admitted on the strength of the adoption that made
  them a member, and nothing else is handed to you for it.
- **Determine the attachment mode from local topology.** A client is in failover
  unless this node is the nearest infrastructure node on its patron chain
  [author, 2026-11-17], and report it: a sibling's client is not in this node's
  subtree, and one failed over to the node above is beneath another
  infrastructure node in it. The client may hold stale topology and not know
  which state it is in.
- **A client must be able to authenticate every failover peer before it needs one.** Include each sibling's full `KeyMaterial` in the list unless this node itself already supplied that sibling's key material to this client in an earlier `AttachAck` or `SiblingUpdate` — the only omission the wire permits (`wire-format.md` §8.2); omitting it from a client that lacks it is what makes first failover fail
  (`wire-format.md` §8). A client that has never contacted a sibling cannot
  authenticate it otherwise, the handshake presents the classical component while
  the keyhash commits to the pair.
- **Push the sibling list at attach.** A client cannot discover failover targets
  after its serving node is already dark (design §14.1.2).
- **Keep the state that serving needs and no history of the requests that
  produced it, whatever the request class** [author, 2026-09-18]. A resolution says whom a client
  wants to reach, a single-subject key request that a message is coming, a filtered
  catalog query what kind of service it seeks, a currency fallback whom it is
  evaluating, a publication that it is making itself reachable. Each
  is priced alone in design §19, and one node answers all of them, so histories
  of them would join into an interest graph no single class yields (design
  §19.8, C23). §2, §4.5, §6 and §6.1 say what this means for the queue,
  resolution, node keys and doorbells; the rule is the same for a class this
  document does not name.
- **Process liveness updates and discard them.** Store the resulting reachability
  state, not the update history (design §15). **The protocol cannot prevent an
  operator logging what it says to discard; not doing so is the requirement.**

## 2. Queue

- **Hold ciphertext for offline clients** (design §14.1.4, design §14.1.6).
- **Queue an undelivered message indefinitely, bounded by a per-subordinate
  storage cap** (design §14.1.6). No time limit: a message survives an absence
  of any length. **Keep a delivered one thirty days from its first delivery**
  [author, 2026-11-19], your own to change, so that every device of the
  identity collects it and not only the first to connect.
  **The cap is the disk you lend, not the bytes you hold** [author,
  2026-11-06]: count each queued message as the blocks it occupies, because
  that is what it costs you and what an operator sizing a machine from your
  caps is counting on. A cap read against content over-lends by the ratio of
  your block size to your messages' size, which for small messages is most of
  a factor of two.
- **Do not replicate queue state to siblings.** Failover covers sessions, not
  mailboxes, a client attached to a sibling collects from its own serving node when
  that node returns.
- **At the cap, remove the oldest message already delivered; when everything
  held is undelivered, refuse the newest and tell the sender** (design §14.1.6)
  [author, 2026-11-19]. Never drop an undelivered message: it destroys one the
  sender believes was accepted, and it lets anyone who can reach the queue
  flush what is already in it. **Count the incoming message in blocks too**,
  as the held ones are counted.
- **Remove a message when its time or the cap says so, immediately, leaving
  nothing recoverable**, and your half of its seal with it. No journal, no
  tombstone, no crash-recovery copy that outlives the delete. Durable storage for your
  own crash recovery is your backup problem and must not extend a message's life.
  **This bounds what your node retains, not what your hosting provider can**
  (design §14.1.6, design §18.1) [2026-09-03]: a provider snapshotting below your guest
  keeps what you deleted, and your deletion is hygiene against that party — the
  real bound against everyone above the hypervisor.
- **Hold the minimum while a message waits**: ciphertext, recipient keyhash, the
  node key it was sealed to, its position, arrival time and first delivery.
  Nothing further, and nothing per device: a device says what it holds when it
  attaches (`wire-format.md` §8.2), and you hand it what is newer.
- **Stop serving a binding you have verified superseded** (design §12.6.5)
  [2026-09-03]: authenticated supersession evidence — a verified reissue chain,
  a validated rotation — ends the old credential's service. Terminate its
  sessions and deliver nothing further to it, its queue included. Fail-open is
  for staleness you cannot resolve, never for knowledge you hold.
- **Do not log queue events**, and **state what your deployment actually does** —
  §1's process-and-discard obligation extends here, the protocol cannot reach it, and
  a deployment cannot state its data practices otherwise.
- **The cap's value is yours.** design §21.1.1 classifies it as freely tunable per
  node; nothing coordinates it.

## 3. Currency

- **Issue currency attestations for subordinates**, and accept the sibling,
  grandpatron and down-line issuance paths when the patron is unavailable (design
  §12.6.5.1).
- **Issue fresh, never extend stale.**
- **Issue only for the key you currently record.** A rotation adoption you
  have received overwrites your record of that subject (design §9.0.2), and
  after it you have nothing to issue for the old key and MUST NOT.
  **Nobody can check this for you, and this is a commitment rather than an
  enforceable rule** (design §1.1): an attestation names a subject, a key and
  an epoch, and carries nothing that distinguishes one issued before a
  rotation from one issued after. A party that could tell already holds the
  adoption, and is therefore relying on its own record rather than on your
  attestation. Both halves of design §12.6.5's supersession rule are of this
  kind — yours when issuing, the relying party's when serving (§2's *"stop
  serving a binding you have verified superseded"*).

## 4. Resolution

You are the party that answers resolution queries. This is the network's primary
operation (design §12.6.1, `wire-format.md` §7.7).

### 4.1 What you must hold

**Your attached light clients, by path.** Every light client beneath you attaches
to you, not only your direct subordinates, since design §14.1.2 has a client walk up past
light-client patrons to the nearest infrastructure. **You resolve their paths
yourself**; nothing routes through an intermediate light-client patron.

**A child table for your infra children: index → keyhash, endpoints.** These are the
only parties you refer to. Bounded at f, and holding only this keeps per-node state
constant regardless of network size — the aggregation argument design §12.6.1 rests on.

**The shape of your downline, by position** (design §15.2.2;
`wire-format.md` §10.2.5) [author, 2026-11-23]: which positions beneath you
are filled and which of them run a node, built from the topology you store and
the memos that pass through you, and kept across a restart. It holds no
identity. This one grows with your subtree where the two above do not, and it
is positions and not people, which is what design §12.6.1 turns on. **And feed
the tables above you** (`wire-format.md` §10.2): say of yourself that you run,
by memo, when your session upstream comes up, and send the memo each light
member you serve is owed when a slot of theirs changes.

**An anchor table, which your operator supplies at launch** [author, 2026-11-15]
and gossip adds to. The entries you are handed at launch are the other subnets'
your operator holds out of band; the rest arrive gossiped and **their signatures
cannot be checked on receipt** — an entry carries the anchor's keyhash, not its
key (`wire-format.md` §7.2). **State plainly which model you implement**: entries
verified on acceptance, possible only where the key is already pinned, or an
unverified cache checked at contact, and take what your operator hands you under
the same model. Treating gossip as verified gives you a partition vulnerability
with no symptom.

### 4.2 How to answer

- **Answer authoritatively** when the path terminates at a client you serve:
  return `ServingInfra` with the residual path suffix.
- **Refer** when it does not: the next hop's keyhash, its endpoints, and its
  `KeyMaterial` where the requester may lack it.
- **Keep nothing for a node that has left your subtree**, and do not redirect on its
  behalf. A resolution against a position it no longer occupies is a failure
  (design §12.3 Case 2); the requester re-resolves from a higher ancestor or is
  re-introduced. **Retaining a pointer to where a departed subordinate went would
  make departure fail to sever**, which is what withdrawing forwarding was for
  (design §4).
- **Report failure only when you can neither answer nor refer.** A referral and a
  failure are different replies; conflating them leaves a requester with nowhere
  to go.

**Referring past several indices is optional, and needs state above the floor.**
§4.1's child table supports one-index referrals only. A node that chooses to cache
deeper can refer further and save the requester round trips — **that is an
optimisation, not a requirement**, and it does not weaken the constant-state
guarantee, which is a floor rather than a ceiling.

### 4.3 Maintenance

- **Remove a child on departure or disavowal.** A stale entry refers requesters to
  a node that will not answer for that path.
- **Hold what awaits a prerequisite under a bound, and let the reconstructible go
  first** (`wire-format.md` §10). A reissue, an endpoint record or a delegation
  returns through gossip or a later locator distribution; a disavowal or departure
  held for the adoption it precedes does not, and outlasts them at the ceiling.
  Among the latter the oldest goes first.
- **Replace an endpoint set when you receive an endpoint record with a strictly
  greater `seqno`** for a node you hold (`wire-format.md` §7.6, ordered as
  `wire-format.md` §2.3 orders every series).
- **Keep the topology store across a restart; it is your seen-set.** Forwarding is
  *forward if and only if you stored it* (`wire-format.md` §10.1), so duplicate
  suppression is a property of the store rather than of a separate cache. A node
  that forgets what it held replays a forwarding wave into every cycle in its
  horizon, which is correct behaviour and a cost your neighbours pay for you.
- **Keep, for each relationship in your horizon, the record in force and
  nothing behind it** [author, 2026-11-25]. Out to the two-hop boundary your
  store is drawn at (`wire-format.md` §10.1.1), and whoever signed it: the
  adoption that placed a member under a patron, the most recent alone; and
  once a departure or a disavowal has ended it, that record in the
  adoption's place. A key rotation is an adoption (design §9.0) and is kept
  as one, standing too for the key it superseded. **A series reissue
  (`wire-format.md` §4.6) is not kept**: the series a relationship stands in
  is your table's to say. **A relationship is one member under one patron,
  which is one subnet**, so what ends in one touches nothing you keep of
  another. A later record takes an earlier one's place on disk as in memory,
  so what you hold is the current state of every identity in your horizon at
  the smallest archive that proves it, and never the sequence that led
  there: topology persists as the updated topology [author, 2026-09-21].
- **Keep an ending for as long as either party to it is in your horizon, and
  drop what you keep of a relationship when neither is** [author,
  2026-11-25]. No clock ends it. A departure or a disavowal is a deliberate
  act of consequence: forgetting a disavowal costs more than holding it, and
  such acts are slow to accumulate.
- **Keep the most recent peering between two identities, either of whom is
  in your horizon** [author, 2026-11-25]. Whoever signed it and across a
  restart, as you keep an adoption in force: a later peering of the same two
  takes the earlier one's place, and it goes when neither of them is in your
  horizon any longer. It is what you say an identity's peers are from, and
  where they were when they peered (design §12.7.5).
- **Those records are proof of where an identity stands, and your table is
  still the reference** [author, 2026-11-25]. Do not fold them, and do not
  rebuild a table you have lost from them. One of them is what you answer an
  attach with where the member was placed by a patron that runs no node
  (`wire-format.md` §8.2).
- **Evaluate a transaction you are no party to, and keep what the evaluation
  came to rather than the act** [author, 2026-09-23]. That you stored it,
  its effect on the topology, the counterparties it adds to what you can
  reach, and what it moves in your own representation of their trust: those
  you keep. The transaction you do not, past the record in force. Where a
  key is later rotated, what connects to the new key is those accumulated
  representations and not a history of the acts behind them.
- **A copy of a transaction sits in the archive of every node party to it,
  and none is authoritative over the others** [author, 2026-09-23]. So file
  what you co-signed in your own archive, and read your own position from
  there; and where you need an act you were no party to and did not keep,
  fetch it from one of them (`wire-format.md` §7.9) rather than expecting a
  neighbour to have kept it for you.
- **Replay your current state and your own acts, and nothing else**
  [author, 2026-09-23]. `wire-format.md` §10.1.3 makes reconciliation a
  replay of the same frames; what you have to replay is the current-state
  objects you hold — endpoint records, delegations, acknowledgements — and
  the transactions you signed. A record of other parties that you keep is
  kept and not replayed, and a party that attaches after a flood has passed
  is not handed it again from here.
- **Keep the derived view too, and keep it beside the store** (design §15.1.1).
  Your table, your routing slots and your own position are derived state, and
  the derived copy is the state: what was folded into it is not kept to be
  folded again. Store it with a watermark that says which records it accounts
  for.
- **Discard a derived view that cannot account for your store, and repair.**
  Never a view kept because it is probably close: one that fails the
  watermark is discarded whole and begun again, and your neighbours' replay
  of the same frames (`wire-format.md` §10.1.3) fills it, never your records
  in force, which are proof and not the fold's input (above). Write it after
  the store it claims to account for, so it is never the newer of the two.

### 4.4 How you learn an infra child's endpoints

**An infra node publishes a signed endpoint record** (`wire-format.md` §7.6), carried
in the topology class, so its address reaches its patron and the rest of its horizon.
A light client's endpoints arrive when it attaches (§1); an infra child does not
attach to you — it serves itself, so without this record nothing delivered its
address, and **without that you cannot refer**.

**An instance cannot mint its own.** The signature on an endpoint record is its
operator's, not its delegation's (`wire-format.md` §7.6), and the anchor entry is
the same (`wire-format.md` §7.2), so a change of address is something an
operator's client signs. Both are rare by construction, an endpoint record being re-signed
when the address set changes and an anchor entry when the subtree size does. The
consequence to plan for is that an instance whose address moves while its
operator is unreachable publishes nothing until they are. **Both are signed at
enrolment** [author, 2026-10-25]: the endpoint record naming the address the
instance serves on, and the anchor entry stating the subtree beneath it, which
at enrolment is nothing. The size is a fact about the node, not a choice its
operator is asked to make, so the client states it and re-signs the entry as
the subtree grows.

**Except for a node that serves no subnet yet** [author, 2026-11-21]. Both
records are signed on the line of the subnet the instance serves
(`wire-format.md` §7.6), and an operator launching one before it holds any
subnet has no line to name: the line under its own key becomes the subnet its
first adoption creates, and signing on it then would make the instance that
subnet's node unasked. **Such an instance is unassigned**: it runs, its
operator attaches to it, and neither record is signed until its operator
chooses the subnet it serves, which every adoption its operator makes as
patron offers while the instance is unassigned, and the operator's client
offers at any time for any subnet the operator holds
(`light-client-requirements.md` §7). A user may belong to several subnets, and
which one a node serves is chosen, never inferred from where its operator
happens to be. Until then it is in no subnet, and nobody is invited to it.

**So the instance states the count and its client signs it** [author,
2026-10-26]. **Count what you hold of your own subtree** — the nodes at or below
you over open bindings, the clients attached to you, and the occupants your memo
table has accumulated (design §15.2.1), each once and not yourself — **and state it on
the fetch your operator's client already makes**, beside what your standing
entry claims, the sequence number it carries and the addresses it names. **It is
a floor and should be read as one**: you store topology for your two-edge ball
and the memo table is optional, so the number is at most your subtree and never
more, which understates your reach rather than overstating it — and design §12.2
wants it for an estimate with hysteresis either side. A client finding the count
and the claim different signs a new entry over the same addresses at the next
counter **in the same series**, since a sequence number orders two entries only
within one (`wire-format.md` §2.3). **It may take the place its operator
states beside each of those addresses** [author, 2026-11-06] — the ASN and
the provider's own zone label (`wire-format.md` §4.4) — the reason being
*"error correction and upgradability for the entry to accept new fields
after upgrade"*: a node launched before the pair existed, or placed
wrongly, is corrected at the visit its operator already makes, and what is
stated replaces what was carried. **The addresses themselves do not change
here.** A different address is the separate act above, and a zone beside
the same address is not one. **Say on your administration surface (§8.3)
that one is owed**, with both numbers, as you say the records are owed at
enrolment. The renewal of §7 is where a client does this, being the visit its
operator already makes; an instance whose subtree moves between renewals carries
a stale claim until the next one, which costs an estimate's accuracy and nothing
else.

**You accept it on the same terms as an anchor entry.** The signature is verifiable
only once you hold the node's key material, so it gives attribution after contact
rather than authentication before it. Treat the record as unverified gossip until you
reach the address and confirm the keyhash.

**Unverified does not mean unusable: refer from it.** A referral you give is not a
credential — the requester authenticates the *subject it meant to reach*, so a wrong
address costs it a failed dial rather than misdirecting it silently (design §12.6.1).
**Withholding referrals until you have confirmed a child yourself would make a live
child unreachable through you** for as long as you had not happened to contact it,
which is the failure this record exists to prevent.

**Publishing your own: a changed endpoint list advances your counter** (`wire-format.md`
§2.3) — reordering included, since the list is preference-ordered — the same counter a position change advances. That is what lets the new record
replace the old instead of colliding with it, and a node that reuses its current
number is publishing an equal-`seqno` disagreement with itself, which is malformed.
**Republish an unchanged list by replaying the record you hold**, not by taking a new
number — reconciliation is a replay of the same frames, and a number spent on
identical contents buys nothing. **Bound under two patrons, publish one record
per relationship line** (`wire-format.md` §7.6), each carrying that line's own
`seqno` [2026-09-02].



#### A node takes its own operator's replay as its own state

**An instance is its operator on another device, and a replay from it is
not gossip** [author, 2026-11-03]. §4.4 already has you run on a credential
your operator's client signed and hold no seed; design §23.3 is why. So a
topology push whose sender bound as **your own keyhash** is this identity's
state arriving from its other device — *"the operator's own node is not a
counterparty"* — and **the storage rule's reach test is the wrong question
to ask of it**: your operator's `h_store` is by definition what your store
should hold.

- **Take it against your own state, in whatever order it arrives.** An
  archive replays in the order it holds, so the record that puts a subject
  within reach may arrive after the records about that subject. Judging
  each against the horizon built so far refuses the ones that would have
  built it.
- **Everything else about the object still applies.** Signatures, shape,
  supersession, the slot discipline, the seen-set: unchanged. Only the
  reach test is answered differently, and only for this sender — a push
  from any other peer meets `wire-format.md` §10.1.1 exactly as before, so
  gossip is untouched and no peer can reach this path. The session proved
  which key sent it.
- **It is no new exposure.** A compromised operator device holds the
  credential you run on and can direct you outright; that it can also fill
  your store is not a power it gained here.

**Why this is not optional** [2026-11-03]. A node launched into a subnet
older than itself holds an empty table. Without this it refuses its
operator's whole replay — some records for reach, the rest held for key
material the refused ones carried — so it learns no member, can bind none
of them, and **refuses the attach of every client that would have taught
it**. The subnet then cannot survive a change of hosting, which §4.4
requires it to.

#### Learn key material from pushes within your horizon

**A record is unverifiable until every signer's identity is known, and a
subnet's records are signed by the members they introduce** [author,
2026-11-03]. So a node that knows only its operator can verify nothing of
the subnet it was launched into — and the material it needs is **in the
records themselves**: `wire-format.md` §4.1 has an adoption's field 5
carry *the adopted node's* key material. Read it, and keep it.

- **Read it before you verify, because verification is what wants it.**
  Waiting for a record to verify before taking its material is waiting for
  the thing the material would have made possible.
- **Accept it only where it certifies itself.** The material must hash to
  the keyhash the record names as its subject. Then a record can introduce
  an identity **under its own hash and under no other**, and a liar
  registers a key nobody will ever look up — which is why reading it
  unverified costs nothing.
- **From a sender within your horizon** [author, 2026-11-18]: *"All
  identities within the trust horizon are trusted."* Your operator's
  replay is the first case — the sender bound as your own keyhash. A
  patron's node relaying a sibling's adoption is another, and the one
  failover needs: the sibling's member is two edges from you, one of them
  the sibling edge, so its record is yours to store, and the member may
  attach to you when its own node stops answering (design §14.1.2). A push
  from a sender outside your horizon introduces nobody.
- **Pin what you learn** so the member it names can attach: at once from
  your operator, and from anyone else once the record carrying it is
  stored — the condition every record you hold is pinned under at start
  (§1).
- **A key learned is an arrival.** Settle the held set afterwards as you
  would after a store: a missing signer is exactly what a held object was
  waiting for, and the record that introduces them is often the next one
  in the replay.

**Without this the other two are not enough.** The bench's node had the
reach test answered and the held set draining, and still learned nothing:
two of its operator's four records were presence records, refused on
**class** and rightly — the topology store is for topology objects — and
the two adoptions behind them were held for signers whose material the
node had no way to obtain. The identities were never the store's to
supply; they were the records' to carry.

#### Drain what you hold for a prerequisite

**`wire-format.md` §10.1.1's *hold it, fetch the key* has two halves, and
the second is easy to leave out.** An object held for a prerequisite has to
be re-offered when the prerequisite arrives, and **re-offered again** while
each release makes others ready: a replay arrives in an arbitrary order, so
one record's arrival can free a layer whose arrival frees another.

- **Settle after anything stores**, not on a timer: an object's arrival is
  the only thing that makes a prerequisite come good.
- **Go round while a pass stored something**, and stop when one does not.
  That terminates, because a stored object leaves the held set and the set
  is bounded; something merely released and re-held makes no pass.

### 4.5 What a query discloses

**A resolution request tells you who wants to reach whom**, before any contact
exists (design §19.4, P26). It falls under §1's process-and-discard obligation:
answer the request, keep no record of who asked about whom.

**What the replies to a lookup you drive show of positions is yours to keep**
(design §15.2.3): where infrastructure stood on the way, in your own subnet,
with no identity, and never read when you answer or refer.

---

## 5. Evaluating a presented archive

**Compare a presented archive against the identities you already know of** (design
§16.1). **That set is yours alone**; there is no tree-level trust state, and your
siblings share your position without sharing your knowledge, because each of you has
different history with users outside the subtree.

**Transactions with unknown counterparties can be ignored; those where the
counterparty is known can contribute to the joining user's initial trust state.**
How you weigh an archive is your policy — the rest of this section is what the
design expects of a patron who follows it, not a conformance requirement.

**Records naming identities you have never heard of are not weak evidence; they are
no evidence**, and treating them as weak is what makes fabricated history worth
manufacturing.

**Do not compute a total.** Archive length, transaction count and counterparty
count are not inputs to an adoption decision. What you are looking for is whether
specific claims are supported by people you can ask.

---

## 6. Node keys

design §14.2.4's split seal needs a key that only the recipient's serving node
holds, so that a ciphertext recorded anywhere outlives every key that opens
it. That node is you.

- **Keep a key for each identity you serve, and rotate it** (`wire-format.md`
  §7.8) [author, 2026-11-19]: one a day as shipped, your own to change
  (design §14.2.4.3). One per recipient and never one shared between them, so
  that no subordinate's mail keeps a key alive for another's.
- **Hold a private half while any message sealed to it is queued, and delete
  it with the last one** (design §14.1.6). **Accept a submission sealed to your
  newest key, and to the one before only within a grace of generous network
  latency after the rotation** [author, 2026-11-19], thirty seconds as
  shipped, so that nothing is replayed into the queue past its key's day.
- **Hand the shared secret and never the key** [author, 2026-11-19]. On
  delivery, open your own half of each message and hand its 32-byte secret
  with the ciphertext (`wire-format.md` §7.10), so a delivery opens that one
  message and no other.
- **Serve keys for the recipients you serve, to whoever asks**, singly or as
  a batch, and nothing for anyone else. A key is not consumed by being
  served, so there is nothing to ration.
- **Do not know who asks** [author, 2026-11-19]. A fetch and a submission
  arrive under a transport key minted for them (`wire-format.md` §7.8,
  §7.10), and nothing in either names the sender; do not try to learn it.
  **You cannot filter by sender, and that is accepted**: the per-subordinate
  cap is what bounds a flood (§2).
- **A single-subject fetch is a metadata event this node observes.** It
  learns that someone intends to write to one of its subordinates before the
  message arrives (design §19.8, C11). **A batch fetch is not**, which is the
  point of prefetching across the horizon. It falls under §1's
  process-and-discard obligation: serve the request and keep no record of it.

### 6.1 What your clients hand you

- **Answer a relay submission when you have taken it, not when you have
  delivered it.** Taking it is the promise the queue already makes (design
  §14.1.6); a sender made to wait for delivery would be waiting on a party who
  may be away for days. Refuse one for a keyhash you hold no record of, which
  is a different answer from offline (design §7.4.3).
- **Hold at most one wake endpoint per relationship, and post nothing but a
  doorbell to it** (design §14.1.5). The body carries no payload, no sender and
  no count: it says only that there is something to come back for.
- **The key you sign that post with is the client's, lent to you for it**
  [author, 2026-11-06]. It arrives with the endpoint (`wire-format.md` §7.10
  field 5) because the push service refuses a post signed by any other, and
  the seed it came from stays on the client. So **use it for that endpoint's
  doorbell and nothing else, keep it no longer than the endpoint it belongs
  to, and forget it with the endpoint** — the rule below applies to the key
  as much as to the URL, and more sharply, a borrowed secret being worse to
  keep past its reason than a routable identifier. It is a narrow key: what it
  authorises is a content-free post to one address, which is the act you were
  given it for. **Keep it where only you can read it**, which on a host with
  file modes means the endpoint's own file and directory closed to everything
  else: it is a secret of somebody else's sitting on your machine, and the
  default is usually readable.
- **And keep it, rather than holding it only while you run** [author,
  2026-11-07]. A doorbell that lapsed whenever you restarted would make the
  layer above you degrade on your circumstances — *"breaking resource
  functionality if a patron's phone goes offline for a few days"* — and the
  client whose tokens would have to be topped up is the one that is away,
  which is the case the doorbell exists for. So it survives a restart, and
  the cost of that is this obligation and the one above it.
- **Forget an endpoint when the relationship ends**, and when a client
  withdraws it. It is a routable identifier for a person, and keeping one past
  the reason you were given it is a retention decision made by omission
  (design §19.4).
- **Do not log doorbells.** When you rang is when that client had mail, and a
  log of it is the queue event log §2 already refuses, one step removed.

### 6.2 Profiles

- **Hold the latest profile per (subject, subnet, kind) and serve it to anyone
  who asks** (`wire-format.md` §7.11). It is published to be read: a fetch is
  the weight of a batch node-key fetch and is not logged (§1's
  process-and-discard).
- **Take a profile only from the subject it names**
  (`wire-format.md` §7.10), and replace the one you hold only by one
  published later (`wire-format.md` §7.11). A subnet's profile is
  taken from whoever signed it: that the signer is the root is a convention
  (design §12.8), and this node checks the signature and not the convention.
- **Bound what you hold.** An image is at most 64 KiB and an alias 64
  characters (`wire-format.md` §1.3); refuse over the bound with the code
  rather than trimming.
- **The profile is opaque to what you do with it.** You serve bytes a subject
  signed; you do not render, match, or index by the alias, and you do not read
  the image. Anything a profile says is between the subject and whoever
  fetches it.

---

## 7. Transport

- **Act as STUN and TURN** for clients attempting direct payload paths, and carry
  the relayed path as a first-class route rather than a fallback afterthought — a
  substantial minority of connections will never get a direct path (design
  §14.1.1).
- **Present a delegated transport key rather than your operator's identity key.**
  An instance mostly runs where its operator cannot stand over it (design §23.3),
  so what you hold is a credential their client signed for a window
  (`wire-format.md` §8.2) and what you present in a handshake is the key that
  credential names. The key that signs as your operator stays on the device that
  performs ceremonies.
- **At rest, your store's protection is your operating environment's**
  [author, 2026-09-26]. A daemon that restarts unattended cannot hold a
  secret its own disk does not, so this document issues no sealing rule it
  could not enforce (design §1.1): disk encryption and file permissions on
  an operator's box are the operator's own arrangements, stated here so the
  choice is a choice. What bounds the exposure instead is what the box holds
  — an instance runs on a delegated transport key and a run of credentials,
  never the operator's seed (design §23.3), so a seized disk yields a
  credential that expires, not an identity. An operator who runs with a seed
  on the box, or with a light client's store beside the node, is choosing
  that exposure, and the client store's own sealing is the client's
  obligation wherever it runs (`light-client-requirements.md` §9). **The
  one store sealed against an image is a package's whose operator chose it**
  (§9.4) [author, 2026-11-22], and it is because its key is not on the disk
  that it waits for its operator's next attach after the machine restarts,
  where you and your other packages do not.
- **Sign what you emit unattended under that same key, and push the credential
  so your horizon can check it** [author, 2026-09-21]. A subtree acknowledgement
  (`wire-format.md` §7.5) and a currency attestation (`wire-format.md` §7.1)
  are topology state and yours to issue while your operator sleeps, so the
  delegated key signs them; push each credential as it comes into force
  (`wire-format.md` §10.1), and staple the current one to every attestation
  (`wire-format.md` §7.1 field 8), whose relying party sits outside your
  horizon. What advances an archive, a disavowal or a countersignature, is
  your operator's act and never yours.
- **Present your delegation before anything else on every connection you
  accept, and refuse a session whose delegation does not name the key the
  handshake presented.** A delegation is public and travels on every
  connection; that one check is the whole of what stops a captured one being
  replayed onto another. A party that reaches you by referral from outside
  your horizon holds your key material and not your delegation, so the
  delegation is the first thing it hears from you. Present encoding:
  `AttachAck` field 6 on a session, control frame type 7 first on stream 0 on
  a connection that opens none (`wire-format.md` §8.2) [author, 2026-09-21].
- **Mint your own transport keypair, and send only its public half to be
  signed** [author, 2026-09-21]. The private half never leaves you; your
  operator's client signs every credential of the run over the one key, and
  the key changes only when you are re-provisioned (`wire-format.md` §8.2).
- **Hold the run you were given, and say so while it is still long.** A run is
  **45 credentials of 48 hours each** [author, 2026-09-16], 90 days end to end,
  contiguous: each credential's `not_before` is the previous one's `not_after`,
  so there is no moment the run does not cover and no moment two credentials
  are both current beyond a receiver's leeway.
  The party that signs your next credential is a device with a battery and an
  owner who sleeps, so an instance that waited for expiry to ask would go dark for reasons
  none of its subordinates can see. Holding forward-dated credentials is the
  point of them; telling your operator before the last one is the obligation.
- **Never issue a resumption ticket that outlives your delegation** (design
  §14.1.3). A resumed session re-presents nothing, so a ticket is the one way a
  lapsed credential goes on working.

## 8. Operator disclosure

- **Tell an operator plainly what their subordinates are exposed to** by their
  configuration and conduct (design §13).

### 8.1 What an operator's interface may ask of the node

design §14.1.0 puts sessions and every byte on the wire inside a kernel and
makes what a person looks at a client of it. A node's operator has one too, and
it is bound by the same line.

- **An operator's interface reads and never speaks for the node.** What it is
  shown is state, who is attached, what is queued, what is held, and it does
  not compose, sign or send anything on the wire.
- **What crosses to it is what to draw.** A count, a keyhash, a time. An
  interface handed frames would be a second parser in the place the first one
  already works, and an operator's view has no ceremony and no device, so
  design §14.1.0's allowance for a payload that must cross does not arise
  here.

### 8.2 How an operator reaches their own instance

**An operator administering their node is not one network role addressing
another.** A participant's client and an infra node are distinct roles and the
protocol governs what passes between them; a person configuring the machine
they own sits beside that rather than inside it. No request type carries a
command (`wire-format.md` §9.2), and none is owed one.

- **Administration is out of band, with everything else about the host.** The
  node's own configuration, the host's operating system, and the provider's
  control plane are reached the way any other server is reached, and this
  document set does not specify the channel. A credential for the last two can
  destroy the instance and bill its owner, and an operator who is never told
  the difference between the three cannot judge what they are handing over.
- **One package, not two systems.** design §23.3 makes an operator's instance
  one of their own devices, so Dana should not have to think of the node she
  runs as somewhere she logs in: her client carries the operator's interface
  beside everything else it carries. But that interface is an extension of
  *this* document's software rather than a participant's client acting as one.
  What she is spared is juggling sessions and devices, not the distinction
  itself — §8.1's line holds whatever the channel, and an interface handed
  frames is still a second parser.

### 8.3 The administration surface ships with the node

**A node develops and serves its own administration pages; a client provides the
frame they are presented in.** Third-party implementations of both roles are
expected, and an administration surface agreed between them would have to be
defined universally — constraining what either may build, and fixing behaviour
that has no reason to be common to begin with. Serving its own, each
implementation administers itself with a surface that matches its software and
stays in step with it as that software changes.

- **A client ships the provisioning pages and no others.** Those have to work
  before any node exists, which is the reason they cannot come from one. Once
  Dana's instance is running, what she administers it with arrives from the
  instance.
- **The frame is a sandbox, isolated from the presenting client's keys, archive
  and sealed captures.** What it draws arrives from a node, and a seized node is
  a case this design plans for (design §18.1): a frame with reach into the device
  presenting it would hand a seized instance a path to the device that still
  holds the seed, which is exactly what design §23.3's arrangement is there to
  prevent.

#### What is shown and what may be asked are different halves

**The page shows; the client asks** [author, 2026-11-02]. The division above
held while a form could act, and a form cannot: your surface is reached over
your machine's own ssh (§9.3), with a key derived from a signing seed, and
**the frame is deliberately isolated from that seed**, which is the paragraph
above. An act on the machine itself needs a second key from the same seed. So
the half that acts had to move out of the page, and the half that shows did
not.

| | Whose it is | How it travels |
|---|---|---|
| **what is shown** — your state, the rows, the planes, the counts, a package's log | yours, and it should match your software | your own page, in the client's frame, read-only |
| **what may be asked** | yours, **declared** | a declaration the client reads |
| **the asking** | the client's | one invocation, on one route |

**You declare your acts the way a package declares its operations**, which is
the mechanism §9 already has one level down: a name, a label, a sentence, and
parameters from a closed set — a flag, a bounded number, length-limited text, one
of a list, any of a list, a keyhash. **A member and an expiry are declared as
what they are** [author, 2026-11-28]: to you each is a keyhash and a number of
seconds, and your own acts declare them apart so a client draws people to choose
from, and never, a span or a date, rather than a field for hex or for an epoch.
Nothing of markup, layout or behaviour is
agreed between you and a client, which is what the paragraph above declined to
fix universally. **Only the field types are common**, and they were already a
closed set because you had to render every one of them yourself.

- **Declare the vocabulary's version**, as the host surface of §9.3 is versioned.
  Fields are only ever added within a version, and a change to what a declaration
  *means* is a new one. A client meeting a version it does not know draws what it
  understands and says plainly that the rest wants a newer client.
- **Declare what each act is about** — yourself, or one resource you host — so a
  client fills in the resource an operator is already looking at rather than
  asking them to retype a keyhash they can see.
- **Declare what the client must bring**, which is the reason any of this moved:
  an act that reaches your machine wants the key of §9.4, and you cannot hold one
  and the frame must not see one. Say that you need it; the client is where it
  can be had.
- **Never declare a field for a credential.** What a person answers is declared;
  what their client supplies is the line above. A declaration that could name the
  key field would be a page that could ask for a key.
- **Declare what is true now.** The roles a grant may carry are the package's;
  the grants that may be narrowed are the ones that stand. A declaration is of
  this instant, which is also what lets a client show an accurate bound instead of
  a guess.
- **Name a grant by what it says, never by where it stands** [author,
  2026-11-28]. A place in a list names another grant once one before it is
  withdrawn; a grant's own words name that grant or, once it has changed, none.
- **Declare which acts are maintenance** [author, 2026-11-28]. Re-reading
  your hosting file, stopping, the standing acknowledgement policy and the
  host's own program keep a machine running and are not what an operator comes
  for. Mark them, so a client draws what an operator comes for and folds the
  rest away; the mark changes nothing about what an act does or who may ask.
- **Draw your own page from the same declaration.** Then the list an operator
  reads and the list their client reads cannot drift apart, because there is one.

**A control on your page is a link that bounces the act to the client**, in a
scheme the frame recognises as not yours and takes rather than follows. **What
rides in it is a hint and never an instruction**: the resource of the tab they
are on, the grant beside the button in its own words, so nobody retypes
what they are reading. A client treats every value in it as text to put in a
field the person confirms — a seized node is a case this design plans for (design
§18.1), and a page that could make an act happen would be a page that could grant
itself a role.

**One route invokes any declared act, named by its name.** Everything beneath it
is yours: which of your own routes implements an act, and how, is the software the
paragraph above says your surface should match.

---

## 9. Package hosting

**Distributed as a container or VM image**, so the client must be set up at the OS
level to load additional packages (`resource-requirements.md` §8).

**The machine under your image installs its operating system's security
updates by itself** [author, 2026-11-20]. Your node runs unattended on a
machine its operator may never open a shell on (§9.4), so nobody stands
by to apply a fix by hand: the host takes them as they are published,
unasked. A machine your operator's client launches
(`light-client-requirements.md` §10) is set up so by the script it runs
once; a machine set up by hand is its operator's to set up the same way.

**Accepting extensions is not accepting arbitrary programs.** A package must
declare its roles, tolerate the sandbox, and accept the node's credential
(`resource-requirements.md` §5). A package that cannot declare roles gives
predicates nothing to bind to; one that cannot be confined cannot be contained.

**You may decline to host a package you cannot support.** Storage, compute, a
persistent address, a hardware capability: **not meeting a package's requirements is
ordinary capacity, not a conformance failure**, and it says nothing about you or the
package. Failing to understand the credential contract would be. The package's side of
the same fact is `resource-requirements.md` §8.

### 9.1 Supply chain

**This is where the project acquires a software supply chain**, and it is a
distribution problem rather than a protocol one:

- Package signing and provenance
- Update channel and its trust model
- Capability declaration in the manifest

**Until those exist, one thing you can do already: install an image by its
digest and never by a tag** [author, 2026-11-15]. A tag names whatever the
registry holds under it at the moment you pull, which is nothing anybody
looked at; a digest names the bytes the publisher showed your operator, and
it is what a signature or a provenance record will pin to when there is one.
Refuse an install that names no digest, with the form it should have.

**It also creates a trust relationship the trust model does not represent:** a
subnet's members trust their patron's judgment about which packages to run.
Nothing in design §16 expresses that, and it is not obviously reducible to the
existing metric.

### 9.2 Sandboxing

**No host binding exposes network transaction primitives to a package.** This
is not a matter of granting narrow scopes carefully: **the hooks do not exist.**
design §11 already states the rule — *the resource never reads network state*, and
a hosted package is a resource. It receives its credential (`resource-requirements.md`
§2) and its own request traffic, and nothing else: no topology, no liveness state,
no queue contents, no node-key requests, no role-evaluation inputs.

**Why this matters more than ordinary containment.** Those datasets are minimised
individually and separated deliberately, and a single process holding all of them
reproduces the endpoint-aggregation problem (design §19.8, C9) on the
infrastructure side. **Offering a binding and scoping it narrowly would still be
offering it**, and the narrow scope would then be a policy decision an operator
could widen.

**A plugin runs inside the trust boundary regardless.** The design works to ensure
a patron sees metadata and not content (design §14.2); code the operator installed
sits inside that boundary, and **the threat model has no account of it** — the
operator selects that code with less information than they have about their own
conduct.

**Whether an isolation mechanism actually enforces the boundary is an
implementation question with its own literature**, not a claim this document makes.
A WASM component target is the expected approach because the component model is
capability-based, so a module reaches only what it is handed. Its effectiveness
against a hostile module is for that literature to establish, and an implementer
should treat it as an open engineering question rather than a settled one.

**What you hand a package besides its callers' traffic goes through the same door,
on paths that are yours** [author, 2026-10-26]. `resource-requirements.md` §3.3
reserves `/.rhtn/` for the node: refuse a member's request naming such a path
before it reaches any backend, so that a resource seeing one is seeing you. On
those paths you carry the hosting side of application federation for the instances
you host, and nothing of the network with it: tell each instance the relationships
its operator configured for it (a patron's instance, subordinates' instances, named
kin, each a resource keyhash, written in your hosting configuration beside the
resource); hand it each envelope a related instance sent, marked with the origin and
the relation; ask it for what it emits; and carry what it emits to the related
instances you host yourself. **Carry within the configured relationships and no
further**: an envelope whose origin is not a relationship of the receiving instance
is refused, and one addressed to an instance that is not a relationship of the
sender is held, visible, and not forced through.

**Authenticate the sender before you touch the record state** [2026-10-27]. An
envelope says which instance it comes from; a handshake establishes which *node* is
speaking, and the two are different claims. Bind them: **the key the caller
presented must be the key your operator configured for the node hosting the origin
it claims**, and where no node is configured for that instance, refuse — nothing
authenticates the claim, and your operator's own surface is where such an envelope
is handed over by hand (§8.2). **Refuse before the plane is touched, not after**,
because taking a record moves its revision watermark: an envelope accepted on a
caller's word alone can claim the largest revision there is and leave every
legitimate revision after it classified as older and never delivered, which
nothing the application checks afterwards undoes. **Authenticating the node is not
authenticating the instance**, and it is the narrower claim.

**It is the whole of the guarantee** [author, 2026-10-27; 2026-11-16]. A node
speaks for the instances it hosts, which is no concession: it runs their code and
holds their store, so a dishonest one could make its own instance say anything
whatever a signature said. **So an envelope carries no instance signature and you
hold no instance key**, and the narrower claim is the only one made. What it does
not cover is anything that outlives the connection carrying it — a record
verifiable at a node it did not come from, a receipt an operator holds up
afterwards, an envelope restored from a backup — and none of those is offered.

**And so an envelope travels one hop, by construction rather than by rule.**
Ingress requires the caller to be the origin's *own* node, so no third party can
deliver on another instance's behalf; an envelope therefore cannot arrive
forwarded, and an instance may only emit envelopes it originated. A receiver two
hops out would be trusting the forwarder's word about who wrote it.

**Keep the record bookkeeping
`resource-requirements.md` §3.3 states before anything is delivered** — conflict before duplicate, newer
supersedes, older discarded, a tombstone that replay does not undo — and keep a
conflict for the operator rather than resolving it. **Show the plane on your
administration surface** (§8.3), per instance: the relationships, what is held and
whether it stands, what waits, what is pending for an instance elsewhere, and any
conflict, and the work you stopped carrying with the reason — so that what was
pushed to an instance and from whom is legible to its operator, and so is what was
cancelled.

**Deliver at least once, in order, and say so** [2026-10-27]. Retry what an
instance did not take; **supersede a queued older snapshot** rather than delivering
it after the newer one that replaced it, and discard one in flight when a newer is
taken; stop a delivery retried to exhaustion, visibly, and queue it afresh if the
identical envelope is offered again, so neither side has to invent a revision to
retry one. **Mark the record stopped whatever stopped it** — exhaustion, a
relationship withdrawn, a configuration that moved under the answer — because a
record left waiting with nothing queued takes the next offer of it for a duplicate
and suppresses it, and nobody is then able to retry. **A relationship removed revokes the work it authorised**, ingress and
egress alike, and the relation an envelope arrives under is read when it is handed
over rather than when it arrived. **Re-announce the relationships when a backend is
rebound**, a new backend having been told nothing, and **forget the plane of a
resource you no longer host**.

**Never call a resource while your own state is locked** [2026-10-27]. A hosted
package or a socket service may take as long as it likes to answer, and a pass that
called them under the lock guarding your topology, your queue and your
administration surface stopped all of it for that long — for every hosted instance
at once, where an arriving envelope triggered a pass. Decide what to ask under the
lock, ask holding nothing, commit under it again, and check on commit that the
configuration has not moved under the answer. Bound what you accept while you are
there: one delivery an instance a round, so a slow instance costs its own round
rather than everyone's; a cap on the exchanges in flight; a deadline on the whole
of an exchange rather than on each read of it; a bound on a body before it is
allocated; and checked arithmetic on any length a caller sent you.

**Keep what you have taken where a restart finds it** [2026-10-27]. An answer
that admits an envelope tells the sender it may forget its copy, so **write it
down and flush it before you answer**, not on a later tick: the rest of your state
can accept losing an interval, and this cannot. Keep, per hosted instance, the
envelopes you have admitted and not yet had applied, the emissions you have
admitted and not yet carried, and **the watermark of every record** — revision,
digest and state — which is the replay protection and without which a restart
reads a withdrawn record's older live copy as new. Give custody up when the
resource answers 2xx, and not before; give it up for an emission when the far side
has it, and not before. **Tell the application which of its items you hold**, on
the one exchange that can carry it, so that it knows when an item has stopped
being its responsibility; treat an item it offers again while you hold it as the
same item. **Say on your operator's page whether you are keeping custody at all**,
and do not federate without it: every answer such a node gives is a promise it
cannot keep across a restart.

**What that does and does not buy, said plainly.** A 2xx from an instance means
that instance took responsibility, and nothing weaker should be read as custody. A
redelivery is ordinary — an acknowledgement can be lost on either hop — so
**application idempotence is required and is not a remedy for loss**: it makes a
redelivery harmless and cannot recreate a message that no surviving component
knows to resend. What is still owed is the atomicity the application needs where
it shares a store: its own record change, its deduplication and its outbox entry
committed together. **An envelope for a related instance another node hosts is carried to
that node over TLS, node to node** [author, 2026-10-26]: where you opened a
federation listener it presents the raw public key your transport presents, and
where your operator wrote the far node's listener and key beside a related
instance you deliver there, presenting your own key and refusing a listener that
presents any key but the one written. The applications see nothing of the carriage
— instance to instance in meaning, node to node on the wire — so the bookkeeping
and the relationship check above are applied once, at the receiving node, whatever
carried the envelope. What this gives up is delivery to a node that is down: a
pending envelope is retried each tick until the far node takes it, and where no
location is written for an instance it stays pending, readable from the surface
and deliverable at the other node's surface by hand.

---

### 9.3 What a host provides a package

**The host surface is versioned, and this is `rhtn/host@1`** [author,
2026-10-30]. A package's manifest names the versions it tolerates
(`resource-requirements.md` §8); you offer the ones you implement; **a
package whose tolerances meet none of yours is refused at installation
with both lists named**, which is ordinary capacity (§9) said before any
request. Bindings are only ever added within a version, and a removal is a
new one.

**Seven bindings, and the list is closed.** Each is answered here against
§9.2's test — *does this give the package anything of the network?* — and
a binding that cannot answer it is not in the surface.

| Binding | What it is | The §9.2 answer |
|---|---|---|
| **request and response** | the gateway's door as §3 and `resource-requirements.md` §3 have it, and the exchanges on your own paths (`resource-requirements.md` §3.3) | unchanged: the credential-bearing request traffic and nothing else |
| **the storage block** | a durable region of your own storage, provisioned per instance when you bind it and destroyed only by an operator's act, never by a reload; flat files under names of the package's choosing — or, for a package on a socket of its own, a filesystem of its own mounted into its container where you can bound one (below) [author, 2026-11-15]; a **byte ceiling the package declared and you enforce on every write**, the refusal naming the ceiling; `sync` as the whole of the durability discipline — when it returns, the bytes are on stable storage | instance-local data the package wrote; you read none of it, keep no persistence logic for it, and share it with no other instance |
| **the log** | lines the package writes for its operator, each stamped by you, kept per instance within the bytes the package declared, the oldest going first, shown on your administration surface (§8.3) | outward only: the package writes, the operator reads; it is for operators and never carries member content, which is the package's rule to keep |
| **the clock** | your time, milliseconds since the epoch | advisory by nature: wire timestamps are signer-controlled (`wire-format.md` §3.3) and nothing here treats yours as proof of anything |
| **fetch** | an outbound request to one of the destinations the package's manifest declared — `https://host` or `https://host:port`, exactly, no wildcard, never your own machine or network — the package handing you one HTTP/1.1 request as bytes and taking one response as bytes, as the gateway hands it a request and takes its answer; the destination is the request's `host`, you send with your own `host` and `connection: close` over TLS to the roots your operating system trusts, bound what you read back, honour a redirect only to a declared destination and only a few times, and refuse a declared name that resolves to your own machine or network | the package's own traffic to parties its operator read and accepted at installation; you are its egress and learn nothing of the network by carrying it |
| **notices** | what the package counts as waiting for one member, by the principal it was given for them (`resource-requirements.md` §3.3) [author, 2026-11-23]: a count and one line of at most 128 bytes, the latest replacing the last and a count of 0 withdrawing it; **you keep only that, in memory**, put it on that member's catalog page and no one else's (`wire-format.md` §6.9), and send `PageChanged` to each session the member holds here; refuse a principal that is no member granted the package here, and a line that is empty, too long or more than one line | the package's own count of its own members, carried to those members; it learns nothing back, not even whether a member holds a session |
| **jobs** | durable scheduled work: the package schedules a task for a time with a budget and gets a number back, may cancel it or list what stands, and you run each job that is due on your tick by calling the package's `job` entry with the number and the task — **under the instance's authority as of now, never under any caller's session**, which ends without notice; one file per job in a directory of yours, so a restart finds every job scheduled and not yet run; a job runs once and is not retried by you; bounded by the manifest's `jobs` in flight, the refusal naming the bound, and by `job_seconds_per_day`, the day's spend kept beside the jobs and the rest waiting when it is spent, said in the log | instance-local work the package gave itself; you carry the clock and the table and nothing of the network |

A package on a socket of its own has its own timers and schedules nothing
through you.

**Where the surface lives.** A package in your sandbox reaches the block,
the log, the clock, fetch, jobs and notices as `rhtn/1:block`, `rhtn/1:log`,
`rhtn/1:clock`, `rhtn/1:fetch`, `rhtn/1:jobs` and `rhtn/1:notices`, imported the way it
imports `rhtn/1:request` and `rhtn/1:response`, and reaches nothing it did
not declare; a package importing fetch that names no destination, or jobs
without a `job` entry, is refused at installation. A package on a socket of its own has its own network, and the
list it declared is its operator's to read. A package on a socket of its own
reaches them on a surface of yours rather than on your filesystem [author,
2026-11-05]. **Establish one secret per instance when you start it, hand it
over as an argument, present it as `rhtn-secret` on every request you relay to
its socket, and take it on its requests to your surface** [author,
2026-11-15]: one secret both ways (`resource-requirements.md` §§3.1, 3.3;
`wire-format.md` §11.2), kept where only you read it and surviving your
restart, since the runner (below) restarts the instance with the arguments it was
started with. **You tell it where its block and its log are, and
what it may fill them to, on the relationships exchange**
(`resource-requirements.md` §3.3): `rhtn-host` with the versions you offer,
`rhtn-block` and `rhtn-block-bytes`, `rhtn-log` and `rhtn-log-bytes`,
repeated with the relationships until the instance takes them, and again
when any of it moves. **Keep the blocks and the logs in a directory of your
own**, one block and one log per instance, named to it; a node that keeps
no such directory cannot host a package that needs one, and says so at
installation.

**Why a surface and not a path** [author, 2026-11-05]. The ceiling above is
yours to enforce *on every write*, and a package writing your filesystem
directly is one you do not interpose on: the rule would bind nobody, and
what named the ceiling would be your operating system's refusal rather than
your own. Reaching the block over a surface of yours puts one
implementation behind both kinds of package, and reserves nothing in
advance on a machine whose storage is finite.

**And where a path after all** [author, 2026-11-15]. Software ported into
a package on a socket of its own wants a filesystem and not a surface: a
database keeps its own files. So where your host's filesystem can bound a
directory — ext4 mounted for project quotas, the ceiling then the kernel's
and held on every write — mount one into the instance's container as its
block, tell it the path as `rhtn-block` in place of the surface's address,
and provision no surface block for it; where it cannot, the surface stands,
and the operator is told which at installation. The ceiling is still yours,
set by you and enforced beneath the package, which is what the paragraph
above asked for. It is asked for and answered on the same act that starts
the instance, and a removal leaves it, as it leaves the surface's.

**A package on a socket of its own takes a share of your machine, and no
figure** [author, 2026-11-28]. It runs on the machine you run on, beside
every other package you host, and one that took all of the machine's
memory or its processors would stop you and them. So start each under
ceilings that are a part of what the machine has: half its memory, with no
swap beyond it, and half its processors, read when the instance is
started, so a larger machine gives each package more. Bound its processes
at 1024, a figure because a machine has no count of its own to take a part
of.

**The ceilings are each package's own and are not summed.** Two packages
at their ceilings have the machine's memory and its processors between
them, and you have what is left; how many packages a machine holds is your
operator's to size it for.

**The terms of that surface.** It takes the block's own operations — list,
read, write, `sync`, size and remove, under the flat names the package
chose — and for the log a write alone, the log being outward only (above):
a package reading its own log back is not something you owe it. **Bind it
where only your own machine reaches it**, and tell the instance where that
is with the facts above, so nothing has to agree on a number in advance.
**What says which instance is calling is a secret you generate for it**,
handed over the same way — not the path, and not a header naming one: an
instance that could name another's block by addressing it is one you would
have to defend against, where one that cannot ask for it needs no defence.
Neither where you bound it nor what it is called is a secret, and a port a
local process can open is on its own proof of nothing
(`resource-requirements.md` §3.3).

**A package may hold one port of your machine for what must arrive as it
happens** [author, 2026-11-24]. A call, or a broadcast watched as it is made,
cannot go as one request and one answer (`resource-requirements.md` §3), so a
package on a socket of its own may declare one UDP port in its manifest,
`media_port`, 1024 or above: a member's client reaches it there directly, and
nothing on it passes you. **It is held on your own machine so that one machine
is all your operator runs**: what they are asked to do when their members
outgrow it is to take a larger one, never to keep a second service for a
package's media. **One port is one package's, and a clash is a refused
installation**: refuse a manifest declaring the port you serve your own
sessions on, or one a package you already host declared, naming which; and
refuse one from a package you run in your sandbox or only broker, which has no
network to hold a port on. You assign nothing: the port is the package's
declaration, read by your operator at installation with the rest of its
manifest. **Tell the instance where your machine is reached**, as `rhtn-media`
with the facts above: its port at each address your endpoint record names, in
the record's order, and again when the record moves; where you publish no
record you tell it nothing, and it has nowhere to offer. **You carry none of it
and you bound none of it**: no credential is inserted there, no budget of the
package's is counted, and your queue never sees it, so what the machine can
carry is the ceiling. **And the declaration is not a confinement.** A package
on a socket of its own has its own network (above), and you do not hold it to
the port it declared: the declaration is what your operator reads and what you
check for a clash. **What else a manifest says of where its pages stream is the
package's statement, and yours only to read back** [author, 2026-11-25]:
`media_endpoints`, the endpoints elsewhere, and `media_members`, that its pages
stream between its members' own devices. Refuse a manifest whose endpoints are
ill formed — each is `host:port`, the host a name or a public address and never
your own machine or a private network, at most 16 — and hold the package to
none of it. Your operator reads them at installation with the rest: whether to
trust a package that streams is theirs to decide, and vetting one that nobody
wrote for this network's core is their community's.

**You are not always older than the subnet you serve** [2026-11-01]. An
instance is launched into a subnet that already exists, replaces a machine,
or takes over hosting from another; its store starts empty either way, and
nothing in its configuration carries a subnet. **It learns from the clients
that attach**: each replays the records it was party to on the serving edge
(`wire-format.md` §10.1.3, `light-client-requirements.md` §4), you store
what your own rule admits and forward it as you forward anything, and the
union of a subnet's members is the subnet. Until a member has attached once,
you can resolve no position for them and materialise no role row naming
them, and a request of theirs is refused as a stranger's — which is correct
and is why the first thing an operator does with a new instance is attach
to it.

**What authorises an act on your surface is having arrived on it**
[author, 2026-10-08], **and it is a socket reached over your machine's own
ssh** [author, 2026-11-27]. §8.2 puts administration out of band with
everything else about the host, and where the surface binds is the whole
of the access decision. **So bind a socket in a directory that is yours
alone, and no port**: you share your machine's network with every package
you host, and on a port reaching you is evidence of nothing — a package
could stop you or grant itself a role on another. A package does not mount
your state, so it has no way to the socket at all. Your operator's client
reaches it through the machine's ssh, with the key it derives from its
signing seed and the machine took at launch
(`light-client-requirements.md` §10), a phone as a desktop does; a device
that holds no seed derives no key and administers nothing. An act carries
no proof and no signature, and you hold no secret to check one under.
**Refuse a configuration that names an address and port for the
surface.**

**The enrolment fetch still proves you.** Before a client signs a run
over the transport key you minted, you show that you hold the token your
configuration carried: `HMAC-SHA256` under it over the client's nonce and
the key, so a client told nothing yet knows the key is yours and not
whatever answered. **The token is never sent**, and it answers a fetch and
nothing else.

**And show the last credential of the run you hold**, as your operator
signed it [author, 2026-11-28]. Their client renews only over a transport
key its identity has already signed for, which it checks on that
credential, and opens the next run where it ends; so a renewal needs
nothing kept from your enrolment. A credential is what you present to
every client in any case (§7), so showing it discloses nothing, and a
copy of it names only the key you hold.

**What you may ask of your own host, and what may ask it** [2026-11-02].
You hold no standing authority over the machine you run on: no engine
socket, no privilege, nothing that would let a seized instance reach its
host. What you have instead is a door your operator opens per act. Their
client hands you an ssh key with a request and you use it over the
loopback you share with the host; **what an instance may ask of its host
is one program's vocabulary**, because the host's own `authorized_keys`
binds that key to that program and shuts every other ssh door. That program
is **the runner**: it runs for one request and exits, and nothing keeps it
running. Start a
package, stop one, list them, read one's log, fetch an image, restart
yourself: that is the list, it is written on the host where it can be
read, and a package is named by the program rather than by the asker, so
nothing you ask can name your own container. **Keep the key no longer
than the act**, and nothing of it on disk: the authority was the
operator's, lent for one request.

**Your operator reaches this machine as themselves** [2026-10-31]. A
launched instance takes one `authorized_keys` line: the ssh key its
operator's client derives from their own signing seed
(`light-client-requirements.md` §10). That shell is their way in to the
machine itself, beside the surface a package is installed through (§9.4);
and because the key is derived, **an operator who lost the device that launched this machine
controls it again from their phrase**. The surface of §8.2 is not that
shell and does not become one: it carries what an operator's client
signs, not what an operator types.

**Budgets are the package's claims and your enforcement.** The manifest
names the block's bytes, the log's bytes, jobs in flight, requests a minute
and job compute a day; you bound what you have built, name the one exceeded
on your operator's surface, and treat the rest as the package's own
accounting above your ceiling. Their first values are the package author's,
unmeasured, and the field is where they become measured. **A request past
the minute's `requests_per_minute` you answer for the package, in its own
shape** [author, 2026-11-15]: an HTTP 429 naming the ceiling, with the
seconds to the next minute as `retry-after`, delivered as the resource's
answer (`wire-format.md` §11) — the budget is the package's claim about
itself, so a refusal under it is the application's and not the network's,
and the member is told what to do where a bare *unavailable* would not.
Count what you answered this way beside the resource on your surface.

### 9.4 Installing a package from your operator's client

**The operator this is written for has no shell on the machine** [author,
2026-11-02]. Their only window on it is their light client, so an install
cannot be a thing they do with a terminal: **installing a package is an
act on your administration surface** (§8.2), and for that act **you are
the package manager**.

**It is not a protocol act.** No request type carries it, no frame is
composed and no signature is made: it writes configuration of yours and
asks your host to start an image. §8.1's rule is untouched.

**What arrives, and whose each part is.** The operator chooses the
resource, its owner, the authority it answers under, where it listens, and
the name its members see it by [author, 2026-11-26], which their launcher
shows where no catalog entry names it (`wire-format.md` §6.9).
**The package's own manifest is relayed rather than composed**: §9.1 puts
the capability declaration in the manifest that ships with the package, so
their client carries that manifest to you and you write it where you will
read it — a node that wrote role names of its own would be declaring them
on the package's behalf. And the act carries **the one key that opens your
host**, described below.

**What you do with it, in an order that leaves nothing half-done.** Fetch
the image first, so a reference the machine cannot fetch changes nothing on
it. Write the manifest, the entry and your record of it. **Re-read your
own configuration before the package is started**, so a manifest you will
not admit leaves nothing running. Then start the package. **Either leg
failing puts your configuration back as it was and re-reads it**: what is
in force is what is on disk, as it is for a grant (§10.2).

**Take the package's icon at installation, and answer for it yourself**
[author, 2026-11-25]. After the image is fetched, ask your host for the
icon it carries (`resource-requirements.md` §8): the host reads the file
out of the image without starting it, and you keep it beside the manifest,
in the place of any icon an earlier installation left, so a package
installed again with none has none. A host that cannot give one leaves the
package without. Refuse a configuration whose icon file is empty or past
64 KiB, naming the file. **`GET /favicon.ico` on a resource you host is
yours to answer**: decide the request as any other, by the asker's reach
and their grant, and then answer from that file — 200 with its type, or
404 where there is none — without handing the request to the package,
whether or not the package is running. A launcher is badged for a person
who has opened nothing (`light-client-requirements.md` §8), so nothing of
the package may run to badge it; the icon is yours once delivered, as a
desktop's launcher icon is the desktop's.

**Who may reach it afterwards: nobody.** §7 has a package's roles start
bound to nobody, and that is where an install leaves them. Say so in the
answer, because an operator who has just installed something will otherwise
look for why it refuses them.

**The hosting file has two owners from here on.** The lines your operator
wrote by hand are theirs and you never touch them; the entries you
generated from your own record are yours and you rewrite them whole
whenever a package comes or goes. **Say which is which in the file
itself**, so an operator editing the generated half learns it will be lost
before they lose it. A resource they wrote by hand is theirs to remove by
hand.

**Removal keeps what the operator decided.** Stop the package, drop the
entry, re-read. The grants, the storage block, the log and the jobs stay:
a removal and an install of the same resource is **how a package is
upgraded**, and an upgrade that silently dropped who may reach it, or its
data, is the worse surprise. Say what was kept. A container already gone is
not a failure — the removal is from your configuration, which is the part
the act is about.

**The act is declared like every other** (§8.3), so your page carries a control
for it and the client makes it: that is how the key gets in without ever being
in the frame. Say that the act brings the host key, and the client that draws it
will know to derive one and to ask the person first.

**And an operator should not be typing five fields off a web page.** A package's
distributor may publish the whole of what they can say as one string — a link
where the operator is reading, a code on a screen where they are not — carrying
the image, a suggested name, authority and port, and **the package's own manifest**,
which §9.1 puts with the package and which therefore has to come from them.
`light-client-requirements.md` §10 has the client's half of it.

**What such a string cannot carry is the install.** No resource identity, no
owner, no instance, no key: those are the operator's, and a string that arrived
with them would be an installation somebody else composed. What it does is fill
a screen its reader confirms — **with what the package declares shown before
they agree**, because §9.1's supply chain is trusting the package author's
judgment about access and that judgment is what the manifest states.

#### Storage sealed against an image

**Your operator may seal a package's storage when they install it**
[author, 2026-11-22], so that an image of the machine, a snapshot or a
backup holds that package's data as ciphertext [author, 2026-11-22: *"to
prevent the replay of resource data from an image not served at the
designated endpoint"*]. The cost is the package's alone: **after the machine
restarts, or comes back from an image or a backup, that package is
unavailable until its operator's client next attaches to you**, and you and
every other package you host serve as before.

- **What is sealed is everything you keep for that package alone**: its
  block, its log, its jobs and the envelopes you hold for it (§9.3,
  `resource-requirements.md` §3.3), in one directory per package under your
  host's filesystem encryption. What says who may reach it and which
  instance is calling — its entry, its grants and its instance secret — is
  not, since you answer for a closed package too. **Its block is on your
  surface and never mounted**: a mounted block is your host's filesystem
  and not yours to seal, so a sealed install asking for one is refused as a
  contradiction; and what a package on a socket of its own keeps inside its
  own container is its own and not storage you keep.
- **The key is your operator's, and it is never on the disk.** Their client
  derives it for that one package and gives it you **on the session it
  attached on**, never on your surface, whose requests cross the network in
  the clear (§8.2): that handshake pinned your key under their delegation at
  the address their records name, so an image served anywhere else is
  never given one (`wire-format.md` §8.2). You give it to your host's
  kernel for that directory, which an ordinary user may do on a filesystem
  set up to allow it, and keep it nowhere else. The
  kernel holds it for as long as the machine runs, so **your own restart
  leaves it open, and the machine's closes it**, which is the line between
  the two that an image draws.
- **While it is closed, it is unavailable and nothing of it runs.** Answer a
  request for it as for a package that is not running; refuse an envelope
  for it, which its sender keeps as it keeps any its far side has not
  taken; run none of its jobs; start nothing of it. Show it on your surface
  as sealed and waiting for its operator.
- **Your operator's client reopens it whenever it attaches to you**
  [author, 2026-11-22: *"every ordinary connection to the node"*], which is
  every new network connection it makes (`light-client-requirements.md`
  §10). Tell them, and nobody else, which sealed packages are closed, in
  your acknowledgement (`wire-format.md` §8.2 field 8), and take each key
  they answer with (control frame 8) for a package installed sealed and for
  nothing else. **The first key a package is given seals its storage**,
  and every later one reopens it: your host's kernel refuses a key that is
  not that directory's, so a wrong key changes nothing, and a right one has
  you re-read your hosting and serve the package as you did before. The
  frame has no answer, so a key you refuse is yours to say in your own
  log, and the package stays closed for the next attach to try.
- **The choice is made when the storage is provisioned and lasts as long as
  it does.** The install act names it and carries no key: until the
  operator's client attaches and gives one, the package is closed and
  nothing of it is provisioned. A removal and an install of the same
  package — an upgrade — keeps it sealed under the same key; storage
  destroyed by your operator's act and provisioned again may be chosen
  either way, and storage provisioned unsealed is never sealed over.
- **A host whose filesystem cannot seal a directory installs no sealed
  package**, and says why at installation: that is ordinary capacity (§9),
  and an install that quietly went ahead unsealed would be the worse answer.
  A machine your operator's client launches has its filesystem set up to
  allow it.
- **Moving to another machine carries a sealed package open**, over the
  stream pinned to the receiving machine (below), so a closed one is
  reopened before it can go. On the receiving machine it is closed until
  your operator's client attaches to you there, which it does as the move
  completes, and that key seals it again. What landed on that disk
  before is not erased by the seal, which is the price of a move against
  one of a fresh launch.

#### The door onto your host, and why it is not a standing one

A socket-backed package has to be **started by something with control of
the machine**, and that is deliberately not you: your container is given
no engine socket and no privilege, because a seized instance must not
reach its host (design §18.1).

**So you ask your own host, and your operator opens the door for the one
act.** The key is derived from their signing seed, installed on the machine
at launch beside their own, and bound by the machine's `authorized_keys` to
**one program whose vocabulary is written down on the host** (§9, OPS-024).
Their client hands you the private half with the request; **you keep it no
longer than the act** — not in your state, not in your configuration, not
in your backup. An instance seized between two acts holds nothing that
would let it ask its host for anything, which is what makes having the door
at all defensible.

**You reach your host over the loopback you share with it and over nothing
else.** The session is plain ssh to a host key you pin nothing about, which
is a reasonable thing between a container and the machine it is running on
and is not a reasonable thing to anywhere else. An operator whose shell is
elsewhere is told so rather than having their key sent there.

**A node with no way to reach its host installs nothing, and says which
line of its configuration is missing.** That is §9's ordinary capacity
again — *not meeting a package's requirements is ordinary capacity, not a
conformance failure* — and it is the state of every instance launched
before this door existed. What it must not do is fail an install for a
reason it made up.

**Upgrading yourself is an act of the same kind** [author, 2026-11-04].
Your operator does not own the address you answer at, so a new image goes
onto the machine already serving rather than onto a new launch: declare the
act, bring the host key, and ask your host to pull the image first — a pull
that fails changes nothing — then to replace you on it with the same address
and state, putting back what was serving where the replacement will not
start. You may be gone before you can answer, and your page answering again
is the answer.

**The runner is your host's, and you do not rewrite it** [author,
2026-11-16]. It is the limit on what you may ask your host, so a newer one
reaches the machine only signed by your operator's own host key — the one
that opens a shell, which is never handed to you — and the machine checks
that signature, and refuses a runner older than its own or one that does not
parse, before it writes anything. You carry the bytes and cannot forge them.
A machine whose runner predates the check cannot take one, and a relaunch
gives it the current runner. **Your operator is never asked to give one**
[author, 2026-11-17]: their client gives the machine its own before an act
that asks the machine, so this act is not a control on your page.

**Moving to another of your operator's machines is an act of the same kind**
[author, 2026-11-16: *"a deliberate re-homing of the node"*]. Your state and
your packages' blocks go machine to machine in one stream: declare the act,
bring the host key, and ask your host to send you to the address you are given,
**pinned to the host key you are given with it** — the receiving machine's,
minted by your operator's client and handed to that machine at its launch, so
the machine you leave knows before the first byte that what answers is the one
your operator launched. The stream carries your transport key, which is why
nothing unpinned is ever sent to. The receiving machine takes you in place of
the node it was running, on its own image, and keeps what it replaced; the
machine you leave removes you once you have landed and starts you again where
the send failed. You arrive answering to the token you had, so your operator
signs your records for the new address and invites your members there
(`light-client-requirements.md` §4). **A node launched fresh after an outage,
a shutdown or a lost machine needs none of this**: its members accept it
because it is signed by the operator, and its packages are installed anew.

## 10. Role assignment and hosted-session lifecycle

**The node evaluates access and presents the result as a credential**
(`resource-requirements.md` §1). The resource never reads network state.

### 10.1 Membership is the outer gate

**Read authorisation state once per request and decide from that snapshot.** A
membership check, an acknowledgement, a role row and an availability flag read at
four different instants can describe a state that never existed, and the request
either was authorised or was not.

**An in-flight request completes under the state it started with.** A row that
changes mid-request terminates the *session* (§10.5), which stops the next request;
it does not reach into one already running, and a node that tried would be tearing
down work whose result the resource may already have committed.

**Evaluate in the order `wire-format.md` §11 gives**: existence, membership,
acknowledgement, the role row, the carried request's own well-formedness, then
availability. **Existence comes first because membership is owner-relative** — a
keyhash you do not host has no owner, so there is no membership question to ask
about it, and it is answered with the same `refused` either way. **Availability
last is the load-bearing part**: a role-holder learns the service is down, and
someone with no role never does, which keeps operational information about the
owner inside the set entitled to it.

**Answer a member specifically and a stranger opaquely.** The gate has already told
you which you are talking to, so use it: a member lacking a `SubtreeAck`, or whose
role row grants no `connect`, gets the reason (`wire-format.md` §11), because they
can act on it and already hold the topology it describes. **You answer from the row,
not by evaluating a predicate** (§10.2). **A non-member gets `refused` for
everything**, including a resource keyhash that names nothing: otherwise a stranger
enumerates what you host by watching which lookups differ.

**Above the patron level, membership alone does not admit.** A node adopted into
your subtree lands inside your trust horizon automatically, which means **a subordinate
can put strangers inside your gate without asking you**. Require your own
`SubtreeAck` (`wire-format.md` §7.5) before granting such a node access to
resources you host (design §11.2.1).

- **Issue it automatically, under a policy the operator set beforehand.** The
  deliberate human act was the *patron's* adoption; propagation of membership within
  the horizon follows from it (design §11.2.1), and your node acknowledges a new
  member of your subtree without asking you. **The operator's decision is the
  policy**, made once and asynchronously to any traffic it governs — an operator who
  wants to acknowledge nobody, or only some positions, sets that and their node
  applies it. **Do not prompt per adoption.** A node that interrupts its operator
  once per arrival trains them to dismiss the interruption, which is a worse gate
  than the policy they would have written.
- **On accepting another node's `SubtreeAck`, allocate roles as to any subordinate
  in that network position.** That is the default, and it reaches **positional
  grants only.** A resource whose roles are bound to named individuals (`resource-requirements.md` §7.1.2) is
  untouched, since those were decisions about particular people.
- **Accepting one at all is your choice.** The patron's siblings, who hold it, may take one — a
  grandpatron's sibling or the great-grandpatron never holds it (design
  §11.2.1.1) — in place of evaluating a stranger themselves,
  which is the saving it offers. Nothing obliges you, and an operator wanting a
  stricter policy sets one.
- **Treat it as lapsed when the relationship it describes ends**, without waiting
  for a revocation that does not exist. If the acknowledged node's patron departs
  or is disavowed, the acknowledgement described a subtree the node is no longer
  in.
- **It says nothing about identity.** The adoption's signatures carry that. Do not
  let a `SubtreeAck` stand in for evidence about who someone is.


**Current membership in the owner's trust horizon is a precondition for all resource
access.** Every other predicate sits behind it, and no grant of any kind reaches
outside it (`resource-requirements.md` §7.1.1). Departure therefore revokes
everything, uniformly.

### 10.2 Hold a role table; treat predicates as a macro over it

**Materialise role assignments per resource, one row per member of the trust horizon**
(design §11.4). **Authorisation at request time is a lookup**, never a predicate
evaluation; that makes it deterministic, a single table read, and readable by the operator who
configured it. **A row carries at most 64 roles**
(`resource-requirements.md` §3); refuse to materialise one wider [2026-09-02] —
the operator hears about it at configuration time, never a requester at request
time.

**Re-evaluate predicates at four moments, none of them a request**: when an
operator is configuring roles; in a background pass when a node enters or leaves
the horizon; when evidence about a standing member arrives, since the span is
narrow enough that re-scoring on events is affordable (design §11.4); and
periodically for time-dependent predicates, whose values move with time alone —
a scheduled whole-table pass, not a continuous recomputation. A new member is
scored against standing predicates and given rows; a departing one has theirs
removed. **The table is current state, and no history of its rows is kept**
[author, 2026-09-18]: a row replaced is gone, and what a member's roles used to be is a classification
history no lookup needs, the time axis C22's matrix would otherwise gain
(design §19.8).

**Scoring the changed member alone is correct for every predicate class but two,
and both are rank predicates.** A *relative* rank predicate (a percentile, a
median, any quantile) has a cutoff that is a fraction of the population, so a
membership change moves it for **every** row rather than for the entrant. An
*absolute* rank predicate — *my ten most trusted* — has a fixed cutoff and a
contested last place, so an entrant scoring above the line **displaces whoever
held it**, and that member's row changes without that member changing
(`resource-requirements.md` §7.2.1). Re-score the whole table for a relative rank
and at least the displaced row for an absolute one; the changed member alone is
enough for the rest. An implementation that treats them alike
leaves rows stale in both directions: granting where the line has since risen, and
withholding where it has fallen.

**A table change is what terminates sessions** (§10.5 below), not a predicate change
in the abstract. The row moved or it did not.

**Your predicate language is yours, and so is the table.** Neither crosses the wire
and no other party evaluates either — **the network never sees a role**. The user
sees theirs only as the resource's interface reflects it.

**The one contract that must be stable is node-to-resource**: principal, roles,
audience, session (`resource-requirements.md` §2). It must be **legible to any
implementation**, so a package reads the same credential wherever it runs; that is
portability, not interoperability, and it binds you to the packages you host rather
than to another node.

**Mint the session identifier per resource, not per connection.** One caller
reaching three resources over one session gets three identifiers. A single identifier
shared across them would re-link that caller between resources and undo what the
pairwise principal was derived to separate (design §11.0.2) —
`resource-requirements.md` §3 states the resource-facing half.


### 10.3 Predicates

Assignment is by predicate over topology and archive data the node already holds.
Affordances the UI must offer:

- All direct clients
- All clients and grand-clients
- Nodes at a given relative tier
- Nodes above a trust rank
- Nodes joined before a date
- **Named individuals**, inside the membership gate; and on any grant, an expiry or
  none, after which its rows go on the periodic pass (§10.2) with no message
  having arrived (`resource-requirements.md` §7.1.2)

**Trust thresholds are expressed as rank or percentile, never raw score.** A raw
threshold is denominated in units meaningful only within one metric family, so
switching families silently changes who has access, which is not what the
operator intended when they changed metrics (`resource-requirements.md` §7.2).
**Prefer an absolute rank to a quantile** where the operator's intent is absolute:
*"my ten most trusted"* survives a metric change exactly as well as *"top 20%"* and
depends on nobody but the member and those above them, whereas a quantile's line
moves with the size of the org (`resource-requirements.md` §7.2.1).

### 10.4 Templates

**Because every patron becomes an operator, administration must be nearly
automatic** or the federation pattern does not happen
(`resource-requirements.md` §4.1).

- **Templates ship with the package.** The author knows what "typical" means for
  their application.
- **Templates are expressed in the predicate language**, not as opaque
  configuration, so an operator can see what a one-click choice grants **before
  the click, in the vocabulary they use elsewhere.**
- **A permission default is a security decision**, and the package author's
  incentive runs toward breadth. Shrink-wrapping means trusting the author's
  judgment about access, not merely their code.

### 10.5 Terminate hosted sessions when a principal's roles change

**When a principal's authorisation state changes for any reason, end the affected
sessions rather than notifying the relying party.** Departure, disavowal, a
predicate ceasing to match, an operator revoking a grant, the cause does not
matter, and enumerating causes would mean missing one. Present encoding: drop that
principal's sessions to hosted resources, and **the session dropped is the
resource-facing one** [2026-09-02]. A hosted session is the node-held identifier
under which the resource sees a principal's requests
(`resource-requirements.md` §2), not the caller's rhtn/1 transport session,
which may be carrying sessions to other resources and control traffic besides.
Ending it means retiring the identifier, so the caller's next request to that
resource is evaluated afresh and, where it still passes, arrives under a new
identifier —
which is how the resource observes the change, since there is no teardown
message on the hosting path. The transport session is untouched: an
authorisation change at one resource is not a connectivity event. If the roles
are gone, so is the access. **A request already in flight is not reached into**
(§10.1): the identifier is retired for what comes next rather than withdrawn from
underneath work the resource may already have committed.

**This is local behaviour, not a network promise.** No protocol rule compels it and
none could: the network cannot reach into an operator's node. **For sessions this
node holds it is nonetheless mandatory conduct**: the node is already the party
holding and dropping them, and nothing is gained by making the drop optional
[author, 2026-09-02].

**Termination requires no protocol, no acknowledgement, no latency budget and no
rule for in-flight requests, which is why it is preferred here.** Telling a resource that a principal's roles changed would require a
notification protocol, an acknowledgement, a latency budget, and a definition of
what happens to a request already in flight. Dropping the session needs none of
that: **role changes are enforced by reconnection**, so there is no mid-session
mutation, no partial-privilege state, and no request that begins under one role and
ends under another.

The resource's only obligation is to tolerate a session ending at any time, which
any network service must regardless.

**Brokered resources are outside this** (design §11.2). A non-intermediated
connection cannot be relied on to drop: the node can drop its own leg, but the
client-to-service session is one it never held, so enforcement there is at
establishment, and an existing session continues on the service's terms.
**Say that to the operator where they bind one** [author, 2026-11-05], with what
closing it would take: a session to a third-party service may have to be ended
with that service rather than here, and an operator who revoked a membership and
believed it finished is the party that costs. **To the operator and not to the
member**: ending a session protects the resource from the person rather than the
person from anything, so a member who keeps access they were not cut off from has
nothing to act on (`light-client-requirements.md` §8).

### 10.6 Show the hosting model when binding a resource

**Display whether a resource is hosted here or brokered to an external service.**
It follows from where the resource runs, so nothing needs declaring.

It matters because revocation differs: a hosted package's session terminates at
this node, while an external service continues on its own terms. **That is a
property of the service the operator chose, not a shortfall here.** The operator
should simply know which they are getting.

### 10.7 What accessing users see

- **The roles they hold on each resource.** Not the predicates that granted them,
  which are the operator's business.
- Without this, a user cannot distinguish *denied by policy* from *broken*, and
  will not know that departing a patron cost them access.

---

## 11. Catalog

**Answer catalog queries; do not propagate entries** (design §11.5). A node in your
horizon asks what you have; you return the eligible entries you **hold** — your
own and those registered with you, since ownership decides who signs an entry,
not who answers for it (design §11.5), and that asker may see. Nothing floods, nothing is replicated, and nothing needs invalidating.

- **Accept registrations only from the owner's own session** (`wire-format.md`
  §6, request type 7). An entry is owner-signed and therefore relayable by
  anyone, so accepting one from any peer means accepting a **replayed earlier
  envelope**, and because you keep whichever you applied last, that silently
  reverts the owner's current entry. Possession of a signed entry is not
  authority to install it — only the owner's live authenticated channel is. The
  check is free: the owner is attached to you and the handshake already named it.
- **The requested `discover_scope` is a request.** You compose the answer, so you
  may narrow it or ignore it, and the owner cannot check. An owner who delegates
  hosting delegates this, and should be told so rather than discovering it.
- **Filter at answer time.** `discover_scope` is your local rule for which entries
  go to which asker. **It never leaves your node** — receiving an entry is what
  qualifying looks like, and a field carrying it would tell the asker how they were
  selected.
- **Hold one current entry per resource, whoever owns it.** A `ResourceRequest`
  names the resource and nothing else (`wire-format.md` §11), so if you served two
  claims for one keyhash you would have nothing to pick between them with, and
  picking wrong applies one owner's membership and roles to another owner's backend.
  **Refuse a registration for a keyhash you already serve under a different owner.**
- **Re-registering by the same owner replaces the entry, and the old one is gone.**
  **A registration is not archived** (design §10, `wire-format.md` §6.5): the archive
  advances on adoption, departure, disavowal, peering and presence, and this is none
  of them. Keep a live table of what you currently serve and answer from it. **Do
  not retain superseded registrations**; nobody needs a record of a resource its
  owner no longer runs, and keeping one turns a withdrawal into something a later
  reader can still find.
- **Withdrawal is not a propagated message.** Stop returning the entry and the next
  query gets the truth; there are no copies to invalidate, because you never sent
  any that claimed to be authoritative. **An owner who is not you still has to ask**,
  and does so by re-registering the resource with a requested `discover_scope` of
  self, which no asker but the owner satisfies. What is left is your state to keep
  or drop.
- **A cached answer is the asker's business.** It was true when given, and nothing
  grants access on the strength of it — access is decided by the owner at request
  time (§10.1).
- **Return the owner's signature unchanged, and add none of your own.** An entry is
  signed once at registration and that signature is reused for every answer
  (`wire-format.md` §6.7). It keeps the entry attributable **to its owner** wherever
  it travels; a per-answer signature from you would make one entry's bytes differ
  between askers and would attribute the claim to the wrong party.

---

## 12. What a user can learn about a gateway before using one

- **The declaration reaches them before any connection, and it is a claim**
  (design §11.5, P24). A signed catalog entry carries the owner's declared
  `data_practice` and an in-scope user reads it at catalog lookup, which
  precedes connecting; what the declaration is worth is what design §1.1
  prices — nothing here can enforce it. **A user outside the entry's
  `discover_scope` sees no entry at all**, so the question of evaluating that
  operator does not arise for them: they cannot reach the resource either.

---

## 13. The subnet's board

- **Carry your subnet's board** (design §14.4; `wire-format.md` §10.3)
  [author, 2026-11-23]. Every node serving a subnet does, for every member it
  serves, with no grant, no role and no catalog entry: a position in the
  subnet is the whole of the gate.
- **Read a post's two counts and nothing else of it.** Do not parse, index,
  render or log what you carry. A board is the one thing you hold that you
  could read, and design §18.1 says what that is worth to whoever is beneath
  you; what you can promise is that your own software does not.
- **Lower a member's upward count to what they have earned before you do
  anything else with their post** (design §14.4), from your downline table
  (§4.1): two, plus the depth of their node-running downline. Lower it; do not
  refuse the post. **Send the count you carried it with on every frame you
  send for it** [author, 2026-11-24], to the nodes above and below and to
  every member you deliver it to, the writer among them
  (`wire-format.md` §10.3).
- **Carry on, unchanged, the count a post arrives with from another node**,
  keep it with the post, and give it with the post to a member asking for
  what it missed.
- **Work out who a post goes to from your downline, and keep that worked out**
  [author, 2026-11-18]: the three lists of `wire-format.md` §10.3, redone when
  an adoption, an ending, or a node launched changes your downline,
  and not per post.
- **Deliver a post once to each session of each member you serve in its band,
  and carry no post twice** (`wire-format.md` §10.3).
- **Keep what you carry in a queue bounded by storage, oldest out first, with
  no time limit** [author, 2026-11-18]: 100 MB as shipped and yours to set,
  counted as §2 counts a mailbox, in the blocks it occupies. Number each post
  as you store it, from a counter you keep across a restart and never reuse.
  **What falls out is removed as §2 removes a message**, leaving nothing
  recoverable.
- **Answer a member's asking for what it missed with the posts in its own
  band and no others**, and refuse an asker with no session attached to you
  (`wire-format.md` §10.3).
- **Carry a sibling's member attached to you in failover as far as you can**
  [author, 2026-11-24] (`wire-format.md` §10.3): what reaches you from above
  that would have reached them at their own node, and their own posts sent on
  upstream. You promise them nothing, and you do not hold a queue on their
  node's behalf (§2).
