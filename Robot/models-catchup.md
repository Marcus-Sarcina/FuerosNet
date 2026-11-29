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
| 5 | `wire-only/ceremony`: the witnessless normal record [2026-10-19]; the cross-subtype lemma returns | no | open |
| 6 | `wire-only/currency`: signed under the node's delegated key with the `Delegation` beside it (`wire-format.md` §7.1 field 8); field 2 "never a redirect"; a fork across two issuers | no | open |
| 7 | `compliant/attach`: delivery not consumed once (`network-design.md` §14.1.6) [2026-11-19]; failover to the node above; the resumption-ticket clamp | no | open |
| 8 | `tla/PartitionMerge`: departures by series, the record in force, adoption with no live link; disavowal and removal without a transaction | no | open |
| 9 | New theory, `local/device-session`: the one-code device session [2026-11-18], which carries the identity's encryption secrets | no | open |
| 10 | `tla/SupersessionDiscipline`: "A series reissue is not kept" [2026-11-25] against the held chain | no | open |
| 11 | Scope judgements: attach's introduction bind, `AttachAck` field 7, `Reopen`; the transfer's obligations in `compliant/`; rotation order; CycleDetection's node-actual memo; the dataset pairing | no | open |

**For the author, each to be verified first and raised one at a time:**

| | Point | Verified |
|---|---|---|
| a | The currency model's premise that a relying party checks the issuer's role against its own records has no sentence behind it (`wire-format.md` §7.1 says the relying party "sits beyond the issuer's horizon by construction"); `tla/IssuerAuthorisation` rests on the same | no |
| b | `network-design.md` ~:2983 and `wire-format.md` ~:794 may carry the nomination direction from before 2026-10-19 | no |
| c | `wire-format.md` §14.3.3: the camera-form `DeviceCredential` holds the decapsulation seed with no sealing specified | no |
| d | `infra-client-requirements.md` ~:129 lists a "down-line" issuance path `network-design.md` §12.6.5.1 does not have | no |
| e | `wire-format.md` ~:5304 "the disavowal that answers it" against `wire-format.md` ~:5447 "A removal is not a disavowal" | no |

**Held in the tree for the first commit of this work**: the design sentence on a
signing key taken (`network-design.md` §14.2.4.4), in the tree and the worktree `wt`, pins
regenerated.
