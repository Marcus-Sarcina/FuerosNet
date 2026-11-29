# Bringing the models up to the documents

**Why this file.** [author, 2026-11-29]: "Are the models fully caught up ... If
they are not, please do so to address the reviewer's finding." They were not:
only the seal had been added. Six read-only audits said, rule by rule, what the
documents no longer specify as modelled; their findings are in
`Robot/review-tracking.md` under "Models audit". **An audit's item is a claim
until it is read against the text here**: the column says which have been.

Each theory edit makes its stored result stale, so a batch ends with
`models/run-all.sh` (about 25 minutes) and then the gate.

| # | Item | Checked against the text | State |
|---|---|---|---|
| 1 | `local/exchange`: my comment of `151ca898` says the secrecy lemma is what a device credential's secrets rest on; it is the capture key (`wire-format.md` §14.3.2). `PrekeyHandover` and `ProximityOutcomes` are gone; "six anchored messages" is four; the "authentic, and public ... `Out`" comment contradicts the rules | the comment: yes | done, proves (7 lemmas, 3 s) |
| 2 | `wire-only/recovery`: former patron ≠ node (`wire-format.md` §4.1), a check, a lemma, a mutation | yes | done: verified in 2 steps, the mutant falsifies in 9 |
| 3 | Stale citations, wording and counts in every theory's comments and in `models/README.md` (lists in the audits) | no | open |
| 4 | `wire-only/query`: header and README name `a_querier_the_bytes_do_not_authenticate_can_ask`, which is in no file | no | done: the lemma added, verifies |
| 5 | `wire-only/ceremony`: the witnessless normal record [2026-10-19]; the cross-subtype lemma returns | yes (`wire-format.md` §3.2, `network-design.md` §13.2) | done: 8 lemmas in 165 s; the mutant falsifies in 15 steps. The ceremony id is fresh-sorted in the two new rules that take it from the network, since right-nested tuples made a witnessed body pass as an unwitnessed one |
| 6 | `wire-only/currency`: signed under the node's delegated key with the `Delegation` beside it (`wire-format.md` §7.1 field 8); field 2 "never a redirect"; a fork across two issuers | field 8 and "never a redirect": yes (`wire-format.md` §7.1); the rest: no | done for field 8: `Delegate_To_A_Node_Key`, two acceptance rules, `Take_Node_Key`, the delegation lemma (74 steps) and its mutant (12 steps); 8 lemmas in 88 s. The fork across issuers is stated, not shown (its exists-trace did not end in 300 s). Point a still open |
| 7 | `compliant/attach`: delivery not consumed once (`network-design.md` §14.1.6) [2026-11-19]; failover to the node above; the resumption-ticket clamp | delivery: yes (`network-design.md` §14.1.6); the rest: no | delivery done (`!Queued`; 11 lemmas in 6 s). The node-above failover and the ticket clamp not started |
| 8 | `tla/PartitionMerge`: departures by series, the record in force, adoption with no live link; disavowal and removal without a transaction | no | open |
| 9 | New theory, `local/device-session`: the one-code device session [2026-11-18], which carries the identity's encryption secrets | yes (`wire-format.md` §14.3.3, read in full) | done: `models/tamarin/local/device-session.spthy`, 7 lemmas in 4 s, the mutant falsifies in 11 steps; the secrecy lemma is of SOME session, its narrower first form having been falsified (one identity, two pairings); in `run-all.sh` |
| 10 | `tla/SupersessionDiscipline`: "A series reissue is not kept" [2026-11-25] against the held chain | no | open |
| 11 | Scope judgements: attach's introduction bind, `AttachAck` field 7, `Reopen`; the transfer's obligations in `compliant/`; rotation order; CycleDetection's node-actual memo; the dataset pairing | no | open |

**For the author, each to be verified first and raised one at a time:**

| | Point | Verified |
|---|---|---|
| a | The currency model's premise that a relying party checks the issuer's role against its own records has no sentence behind it (`wire-format.md` §7.1 says the relying party "sits beyond the issuer's horizon by construction"); `tla/IssuerAuthorisation` rests on the same | yes, read 2026-11-29: `wire-format.md` §7.1 and `light-client-requirements.md` §4 say to verify the signature and the delegation against "the issuer whose material you hold" and say nothing of which issuers a party accepts for a subject; the fallback query is "addressed using the anchor and path the introduction already carries" |
| b | `network-design.md` ~:2983 and `wire-format.md` ~:794 may carry the nomination direction from before 2026-10-19 | no |
| c | `wire-format.md` §14.3.3: the camera-form `DeviceCredential` held the decapsulation seed with no sealing specified | **decided 2026-11-29: "Withdraw the two-message form"**; done in `wire-format.md` §14.2 and `wire-format.md` §14.3.3 and NET-035 |
| d | `infra-client-requirements.md` ~:129 lists a "down-line" issuance path `network-design.md` §12.6.5.1 does not have | no |
| e | `wire-format.md` ~:5304 "the disavowal that answers it" against `wire-format.md` ~:5447 "A removal is not a disavowal" | no |
| f | `wire-format.md` §7.1, near its end: "the staple decides which key a caller addresses, never what it may do", against the same section's "Field 2 is what the issuer vouches is live, not an authority to select a key ... never a redirect" [author, 2026-09-18] | yes, both sentences read 2026-11-29 |

**Held in the tree for the first commit of this work**: the design sentence on a
signing key taken (`network-design.md` §14.2.4.4), in the tree and the worktree `wt`, pins
regenerated.
