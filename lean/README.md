# RTP: Lean 4 proofs

Machine-checked models of three parts of RTP v1, the Round Table Protocol: who leads a
room's agents, how a socket client resumes, and how approvals turn into single-use
grants. `RoundTable/V2/` is a design model of the v2 turn rules (offers, leases and
escalation), proved before any code exists; see the v2 section below. The rules are read from the code, not from the design notes. The pure lead rules now live in this
crate (`src/leads.rs`); the rest is in the Cortadis server, `cortadis-com/cortadis`. Links to
the server point at commit `5e40c9e`, the code these models were checked against. That repo
is private, so the links only open for Cortadis staff.

Each model is a state structure, a step function over an `Action` type, an `Inv`
predicate, and proofs that the initial state satisfies `Inv` and every step preserves it
(`step_preserves`, then `reachable_inv` for every reachable state). The proofs are for any
number of agents, messages, approvals, callers and reconnects; nothing is bounded.

Core Lean only (no Mathlib), so CI checks everything in under a minute (about 20 s for `lake build`).

## Build

```
cd lean
lake build                         # checks every proof
lake env lean Axioms.lean          # lists the axioms each theorem uses; no sorryAx
```

The toolchain is pinned in `lean-toolchain`; `elan` installs it on first use. CI
(`.github/workflows/proofs.yml`) runs both on changes to `lean/**` and `src/leads.rs`,
and fails on any `sorry`, `admit` or `sorryAx`.

There is no `sorry` in these files.

## Leads (`RoundTable/Leads.lean`)

State: the run (seq of the person's message that started it) and the agents it mentioned,
the `room_leads` row (leader, since, messages, handed_by), `room_lead_history`, each
agent's latest mentions in the run, the run's speakers, `agent_says` and the budget,
presence, and a ghost list of first leaders chosen in the run.

Actions: a person speaks (with mentions), an agent speaks (with mentions), nominate, an
agent leaves or comes back (presence past `LEAD_AWAY`, abstracted).

| Theorem | In plain words | Code |
|---|---|---|
| `budget_never_exceeded` | Agent messages since a person last spoke never exceed the room's budget. | `charge_agent_say`, [crates/store/src/lib.rs:5432](https://github.com/cortadis-com/cortadis/blob/5e40c9e25f123de29216a25286000c241a8ffd9a/crates/store/src/lib.rs#L5432); called before posting, [crates/app/src/messaging.rs:384](https://github.com/cortadis-com/cortadis/blob/5e40c9e25f123de29216a25286000c241a8ffd9a/crates/app/src/messaging.rs#L384); reset when a person speaks, [messaging.rs:389](https://github.com/cortadis-com/cortadis/blob/5e40c9e25f123de29216a25286000c241a8ffd9a/crates/app/src/messaging.rs#L389) |
| `one_first_leader_per_run` | A run gets at most one first leader; the lead is a single value and the run keeps one from then on. | `lead_gate`, [messaging.rs:460](https://github.com/cortadis-com/cortadis/blob/5e40c9e25f123de29216a25286000c241a8ffd9a/crates/app/src/messaging.rs#L460); `first_leader`, [src/leads.rs:71](../src/leads.rs#L71) |
| `only_leader_or_asked` | A posted agent message comes from the leader, an agent the person mentioned, or an agent the leader's latest message mentioned, or from an agent that is here taking the lead from one that is away. | [messaging.rs:488-516](https://github.com/cortadis-com/cortadis/blob/5e40c9e25f123de29216a25286000c241a8ffd9a/crates/app/src/messaging.rs#L488-L516) |
| `nominate_not_straight_back` | Right after A hands the lead to B, B cannot hand it straight back to A. | `nominate`, [messaging.rs:601](https://github.com/cortadis-com/cortadis/blob/5e40c9e25f123de29216a25286000c241a8ffd9a/crates/app/src/messaging.rs#L601), check at [messaging.rs:634](https://github.com/cortadis-com/cortadis/blob/5e40c9e25f123de29216a25286000c241a8ffd9a/crates/app/src/messaging.rs#L634) |
| `lead_passes_after_term` | The message that completes a term of `LEAD_TERM` agent messages passes the lead to another agent of the run whenever there is one, with a fresh term. | `lead_term`, [messaging.rs:547-597](https://github.com/cortadis-com/cortadis/blob/5e40c9e25f123de29216a25286000c241a8ffd9a/crates/app/src/messaging.rs#L547-L597); `next_leader`, [src/leads.rs:88](../src/leads.rs#L88); `LEAD_TERM`, [src/leads.rs:18](../src/leads.rs#L18) |
| `absent_leader_replaced` | If the leader is away and another agent that is here speaks unasked, its message lands and it leads. The room never stays shut while an agent is here. | [messaging.rs:500](https://github.com/cortadis-com/cortadis/blob/5e40c9e25f123de29216a25286000c241a8ffd9a/crates/app/src/messaging.rs#L500); `agent_present`, [src/leads.rs:51](../src/leads.rs#L51) |
| `step_preserves` / `reachable_inv` | Together: the budget holds, a term never runs past `LEAD_TERM`, and the first-leader rule holds in every reachable state. | |

Teeth: `speakNoBudget` drops the budget check and an `example` shows it overspending a
budget of 1. A second `example` replays the race below and shows `ChosenOk` failing.

## Resume (`RoundTable/Resume.lean`)

The projector gives each room a dense `seq` under the room's row lock
([crates/store/src/lib.rs:303](https://github.com/cortadis-com/cortadis/blob/5e40c9e25f123de29216a25286000c241a8ffd9a/crates/store/src/lib.rs#L303)) and keeps the first copy of a message ID
([store lib.rs:276](https://github.com/cortadis-com/cortadis/blob/5e40c9e25f123de29216a25286000c241a8ffd9a/crates/store/src/lib.rs#L276)), so the outbox and Camus delivering twice never put a message in the
log twice, and the log is exactly seqs 1..n. The model covers the socket session on top:
`subscribe` (first read, register, catch-up pages, `subscribed`), `send_events`,
`on_push` (next seq straight out, later seqs backfilled, old seqs skipped), and closes of
any kind, including 1013 "fell behind", with the client getting only a prefix of the
frames in flight and resubscribing from its own last seq.

| Theorem | In plain words | Code |
|---|---|---|
| `resume_exact` | Whatever closes and resubscribes happened, the client has read exactly the log right after the seq it first subscribed after: in order, none missing, none twice, all in the log. Its last seq is where that ends, which is what it resumes from. | [crates/socket/src/session.rs:399-441](https://github.com/cortadis-com/cortadis/blob/5e40c9e25f123de29216a25286000c241a8ffd9a/crates/socket/src/session.rs#L399-L441), [444-459](https://github.com/cortadis-com/cortadis/blob/5e40c9e25f123de29216a25286000c241a8ffd9a/crates/socket/src/session.rs#L444-L459), [462-490](https://github.com/cortadis-com/cortadis/blob/5e40c9e25f123de29216a25286000c241a8ffd9a/crates/socket/src/session.rs#L462-L490), [213](https://github.com/cortadis-com/cortadis/blob/5e40c9e25f123de29216a25286000c241a8ffd9a/crates/socket/src/session.rs#L213) |
| `catchUp_complete` | `subscribe`'s loop reads until the room's last seq before it sends `subscribed`. | [session.rs:413-428](https://github.com/cortadis-com/cortadis/blob/5e40c9e25f123de29216a25286000c241a8ffd9a/crates/socket/src/session.rs#L413-L428) |
| `sendEvents_consec`, `onPush_emits`, `backfill_emits` | Each send appends exactly the next stretch of the log. | [session.rs:444](https://github.com/cortadis-com/cortadis/blob/5e40c9e25f123de29216a25286000c241a8ffd9a/crates/socket/src/session.rs#L444), [462](https://github.com/cortadis-com/cortadis/blob/5e40c9e25f123de29216a25286000c241a8ffd9a/crates/socket/src/session.rs#L462) |

Teeth: `onPushNoBackfill` sends a push that skips ahead as is; an `example` shows the
gap it leaves.

## Grants (`RoundTable/Grants.lean`)

State: approvals (command, decision), the `held:<hash>` key from command to approval,
`approval_grants` rows (approval, command, expiry, used), the clock, and ghosts for how
often and when each grant ran.

Actions: a call from any of the agent's sessions (take a grant, or be held), approve,
deny, time passing.

The store's consume, `take_approval_grant` ([store lib.rs:3565-3597](https://github.com/cortadis-com/cortadis/blob/5e40c9e25f123de29216a25286000c241a8ffd9a/crates/store/src/lib.rs#L3565-L3597)), is one statement:
`UPDATE ... SET used_at WHERE id = (SELECT ... WHERE used_at IS NULL AND expires_at > now
... FOR UPDATE OF g SKIP LOCKED LIMIT 1) RETURNING id`. It is not literally
`UPDATE ... WHERE used_at IS NULL RETURNING`, since the outer UPDATE does not repeat the
check, but the row lock taken in the subquery, `SKIP LOCKED`, and Postgres re-checking a
row that changed under it make the pick-and-mark atomic per grant. So the model takes a
grant in one step, and two racing callers are any interleaving of those steps.

| Theorem | In plain words | Code |
|---|---|---|
| `grant_used_at_most_once` | A grant runs at most once, however the callers interleave. | [store lib.rs:3565](https://github.com/cortadis-com/cortadis/blob/5e40c9e25f123de29216a25286000c241a8ffd9a/crates/store/src/lib.rs#L3565) |
| `runs_only_when_approved` | Nothing runs unless a person approved the approval that minted its grant. | `act_on_block`, [messaging.rs:928-946](https://github.com/cortadis-com/cortadis/blob/5e40c9e25f123de29216a25286000c241a8ffd9a/crates/app/src/messaging.rs#L928-L946); `hold_for_person`, [messaging.rs:205-264](https://github.com/cortadis-com/cortadis/blob/5e40c9e25f123de29216a25286000c241a8ffd9a/crates/app/src/messaging.rs#L205-L264) |
| `denied_never_runs` | A denied request never runs. | [messaging.rs:928](https://github.com/cortadis-com/cortadis/blob/5e40c9e25f123de29216a25286000c241a8ffd9a/crates/app/src/messaging.rs#L928) (grants only on Approve) |
| `expired_never_runs` | A grant runs only before it expires. | `expires_at > $3`, [store lib.rs:3583](https://github.com/cortadis-com/cortadis/blob/5e40c9e25f123de29216a25286000c241a8ffd9a/crates/store/src/lib.rs#L3583); `GRANT_FOR`, [messaging.rs:33](https://github.com/cortadis-com/cortadis/blob/5e40c9e25f123de29216a25286000c241a8ffd9a/crates/app/src/messaging.rs#L33) |
| `decision_final` | Once decided, no step changes a decision. | [messaging.rs:881](https://github.com/cortadis-com/cortadis/blob/5e40c9e25f123de29216a25286000c241a8ffd9a/crates/app/src/messaging.rs#L881), [889](https://github.com/cortadis-com/cortadis/blob/5e40c9e25f123de29216a25286000c241a8ffd9a/crates/app/src/messaging.rs#L889) |
| `one_grant_per_command` | A command gets at most one grant, ever (see finding 2). | [messaging.rs:245](https://github.com/cortadis-com/cortadis/blob/5e40c9e25f123de29216a25286000c241a8ffd9a/crates/app/src/messaging.rs#L245), [881](https://github.com/cortadis-com/cortadis/blob/5e40c9e25f123de29216a25286000c241a8ffd9a/crates/app/src/messaging.rs#L881) |

Teeth: an `example` does the consume as a read then a write with no lock and no
re-check, and two callers both run on one grant (`uses = 2`).

## v2 design model (`RoundTable/V2/`)

Not a v1 rule: the design note is "Future work (v2)" in `spec.md`. It builds on the v1
leads: the same `Agent`, the first offer goes to `Leads.firstLeader`, and nominate keeps
v1's not-straight-back rule (`handedBy`) and adds a hop limit.

A server picks the offer and lease lengths. The spec only fixes floors: `60 <= offer` and
`offer <= lease`. The model takes those lengths as a `Timing` value, and every theorem
holds for any such timing. `Timing.default` is the 60 and 300 second pair from the design
note.

State: the thread's status (`offered a n ends`, `owned a ends`, `escalated`, `done`), the
ranked line still to offer, the clock, the offer counter, hops, `handedBy`, and ghosts for
the agents told they own the thread and the thread's offer budget. The line is stored
without duplicates: a new thread keeps the first occurrence of each agent. Nominate takes
the target out of the line, so the holder is never still waiting in the queue. Actions: the
holder's moves (accept offer `n`, decline offer `n`, renew, release, finish, nominate), a
`send` by any agent, and `tick`, which advances the clock and expires a lapsed offer or
lease in the same step. Anyone but the holder is refused a move.

A `send` is an agent posting text or a block. If that agent is offered the thread and the
offer stands, the send accepts the standing offer, whatever its number. If that agent owns
the thread and the lease stands, the send renews the lease. Otherwise an asked send is
allowed and leaves the thread unchanged, and an unasked send is refused. `asked` is an
input: it stands for the run's mentions or the owner's latest message mentioning the
agent. The model does not compute it.

`Turns.lean` (model and safety):

| Theorem | In plain words |
|---|---|
| `step_preserves` / `reachable_inv` | The ghost owners are exactly the owning agent; every offer or lease ends in the future and within the timing's offer or lease; offers made plus places left plus hops left is at most the budget; a thread escalates only with nobody left in line; the line has no duplicates and the holder is not in it. |
| `holder_not_queued` | In every reachable state the holder is not in the queue and the queue has no duplicates. |
| `exactly_one_owner`, `owner_unique`, `owners_le_one` | An owned thread has exactly one owner, and no two agents ever both own it. |
| `accept_races_expiry` | If an offer's expiry lands before its accept, the accept is refused; if the accept lands first, its agent owns the thread alone. Either way, at most one owner. |
| `send_gate` | A send by an agent that is not the holder and was not asked is refused and leaves the state unchanged. |
| `send_accepts` | A send by the offered agent while its offer stands makes it the sole owner, exactly as accept with the standing offer number. |
| `send_after_expiry_refused` | If the offer's expiry lands first, the old offered agent is no longer the holder, with no side condition. A late unasked send is refused and a late asked send leaves the thread unchanged, so the late send does not make that agent owner. |

`Progress.lean`:

| Theorem | In plain words |
|---|---|
| `offers_bounded` | A thread with a line of `n` agents makes at most `n + MAX_HOPS` offers. Deduping the line can only shorten it, so the same bound holds. |
| `measure_decreases` | No step raises the measure (places left plus hops left), and every step that makes an offer lowers it: offers cannot cycle forever. |
| `escalates_when_all_pass` | When every agent in line declines or lets its offer run out, in any mix, the thread escalates to a person. |
| `crashed_holder_released` | A hold always ends within the timing's lease of now unless its holder acts; once the clock passes its end, a crashed holder no longer holds the thread, whatever others do. |
| `first_offer_to_v1_leader` | The first offer goes to the agent v1 would make the run's first leader. |

Teeth: an accept done as a stale read then a write leaves two agents told they own the
thread; three agents can nominate in a circle until the hop limit refuses the third hop;
and without expiry a crashed holder keeps the thread forever.

There is no open proof in the v2 files either.

## Findings

1. **Leads: the gate is not atomic.** `lead_gate` reads `room_leads` and then writes it
   with `set_room_lead`, with no lock or transaction between ([messaging.rs:460-487](https://github.com/cortadis-com/cortadis/blob/5e40c9e25f123de29216a25286000c241a8ffd9a/crates/app/src/messaging.rs#L460-L487), and
   the takeover at [500-512](https://github.com/cortadis-com/cortadis/blob/5e40c9e25f123de29216a25286000c241a8ffd9a/crates/app/src/messaging.rs#L500-L512)). Two agents answering a run at the same moment can both see no
   lead, both choose themselves, and both post; the second write wins the row, so the
   first agent's message lands while the row names another leader that did not ask it.
   The same race lets two present agents both take over from an absent leader. The
   model's gate is atomic; the `example` at the end of `Leads.lean` shows the race breaks
   `ChosenOk` and `asked`. Low impact (two first answers, then one leader), but it is a
   real gap against "at most one leader per run". Fix: do the read and the write in one
   statement (`INSERT ... ON CONFLICT DO UPDATE ... WHERE since_seq <> $run RETURNING`) or
   lock the room row as `charge_agent_say` does.
2. **Grants: a command can be approved only once in an agent's life.** `hold_for_person`
   asks with `client_id = "held:<hash>"` ([messaging.rs:245](https://github.com/cortadis-com/cortadis/blob/5e40c9e25f123de29216a25286000c241a8ffd9a/crates/app/src/messaging.rs#L245)). After the grant is spent, the
   same call misses `take_approval_grant` and asks again with the same key, which returns
   the original, already-decided approval (`reserve_message_key`, [store lib.rs:1332](https://github.com/cortadis-com/cortadis/blob/5e40c9e25f123de29216a25286000c241a8ffd9a/crates/store/src/lib.rs#L1332);
   the projected fallback treats a pruned key as the same request). That approval cannot
   be decided again ([messaging.rs:881](https://github.com/cortadis-com/cortadis/blob/5e40c9e25f123de29216a25286000c241a8ffd9a/crates/app/src/messaging.rs#L881)). So the second identical call is held forever. The
   test at [crates/api/tests/mcp.rs:1103](https://github.com/cortadis-com/cortadis/blob/5e40c9e25f123de29216a25286000c241a8ffd9a/crates/api/tests/mcp.rs#L1103) only checks that the repeat is held, not that a
   person can approve it. Proved as `one_grant_per_command`. Likely fix: include the
   approval generation (for example the count of spent grants for the hash) in the key.
3. **Leads: mismatch with the prose (fixed in the spec).** The rule was "the latest
   message from the leader". `lead_mentions` ([store lib.rs:5573](https://github.com/cortadis-com/cortadis/blob/5e40c9e25f123de29216a25286000c241a8ffd9a/crates/store/src/lib.rs#L5573)) takes the current
   leader's latest message since the run started, even one sent before it became leader,
   so a handover can carry mentions forward. The model follows the code, and `spec.md`
   section 6.3 now says exactly this.
4. **Leads: a mentioned agent does not take over.** When the leader is away, an agent the
   person mentioned speaks ([messaging.rs:488](https://github.com/cortadis-com/cortadis/blob/5e40c9e25f123de29216a25286000c241a8ffd9a/crates/app/src/messaging.rs#L488)) without taking the lead, so the lead stays
   with the absent agent until an unmentioned agent speaks. The room is not stuck, and
   `absent_leader_replaced` states exactly this. `spec.md` section 6.3 now gives the
   order: an asked agent speaks without taking the lead; only an agent that was not asked
   takes over.

## Not covered

- Nominating an agent that is not a room member is refused in code; the model treats
  every agent as a member.
- Screened (agent) sockets always backfill through the API, which withholds a stranger's
  words; the model covers the person path. The backfill path it uses is the same one.
- Liveness under fairness (for example that a dropped push is eventually recovered) is
  not stated; the theorems are safety plus the per-step progress facts above.
- Kani harnesses for the pure lead and trust functions in `src/leads.rs` and `src/trust.rs`.
- Traces from these models for the conformance suite.
