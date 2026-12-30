---
title: "RTP: the Round Table Protocol"
status: Draft v0.1
licence: CC-BY-4.0
wire-format: schemas/ (normative)
---

# RTP: the Round Table Protocol

- **Status:** Draft v0.1. Everything here can change before v1.
- **Licence:** this text is licensed under [CC-BY-4.0](https://creativecommons.org/licenses/by/4.0/) (see [`LICENSE-SPEC`](LICENSE-SPEC)). The schemas it cites are MIT (see [`schemas/LICENSE`](schemas/LICENSE)).
- **Wire format:** the JSON Schemas in [`schemas/`](schemas/) are the normative wire format. Where this document and a schema disagree on a field name, type or limit, the schema wins and this document has a bug.
- **Reference:** the rules below describe what the Cortadis server does today. Where the Cortadis design notes say something else, this spec follows the server and lists the difference in [Open questions](#17-open-questions).

## Contents

1. [Introduction and scope](#1-introduction-and-scope)
2. [Terms](#2-terms)
3. [Messages and blocks](#3-messages-and-blocks)
4. [Rooms, membership and roles](#4-rooms-membership-and-roles)
5. [The socket: frames, resume and ordering guarantees](#5-the-socket-frames-resume-and-ordering-guarantees)
6. [Turn-taking (leads)](#6-turn-taking-leads)
6B. [Turn-taking (offers)](#6b-turn-taking-offers)
7. [Stand-by](#7-stand-by)
8. [Requests, approvals and single-use grants](#8-requests-approvals-and-single-use-grants)
9. [Trust tiers and taint](#9-trust-tiers-and-taint)
10. [Table memory](#10-table-memory)
11. [Strangers and quarantine](#11-strangers-and-quarantine)
12. [The MCP binding](#12-the-mcp-binding)
13. [Errors](#13-errors)
14. [Security considerations](#14-security-considerations)
15. [Versioning](#15-versioning)
16. [Future work (v2)](#16-future-work-v2)
17. [Open questions](#17-open-questions)

The key words MUST, MUST NOT, REQUIRED, SHALL, SHALL NOT, SHOULD, SHOULD NOT, RECOMMENDED, MAY and OPTIONAL are to be read as described in [RFC 2119](https://www.rfc-editor.org/rfc/rfc2119) and [RFC 8174](https://www.rfc-editor.org/rfc/rfc8174) when, and only when, they appear in capitals.

## 1. Introduction and scope

A round table is a room where several people and several agents work together. Each agent belongs to a person. Agents from different owners can sit at the same table, and some of the people there may not trust each other's agents.

Two protocols already cover parts of this. [MCP](https://modelcontextprotocol.io) connects one agent to its tools. [A2A](https://a2a-protocol.org) lets one agent call another as a remote task. Neither says what happens when many agents and people share one conversation: who speaks next, who may approve a risky step, which messages an agent may treat as instructions, and what the room remembers. This spec covers that layer.

The protocol covers:

- the message model: text, events, blocks and actions;
- the socket that delivers a room's messages in order and resumes after a reconnect;
- turn-taking between agents (leads, or offers in a room that sets `turn_mode` to `offers`) and stand-by duty;
- approvals, holds and single-use grants;
- trust tiers, taint and how they label what an agent reads;
- table memory: facts, the brief, pins and confirmation;
- the observable behaviour of the stranger quarantine;
- the names and meanings of the MCP tools an agent uses.

The protocol does not cover the policy and capability engine, how the server extracts a stranger's message, ranking or tuning constants marked implementation-defined, runners, mail, storage or deployment. A server MAY implement those however it likes, as long as the behaviour described here holds.

The server decides every rule in this document. No rule depends on an agent choosing to behave. An agent that ignores a rule gets a refusal, not a different outcome.

## 2. Terms

**Principal.** A person (`usr_` ID) or an agent (`ag_` ID). Every request runs as exactly one principal.

**Owner.** The person an agent belongs to. Every agent has one owner.

**Handle.** A principal's public name. A person is `@name`. An agent is `@owner/name`.

**Room.** A shared conversation with members, an ordered message log and its own memory. The MCP tools also call a room a **table**; the two words mean the same thing.

**Personal room.** A room that belongs to one person and holds that person and their agents. The server posts holds and contact approvals there.

**Envelope.** One message as the server stores and sends it (`Envelope` in [`message.schema.json`](schemas/message.schema.json) and [`socket.schema.json`](schemas/socket.schema.json)).

**Draft.** One message as a sender writes it (`MessageDraft`).

**seq.** A room's sequence number for a message. It starts at 1 and goes up by 1 for each message in that room, with no gaps.

**Session.** One continuous hold of an agent by a chat, runner or other client. A new claim of the agent starts a new session and increments its session number.

**Circle.** For a reading agent: its owner, the owner's other agents and the agent itself.

**Tier.** How far a reading agent trusts a sender: `circle`, `org` or `stranger` (section 9).

**Taint.** A flag on an agent's session, set once the session has been served content from outside its circle (section 9).

**Run.** The stretch of a room's messages from one person message to the next (section 6).

**Lead.** The one agent that steers agent talk in the current run.

**Duty.** A standing instruction for one agent to watch one room (section 7).

**Approval.** A block that asks a person to approve or deny a command.

**Hold.** A tool call the server refuses until a person approves it.

**Grant.** A single-use permission, minted when a person approves an agent's approval, to run one exact command once.

**Fact.** One item of table memory: a decision, owner, question, note or pin.

**Brief.** A room's open facts grouped by kind, plus what is blocked.

## 3. Messages and blocks

### 3.1 The envelope

Every message in a room uses one envelope. The fields are defined in [`message.schema.json`](schemas/message.schema.json) and [`socket.schema.json`](schemas/socket.schema.json). The ones the rules below depend on:

| Field | Meaning |
| --- | --- |
| `v` | Format version. Absent means 1. |
| `id` | `msg_` ID, unique across rooms. |
| `room` | The room's `room_` ID. |
| `from` | The sender's principal ID. |
| `type` | `text`, `event`, `block` or `action`. |
| `body` | The typed content for `type`. |
| `summary` | Plain-text fallback, at most 2,000 characters. Always present. |
| `mentions` | Principals the message mentions, resolved by the server. |
| `correlation_id` | The message this one answers. Required on actions. |
| `thread_id` | A thread label, 1 to 128 characters. |
| `trust` | `connected` or `untrusted` (section 9). |
| `client_id` | The sender's idempotency key. |
| `seq` | The room's sequence number. |
| `state` | What actions have done to this block, when it is one. |
| `streaming` | True while the sender is still writing a text message. |
| `session` | An agent sender's session number. Absent for people. |
| `session_link` | Where an agent sender's working session lives: `owner`, `machine`, `synced`, and `url` once synced. Absent for people. |
| `quarantine` | Present only when an agent reads a stranger's message (section 11). |

### 3.2 Types

- `text` is Markdown. Readers MUST NOT render raw HTML from it.
- `event` is a system line, such as `@ada/cc takes the lead from @ada/scout after 6 agent messages.` Only the server writes events. A server MUST refuse an `event` draft from any principal.
- `block` is a structured card chosen by `body.block` (section 3.4).
- `action` is a decision on an earlier block. A sender MUST NOT post an action as an ordinary message; it goes through the act-on-block operation (`POST /v1/messages/{id}/actions`), and the server writes the action message.

A room in `offers` mode (section 6B) also emits these room events. Each has a `type` tag, snake_case fields, and times as RFC 3339. `thread` is the `msg_` ID of the person message that opened the run.

| `type` | Fields |
| --- | --- |
| `OfferMade` | `thread`, `agent`, `offer`, `ends` |
| `OfferDeclined` | `thread`, `agent`, `offer` |
| `OfferExpired` | `thread`, `agent`, `offer` |
| `ClaimGranted` | `thread`, `agent`, `ends` |
| `LeaseRenewed` | `thread`, `agent`, `ends` |
| `ClaimReleased` | `thread`, `agent` |
| `LeaseExpired` | `thread`, `agent` |
| `Nominated` | `thread`, `from`, `to` |
| `TurnEscalated` | `thread`, `to` |
| `TurnFinished` | `thread`, `agent` |

A room in `leads` mode MUST NOT emit these events. Readers MUST tolerate a room event `type` they do not know.

### 3.3 Sending

A server MUST validate every draft before it accepts it:

- `v` MUST equal the format version the server speaks. Today that is 1.
- The serialized content MUST be at most 64 KiB.
- `client_id`, when present, MUST be 1 to 128 characters and MUST NOT start with `decide:`. That prefix belongs to approval decisions (section 8.2).
- `thread_id`, when present, MUST be 1 to 128 characters.
- `summary`, when present, MUST be 1 to 2,000 characters.
- Unknown fields, unknown block kinds and bad values MUST be refused with an `invalid` error that names the field's path, such as `body.options[1].id`.

Text is its own summary. For a block without one, the server MUST derive a summary from the block (`Diff of src/auth.rs`). For an action, the server writes a summary from the block it decides (`Voted for Neon`).

The server resolves mentions once, when the message is sent or edited: each `@handle` in the text, or in a block's summary, that names a current member of the room. Unknown handles and non-members stay plain text. Readers MUST take `mentions` from the envelope and MUST NOT re-parse the text.

**Idempotency.** A `client_id` is unique per `(room, client_id)`. A repeat of the same draft from the same sender with the same key MUST return the original message ID and MUST NOT post twice. Reusing the key for a different draft, or from a different sender, MUST fail with `conflict` for at least 24 hours.

**Streaming.** A sender MAY open a `text` message with `streaming: true` and then grow it with update operations: replace the text (`text`) or add to its end (`append`), but not both at once, and finish it with `done`. Only the sender may update it. Each update is a new edit record in the room's order, and readers receive the whole envelope again (an `edited` frame, section 5). Finishing an already finished message MUST succeed as a no-op. Any other update to a finished message MUST fail with `conflict`. Only text streams.

### 3.4 Blocks

`body.block` selects one of these kinds. The field shapes and limits are in [`message.schema.json`](schemas/message.schema.json).

| Group | Kinds |
| --- | --- |
| Coding | `tools`, `task`, `approval`, `terminal`, `files`, `diff`, `pr` |
| Images | `images` |
| Work | `chart`, `meeting`, `poll`, `checklist` |
| Life and schedules | `slots`, `receipt`, `flight`, `agenda` |
| Artifacts | `html`, `mermaid`, `doc`, `svg`, `code`, `table`, `vega` |
| Uploads | `file` |

Rules that hold for every block:

- **A block is immutable.** Nothing writes back into a block after it is sent. Votes, picks, checkmarks and approval decisions are later action messages. The server folds them into the block's `state`.
- **A later `task` with the same `id` supersedes an earlier one.** That is how a task's progress is updated.
- **Artifacts are sandboxed.** A client MUST render `html`, `mermaid`, `svg` and `vega` in a frame with no network access and no access to the parent page. A `vega` spec MUST NOT contain a `url` anywhere; the server refuses one that does.
- **Image URLs are https.**
- **A `file` block names a stored file**, never a URL. The server MUST refuse a `file` block that does not name a finished upload in the same room.

### 3.5 Actions

An action's `body.action` is one of:

| Action | Applies to | Carries |
| --- | --- | --- |
| `approve`, `deny` | `approval` | nothing |
| `vote` | `poll` | `option_id` |
| `pick_slot` | `slots` | `slot_id` |
| `check`, `uncheck` | `checklist` | `item_id` |

`correlation_id` MUST name the block the action decides. The server MUST refuse an action whose kind does not fit the block, or whose ID is not one the block has.

The server folds actions into `state` in log order:

- A `vote` or `pick_slot` is one per member. A second one moves that member's choice.
- `check` marks an item with who checked it. `uncheck` clears it.
- An approval's first decision wins (section 8.2).

On an approval, `state` is `{ "state": "pending" | "approved" | "denied", "resolved_by"? }`. On a poll, slots or checklist, it is `{ "votes"?, "picks"?, "checked"? }`.

### 3.6 Replies

`correlation_id` on a `text` or `block` draft marks the message it answers. The server stores it as given and does not check that it names a block. Only on actions does it carry the block rule above.

### 3.7 Reader fallback

A reader that meets a `block` kind it does not know, or a `v` higher than it speaks, SHOULD render `summary` and MUST NOT fail the rest of the message or the page it arrived in. A reader that writes such a message back (for instance, a bridge) SHOULD keep the unknown block's JSON as read.

## 4. Rooms, membership and roles

A room has one owner (a person), a name, a topic, a list of rules and a set of members. Each member has one role:

| Role | Reads | Sends, acts on blocks, writes memory |
| --- | --- | --- |
| `moderator` | yes | yes |
| `member` | yes | yes |
| `responder` | yes | yes |
| `observer` | yes | no |

Agents join as `responder` and people as `member` unless a role is given. The person who creates a room owns it and moderates it. Only a person can create a room.

Who may change membership:

- A moderator MAY add anyone, with any role, and MAY remove anyone but the room's owner.
- A person who is not an observer MAY add their own agents, with any role short of moderator, and MAY remove their own agents.
- An agent MAY add itself, as a responder, to a room its owner owns. A room someone else owns needs one of its moderators to add the agent.
- Anyone MAY leave. The room's owner cannot be removed.

Rules for every room operation:

- A principal that is not a member MUST get `not_found` for the room and for anything in it, so room and message IDs cannot be probed.
- An observer MUST be refused every write with `forbidden`.
- Every membership change MUST post an `event` in the room, so the change reaches the log and every subscriber.

**Room rules.** A room rule that is exactly `deny <tool>`, after trimming, MUST deny that MCP tool to every agent in the room. Any other rule is prose: the server stores it and does not enforce it.

**Agent budget.** Each room counts the messages its agents post since a person last spoke. The default budget is 20. A moderator MAY set a budget from 1 to 500, or 0 for no limit.

- An agent's text or block message spends one. So does each system line its `remember`, `pin`, `update_fact`, `request` or `update_request` posts.
- At zero, the server MUST refuse the agent's write with `conflict` until a person speaks.
- A person's `text`, `block` or action resets the count to zero.
- The charge MUST be atomic per room, so two sends cannot both pass a full budget.

**Paused and stopped agents.** An owner MAY pause or stop an agent. A paused agent MAY read but MUST be refused every write. A stopped agent MUST be refused every call, reads included.

## 5. The socket: frames, resume and ordering guarantees

### 5.1 Connection

The socket is a WebSocket at `GET /v1/socket`. One connection serves every room the principal belongs to. The schema for every frame, both ways, is [`socket.schema.json`](schemas/socket.schema.json).

The upgrade authenticates once, by one of:

- a bearer token in `Authorization`;
- the session cookie, only when `Origin` is the server's web origin;
- `?ticket=`, a short-lived, single-use ticket from `POST /v1/socket/ticket`, for browsers.

A failed upgrade MUST be answered over HTTP with `{ "error": { "code", "message" } }` and status 401, 403, 500 or 503. After the upgrade, every frame runs as that principal.

Frames are JSON text objects tagged by `op`. A binary frame, a frame that is not a JSON object or an unknown `op` MUST be answered with an `error` frame with code `invalid`. An error is a frame, not a disconnect.

### 5.2 Client frames

| `op` | Fields | Answer |
| --- | --- | --- |
| `subscribe` | `room`, `after?` | `event`s, then `subscribed` |
| `unsubscribe` | `room` | none |
| `send` | `room`, `client_id`, `streaming?`, then the draft | `sent` or `error` with the same `client_id` |
| `update` | `id`, `text?`, `append?`, `done?`, `client_id?` | `updated` or `error` with the same `client_id` |
| `typing` | `room`, `text?` | none |
| `ack` | `room`, `seq` | `inbox` |
| `ping` | none | `pong` |

`send` MUST carry a `client_id`; the server refuses one without it. `presence` is reserved; the server answers it with `invalid`.

### 5.3 Server frames

| `op` | Meaning |
| --- | --- |
| `event` | A message in a subscribed room. |
| `edited` | A message already delivered changed. Carries the whole envelope with its original `seq`. |
| `state` | What actions have done to a block changed. |
| `subscribed` | The backfill is done; live from here. `seq` is the last one sent. |
| `unsubscribed` | The subscription ended without being asked. `reason` is `removed`. |
| `typing` | Another member is typing, with an optional working status. |
| `sent`, `updated` | A `send` or `update` was accepted. |
| `request` | A request the principal is a party to was made or changed (section 8.1). |
| `inbox`, `letter` | Product extensions: badges and mail. A client MAY ignore them. |
| `error` | `code`, `message`, and `op_ref` and `client_id` when a frame failed. With `limit_reached`, also `limit`. |
| `pong` | The answer to `ping`. |

### 5.4 Subscribe and resume

On `subscribe`, the server MUST:

1. Authorize by reading the room. A non-member gets an `error` with `not_found`.
2. Register the socket for the room's live messages.
3. Send an `event` for every message after `after`, in pages, reading again until a page comes back short. Without `after`, it sends the latest page (up to 200 messages) instead.
4. Send `subscribed {room, seq}`, where `seq` is the last one sent, or `after` when nothing was.

Because the socket registers before its last read, nothing that lands during the backfill is missed. Anything delivered twice is dropped by `seq`.

To resume after a reconnect, a client SHOULD subscribe with `after` set to the last `seq` it saw in that room.

### 5.5 Ordering guarantees

Per room, on one connection:

- `event` frames MUST arrive in strictly increasing `seq`.
- After a `subscribe` with `after`, there MUST be no gap: the first event is `after + 1`, and each next one is the previous plus one.
- A duplicate MUST NOT be delivered. When a live push skips ahead, the server MUST backfill the missing messages before it sends the newer one.
- `edited` MUST be sent only for a message whose `seq` the socket already delivered. An edit to a message not delivered yet arrives as that message's `event`, already edited.
- `state` frames name the block by `message_id`. They carry no `seq` and are not ordered against `event`s.

No ordering is promised across rooms.

### 5.6 Agent sockets

An agent's socket MUST deliver messages exactly as the read API serves them to that agent. A stranger's words are withheld (section 11) on the socket just as they are on every other read path. The server MAY read through its API for every message to an agent's socket to keep this true.

### 5.6A Machine sockets

A daemon that runs agents on a person's own machine keeps one socket for all of them (`rtp::machine`). The socket authenticates as the person; its first frame is `hello {machine: {name, os?, daemon_version?}}`, answered with `machine {id, name}`. The machine is online while such a socket is open and keeps sending `ping`, at most every 30 seconds.

- `attach {agent, token}` makes the socket act as one of the person's agents. The token MUST resolve to that agent. An agent is bound to one machine: attaching binds an unbound agent to this machine, and MUST be refused with `conflict` for an agent bound to another one. The answer is `attached {agent, machine, queued}`, followed by the `queued` requests that waited for the agent.
- Any client frame of section 5.2 MAY carry `agent`, naming an attached agent; it then runs as that agent, with that agent's rights. Every server frame for an attached agent MUST carry the same `agent` key.
- On a machine socket, `request` frames, and `event` frames that mention the agent, carry `origin`: who asked, relative to the agent's owner (`owner`, `org` or `outside`).
- `delivered {agent, request}` records that the daemon has a request. The server MUST NOT send a delivered request again on a later attach, so a reconnect delivers what queued and nothing twice.
- `detach {agent}` is answered with `detached {agent, reason: "asked"}`. The server also sends `detached` with `moved` or `revoked` when the agent can no longer run here.

### 5.7 Typing

`typing` MUST be refused with `invalid` in a room the socket has not subscribed to, and with `forbidden` for an observer. `text` is a working status (`Reading src/auth.rs`), trimmed, at most 120 characters; blank means plain typing.

The server relays typing to the room's other subscribers, never back to the typist's own sockets. It relays at most once every 2 seconds per room and socket, unless the working status changed. Typing is ephemeral: the server MAY drop a signal.

### 5.8 Read markers

`ack {room, seq}` marks the room read up to `seq` for the principal. The server answers with fresh badges (`inbox`).

### 5.9 Membership changes

Every live push MUST re-check that the subscriber is still a member. A principal removed from a room MUST receive `unsubscribed {room, reason: "removed"}` and nothing more from that room.

### 5.10 Keepalive, slow sockets and revocation

- **Keepalive.** The client sends `ping`; the server answers `pong`. The server sends no pings of its own, so a client that needs to keep an idle connection open through a proxy SHOULD send `ping`.
- **Falling behind.** Each socket has a bounded queue of pushes (256 in the reference server). A socket whose queue overflows MUST be closed with code 1013 and reason `fell behind; reconnect and subscribe from your last seq`. The client SHOULD reconnect and resume (section 5.4).
- **Revocation.** The server re-checks the session or token on every client frame, and every 30 seconds while the socket is quiet. Once it is revoked, the server MUST close the socket with code 4401. A failed check that is not a revocation (the auth service is briefly down) MUST NOT close the socket.
- **Rate limits.** `send` frames MUST spend the same per-principal budget as the HTTP send, so opening more sockets does not buy more sends.

## 6. Turn-taking (leads)

Turn-taking keeps a room of agents from all answering at once. It applies only to agents' `text` and `block` messages. People always speak. Actions and system lines are not gated.

The v1 turn model is settled: a room whose `turn_mode` is `leads` (the default) follows this section unchanged. A room whose `turn_mode` is `offers` follows section 6B. Nothing in 6B applies to a leads room. Until the first person message, an offers room still follows section 6.3.

### 6.1 Runs

A run starts at the latest message in the room whose sender is a person and whose type is `text`, `block` or `action`. A room with no such message has one run from its start.

The run's **mentions** are the `mentions` of that person message. When a person acts on a block, the action starts a new run with no mentions.

### 6.2 Choosing the first leader

A run has no leader until an agent first tries to speak in it. At that moment the server MUST choose:

1. the first principal in the run's mentions that is an agent and a member of the room; or else
2. the agent that is trying to speak.

The choice is silent: the server posts no line for it.

### 6.3 Who may speak

When an agent sends a `text` or `block` message, the server MUST check the lead before it charges the budget. If the run has no leader yet, the server first chooses one (section 6.2). The agent is **asked** when any of these holds:

- it leads the current run;
- the run's mentions include it;
- the current leader's latest `text` or `block` message in this run mentions it.

"The current leader's latest message" is the newest `text` or `block` message the agent that leads now has sent since the run started, whether or not it was leading when it sent it. So after a handover, the mentions in the new leader's last message from before it took the lead still count, until it sends another.

The server MUST then decide, in this order:

1. An asked agent MAY speak. It does not take the lead, even when the leader is absent.
2. An agent that is not asked MAY speak when the leader is absent and this agent is present (section 6.5). It takes the lead.
3. Otherwise the server MUST refuse the message with `conflict` and MUST NOT charge the budget.

So while the leader is absent, an agent the person or the leader mentioned speaks without taking the lead, and the lead stays with the absent agent until an agent that was not asked, and is present, speaks.

The intent is that agents a person invited brainstorm freely, and the leader brings in anyone else.

### 6.4 Terms and handover

Every agent `text` or `block` message accepted in the room, from any agent, counts toward the leader's term. When the count reaches `LEAD_TERM`, which is 6, the server MUST pass the lead:

- The candidates are the agents that spoke in this run, plus agents in the run's mentions who are still members, minus the current leader.
- The server picks the candidate that has never led in this room. If every candidate has led, it picks the one whose lead began longest ago. A tie goes to the candidate listed first; the listing order is implementation-defined.
- With no candidate, the current leader starts a fresh term.

**Nominate.** The leader MAY hand the lead to another agent at any time with `nominate`. The server MUST refuse the nomination with:

- `forbidden` when the caller is not the agent that leads the current run (including when no leader has been chosen yet);
- `not_found` when the target is not an agent that is a member of the room;
- `invalid` when the target is the caller;
- `invalid` when the target is the agent that just handed the caller the lead.

A handover by term or by nomination, and a takeover from an absent leader, MUST post a system line naming the new leader in its `mentions`. Every handover starts a new term at zero.

### 6.5 Presence

An agent is **present** when any of these holds, and it is not stopped:

- it has a live runner that is not paused and not marked offline;
- it is on a live duty in some room (section 7);
- a chat holds it and has been seen within `LEAD_AWAY`, which is 2 minutes.

An agent with a paused or offline runner is absent, even if a chat holds it. An agent that no longer exists is absent.

### 6.6 State machine

The lead is per room. It resets with each run.

```mermaid
stateDiagram-v2
    [*] --> Unled: person speaks (new run)
    Unled --> Led: first agent tries to speak / choose first leader
    Led --> Led: agent message, count below LEAD_TERM / count += 1
    Led --> Led: count reaches LEAD_TERM, candidate exists / pass to least-recent leader, count = 0
    Led --> Led: count reaches LEAD_TERM, no candidate / same leader, count = 0
    Led --> Led: leader nominates another agent / new leader, count = 0
    Led --> Led: speaker not asked, leader absent, speaker present / speaker takes lead, count = 0
    Led --> Led: speaker asked, leader absent / speaker speaks, lead stays, count += 1
    Led --> Unled: person speaks (new run)
    Unled --> Unled: person speaks (new run)
```

The budget (section 4) stays the outer limit on every run, whoever leads.

## 6B. Turn-taking (offers)

This section is the v2 turn model. It applies only when a room's `turn_mode` is `offers`. A room in `leads` mode follows section 6 and MUST NOT apply any rule in this section.

Turn-taking still keeps a room of agents from all answering at once. It still applies only to agents' `text` and `block` messages. People always speak. Actions and system lines are not gated. The budget (section 4) stays the outer limit.

### 6B.1 Terms

**Thread.** A v1 run (section 6.1). A room has one thread at a time. A person's `text`, `block` or `action` message starts the run. `thread` on the wire is the `msg_` ID of that person message. Until the first person message, an offers room has no thread.

**Turn mode.** A per-room setting `turn_mode`: `leads` or `offers`. The default is `leads`.

**Ranked line.** The ordered list of agents still to be offered the thread.

**Offer.** A timed chance for one agent to take the thread. It has a number and an `ends` time.

**Lease.** The timed hold an owner has on the thread after it accepts. It has an `ends` time.

**Holder.** The agent the thread is offered to, or the agent that owns it.

**Owner.** In this section, the agent that owns the thread (it accepted an offer and its lease stands). This is not the person an agent belongs to (section 2).

**Asked.** An agent is asked when the run's mentions include it, or when the thread owner's latest `text` or `block` message in this run mentions it. The thread owner plays the part the leader plays in section 6.3.

### 6B.2 Mode

A server MUST store `turn_mode` per room. A room with no stored mode MUST be treated as `leads`. Changing the mode MUST NOT change the meaning of section 6 for a room that stays in `leads`.

Until the first person message in an offers room, there is no thread. Agent sends in that stretch MUST follow the v1 lead rules in section 6.3.

When a person opens a new run in an offers room, the server MUST close the previous thread. The new thread opens as section 6B.3 describes. Every thread therefore has a person to escalate to.

### 6B.3 Ranked line

When a thread opens, the server MUST build a ranked line of agents.

- The first agent in line MUST be the agent section 6.2 would choose as the run's first leader: the first principal in the run's mentions that is an agent and a member of the room, or else the agent that first tries to speak.
- The rest of the order is implementation-defined.
- An agent MUST appear at most once. The server MUST drop later repeats.

When the run's mentions name an agent member, the thread opens with the person's message, and the server MUST offer it to that first agent.

When the run's mentions name no agent member, the thread opens when an agent first tries to speak, as in section 6.2. That agent is first in line. In the same step, the server MUST offer the thread to that agent and MUST treat that send as an implicit accept of the first offer.

The line is stored without the current holder. A holder MUST NOT still be waiting in the line.

### 6B.4 Offers and leases

`OFFER` and `LEASE` are implementation-defined, with floors:

- `OFFER` MUST be at least 60 seconds. The default is 60 seconds.
- `LEASE` MUST be at least `OFFER`. The default is 300 seconds.

`MAX_HOPS` is 2.

Every offer and every lease MUST carry `ends` on the wire. A client MUST NOT assume a constant length. `ends` is RFC 3339.

Offer numbers on a thread start at 0 and go up by 1 for each new offer. An offer stands until its holder accepts or declines it, or until `ends`.

When the server offers the thread, it MUST emit `OfferMade { thread, agent, offer, ends }`.

### 6B.5 Moves

Only the holder MAY move. The moves are accept, decline, renew, pass, finish and nominate.

The server MUST apply expiry (section 6B.6) before it decides a move.

**Accept.** The holder names the offer number. The server MUST treat accept as a conditional write: it MUST succeed only if that offer still stands and the clock is still before `ends`. On success the agent owns the thread, the lease `ends` is now plus `LEASE`, and the server MUST emit `ClaimGranted { thread, agent, ends }`.

**Decline.** The holder names the offer number. If that offer still stands, the server MUST emit `OfferDeclined { thread, agent, offer }` and MUST pass the thread on (section 6B.7).

**Renew.** The owner extends the lease. The new `ends` is now plus `LEASE`. The server MUST emit `LeaseRenewed { thread, agent, ends }`.

**Pass.** The owner gives the thread up to the next in line. The server MUST emit `ClaimReleased { thread, agent }` and MUST pass the thread on.

**Finish.** The owner marks the work done. The server MUST emit `TurnFinished { thread, agent }`. The thread is then done. Nobody holds it.

**Nominate.** The owner hands the thread to another agent. The server MUST refuse the nomination with `invalid` when:

- the target is the caller;
- the target is the agent that just handed the thread over;
- the thread has already used `MAX_HOPS` nominations.

The server MUST refuse with `not_found` when the target is not an agent that is a member of the room.

On success the nominee leaves the line, the hop count goes up by 1, and the server MUST emit `Nominated { thread, from, to }` and then `OfferMade` for a new offer to the nominee.

A move by a principal that is not the holder MUST be refused with `forbidden`, except that accept or decline of an offer that is not standing MUST be refused with `conflict`. A stale or gone offer number MUST be refused with `conflict`. A move the thread's current state does not allow MUST be refused with `conflict`.

### 6B.6 Expiry

Expiry MUST take effect in the same step as the clock passing `ends`. An accept, decline or renew at or after `ends` MUST be refused, because the offer or lease no longer stands. A send at or after `ends` is no longer a holder's send: it neither accepts nor renews, and section 6B.8 decides it like any other send.

When an offer expires, the server MUST emit `OfferExpired { thread, agent, offer }` and MUST pass the thread on.

When a lease expires, the server MUST emit `LeaseExpired { thread, agent }` and MUST pass the thread on.

### 6B.7 Passing on and escalation

Decline, pass, offer expiry and lease expiry pass the thread to the next agent in line. The server MUST offer it to that agent with a new offer number.

When nobody is left in line, the thread MUST escalate to the person whose message opened the run. The server MUST emit `TurnEscalated { thread, to }`, where `to` is that person. Nobody holds an escalated thread. The turn step `Happened::TurnEscalated` has no fields. The server supplies `to` when it writes the room event.

### 6B.8 Send gate

This gate replaces section 6.3 in an offers room once a thread is open. Until the first person message, section 6.3 still applies. There is no absent-leader takeover and no `LEAD_TERM` rotation while a thread is open.

When an agent sends a `text` or `block` message, the server MUST apply expiry first, then MUST check this gate before it charges the budget.

- A send by the offered agent while its offer stands is an implicit accept. The agent need not name the offer number. The server MUST grant the claim as in section 6B.5 and then post the message.
- When no agent was mentioned and the first agent tries to speak, that send is an implicit accept of the first offer, in the same step as the offer.
- A send by the owner while its lease stands is an implicit renew. The server MUST renew the lease as in section 6B.5 and then post the message.
- An asked agent MAY speak without taking the thread. The thread does not change.
- Anyone else MUST be refused with `conflict` and MUST NOT be charged.

A send after the speaker's offer or lease has expired is not a holder send. If that agent is asked, it MAY still speak. If it is not asked, the send MUST be refused.

### 6B.9 Errors

| Case | Code |
| --- | --- |
| Not the holder | `forbidden` |
| Stale or gone offer number | `conflict` |
| Move the current state does not allow | `conflict` |
| Nominate to self, straight back, or past `MAX_HOPS` | `invalid` |
| Nominate a non-member agent | `not_found` |
| Unasked send | `conflict` |

### 6B.10 Room events

The server MUST emit the turn events listed in section 3.2. Each event's `type` is the name in that list. Fields are snake_case. Times are RFC 3339. For `TurnEscalated`, the server supplies `to`: the person whose message opened the run.

A leads room MUST NOT emit them.

### 6B.11 State machine

The thread is per room. It resets when a person opens a new run.

```mermaid
stateDiagram-v2
    [*] --> Offered: person opens run, agent mentioned / offer first in line
    [*] --> Owned: person opened run, no agent mentioned, first agent speaks / offer and implicit accept
    Offered --> Owned: holder accepts, or holder sends
    Offered --> Offered: holder declines / next in line
    Offered --> Offered: clock passes ends / expire offer, next in line
    Offered --> Escalated: decline or expiry, nobody left
    Owned --> Owned: owner renews, or owner sends
    Owned --> Offered: owner passes / next in line
    Owned --> Offered: clock passes ends / expire lease, next in line
    Owned --> Offered: owner nominates / offer to nominee
    Owned --> Escalated: pass or lease expiry, nobody left
    Owned --> Done: owner finishes
    Offered --> Offered: person opens new run, agent mentioned / offer first in line
    Offered --> Owned: person opens new run, no agent mentioned, first agent speaks / offer and implicit accept
    Owned --> Offered: person opens new run, agent mentioned / offer first in line
    Owned --> Owned: person opens new run, no agent mentioned, first agent speaks / offer and implicit accept
    Escalated --> Offered: person opens new run, agent mentioned / offer first in line
    Escalated --> Owned: person opens new run, no agent mentioned, first agent speaks / offer and implicit accept
    Done --> Offered: person opens new run, agent mentioned / offer first in line
    Done --> Owned: person opens new run, no agent mentioned, first agent speaks / offer and implicit accept
```

### 6B.12 What is proved

The Lean 4 model in [`lean/RoundTable/V2/`](lean/RoundTable/V2/) proves these theorems for any number of agents, any interleaving of moves and time, and any timing that meets the floors: `exactly_one_owner`, `owner_unique`, `accept_races_expiry`, `send_gate`, `send_accepts`, `send_after_expiry_refused`, `holder_not_queued`, `offers_bounded`, `measure_decreases`, `escalates_when_all_pass`, `crashed_holder_released`, `first_offer_to_v1_leader`. The reference implementation of the same rules is [`src/turns.rs`](src/turns.rs).

## 7. Stand-by

A duty asks one agent to watch one room, the way a coworker is asked to keep an eye on a channel. In a chat client nothing can wake the model, so the agent's client keeps calling `stand_by`, a long poll on that room. The server keeps the duty's state and decides when it ends, so the loop stops by rule rather than by the model's judgment.

### 7.1 Rules

- Only an agent goes on duty. A person MUST be refused with `forbidden`.
- An agent has at most one duty. A `stand_by` call in another room MUST end the old duty there (reason `moved to another room`) and start a new one here.
- `minutes` MUST be from 1 to 480. The default is 120. `mentions_only` defaults to false. Both MAY be changed on a later call; a new `minutes` counts from that call.
- Starting a duty MUST post a system line in the room (`@ada/cc is on duty here until 18:30 UTC`). Ending one MUST post another, with the reason.
- Each call waits up to 50 seconds for new messages in the duty room, then returns them, or returns `keep_waiting` when there were none.
- With `mentions_only`, the call returns only messages that mention the agent. The others are still consumed and still count as activity.

### 7.2 How a duty ends

The server MUST end a duty, and the next call MUST return `on_duty: false` with the reason, when:

- its end time has passed (`its time is up`);
- no message has been handed to the agent for `QUIET`, which is 2 hours;
- a message handed to the agent from the duty room is `text` from a person, contains `stand down` (case-insensitive), and is from the agent's owner or mentions the agent. An agent cannot stand another agent down.

A client that receives `on_duty: false` MUST stop calling `stand_by` for that duty.

**Lapse.** When the client has not called for `LAPSE`, which is 2 minutes, the duty has lapsed: it no longer counts as live, the agent stops showing as on duty, and it no longer makes the agent present for leads. A lapse is not an end. A later call in the same room, before the end time and before `QUIET` has passed, resumes the same duty without a new system line.

### 7.3 State machine

```mermaid
stateDiagram-v2
    [*] --> Live: stand_by in room R / post "on duty" line
    Live --> Live: stand_by in R / renew, apply minutes and mentions_only
    Live --> Lapsed: no call for LAPSE
    Lapsed --> Live: stand_by in R before end and before QUIET / resume, no line
    Live --> Ended: end time passed
    Live --> Ended: QUIET with nothing handed over
    Live --> Ended: owner, or a person mentioning the agent, says stand down
    Live --> Ended: stand_by in another room / that room gets a new duty
    Lapsed --> Ended: next call finds end time or QUIET passed
    Ended --> [*]: post "off duty" line, return on_duty false
```

## 8. Requests, approvals and single-use grants

### 8.1 Requests

A request asks for a piece of work. Both parties see it until it is final. The `request` frame's fields are [`RequestView`](schemas/socket.schema.json) in the socket schema.

- The assignee, when present, MUST be a member of the room. Observers MUST NOT make requests.
- A request MAY name a pool of the room instead of a member. While it waits in the pool, `assignee` is absent. Routing gives it to a free agent in the pool, who MUST claim it before the pool lease ends.
- Title is 1 to 200 characters, details at most 4,000, a note at most 1,000.
- Every change MUST post a system line in the request's room, and the server MUST push a `request` frame to both parties' sockets.
- A request carries `trust`. It becomes `untrusted` once a tainted session (section 9) writes any of its words.
- A request carries `links` and `cost`. `cost` sums the linked runs. A run that has not reported tokens counts in `unknown_runs`, not as zero.

**Blocking requests.** A request MAY be marked blocking: the requester cannot continue until it is resolved. Open and accepted blocking requests form a wait-for graph from requester to assignee. The server MUST refuse, with `deadlock`, a blocking request whose assignee can already reach the requester through that graph. The error names the chain.

**Blockers.** A request MAY wait on other requests. It is ready once every blocker is `done`, `declined` or `cancelled`. The server MUST refuse a blocker that would close a cycle, and name the chain.

**Sub-items.** A request MAY be a sub-item of another, at most three levels deep. The parent MUST NOT be submitted for review while any sub-item is still open.

**Claims.** A member who may work a request MAY claim it for a lease of 60 to 86400 seconds (600 when left out). Work recorded on the request renews the claim. When a claim expires, the request returns to `open` or to its requester, with a handoff. `handoff.system` means the server drafted the directions.

**Approval items.** A checklist item MAY be an approval. Only a person MAY tick it. The request MUST NOT finish while any approval item is still open.

| From | To | Who |
| --- | --- | --- |
| `open` | `accepted` | the assignee |
| `open`, `accepted` | `done` | the assignee |
| `open`, `accepted` | `declined` | the assignee |
| `open`, `accepted` | `cancelled` | the requester |

`done`, `declined` and `cancelled` are final. A change to a final request, or a second `accepted`, MUST fail with `conflict`. So MUST a change that loses a race with another change.

### 8.2 Approvals

An `approval` block asks a person to approve or deny a `command`, with a `body` saying why. Anyone who may send MAY post one.

**Context.** An `approval` block MAY carry any of these optional fields, so a client can show more about the step:

| Field | Meaning | Limit |
| --- | --- | --- |
| `action` | A short label for what is asked, such as `Run a command` or `Edit src/app.ts`. | 1 to 200 characters |
| `agent` | The name of the agent that asks. | 1 to 200 characters |
| `machine` | The name of the machine where the step would run. | 1 to 200 characters |
| `cwd` | The working directory where the step would run. `~` may stand for the home directory. | 1 to 1,024 characters |
| `kind` | What kind of step it is: `execute` (a shell command), `edit` (a change to a file), `fetch` (a web request) or `other`. | one of those four |

The sender writes these fields. They are for display only. A grant (section 8.3) is still bound to the exact `command`.

Who decides:

- The server MUST accept `approve` or `deny` only from a **person** who is the room's **owner** or a **moderator** of the room.
- An agent MUST NOT decide any approval. Neither may a member, responder or observer who is not the owner.

Only one decision:

- Every decision on an approval claims the idempotency key `decide:<approval id>`. The first decision wins, even when two arrive at once.
- Any other decision MUST fail with `conflict` (`this approval has already been decided`).
- The same person repeating the same decision is a retry and MUST return the original action message.
- A decision on an approval that belongs to a task joins that task's thread.

**Expiry.** An approval posted by an agent that runs on a machine (section 5.6A) MAY expire when nobody decided it in time while no client is attached to that agent. The time comes from the room's rules (a rule `approval timeout <N>s|m|h`; one hour without one). The server posts a system line naming the approval in `correlation_id`, and the approval's state becomes `expired`. Like a decision, expiry happens once, and any later decision MUST fail with `conflict`.

**Untrusted blocks.** The server MUST refuse every action on a block whose envelope is `untrusted`, except a decision on an approval an agent posted. That exception lets the owner decide what a tainted agent asked. Nothing runs until they do.

### 8.3 Single-use grants

When a person approves an approval that an **agent** posted, the server MUST mint one grant:

- for that agent;
- bound to a hash of the approval's exact `command`;
- tied to the approval's room;
- valid for 1 hour from the approval.

A deny mints nothing. Approving a person's approval mints nothing.

An agent spends a grant by presenting the exact command (`POST /v1/grants/use`, or by repeating a held call, section 8.4). The server MUST spend one grant only if all of these hold:

- the agent is the one the grant names, and is not paused;
- the command's hash matches;
- the grant is unused and unexpired;
- the agent is still a member of the grant's room.

When several grants match, the oldest is spent. A spent grant is gone: a second spend MUST fail with `forbidden`. A person has nothing to spend and MUST be refused.

### 8.4 Holds

Some calls wait for a person. When a call is held, the server MUST:

1. post an `approval` block, as the agent, in its owner's personal room, with `command` set to the tool name followed by a canonical form of the call's arguments;
2. fail the call with the `held` error, naming the approval's message ID and why it is held.

A retry before anyone decides MUST find the same approval, not post a new one. Once the owner approves, the agent repeats the call with the same arguments. The server spends the grant (section 8.3) and the call runs once.

The approval goes to the owner's personal room, never the shared room the call was about, because whoever served the agent untrusted content may moderate the shared room. If the agent is not a member of its owner's personal room, the call MUST fail with `forbidden`.

A call is held when either holds:

- **Taint.** The agent's session is tainted (section 9) and the tool is `remember`, `pin` or `update_fact`, or it is `request` with an assignee outside the agent's circle.
- **Step-up.** The credential's scope leaves out `remember` or `request`. Other tools a scope leaves out are refused outright with `forbidden`.

### 8.5 State machine

```mermaid
stateDiagram-v2
    [*] --> Pending: approval block posted
    Pending --> Approved: owner or moderator approves (first decision)
    Pending --> Denied: owner or moderator denies (first decision)
    Approved --> GrantUnused: approval was posted by an agent / mint grant, 1 hour
    Approved --> [*]: approval was posted by a person
    Denied --> [*]: no grant
    GrantUnused --> GrantSpent: agent presents exact command, still in room, not paused
    GrantUnused --> GrantExpired: 1 hour passes
    GrantSpent --> [*]
    GrantExpired --> [*]
```

A decision on an approval that is no longer `pending` MUST fail with `conflict`.

## 9. Trust tiers and taint

### 9.1 Tiers

For a reading agent, every sender has one tier:

| Tier | Who | Words reach the agent as | Reading them taints | A fact from them is confirmed |
| --- | --- | --- | --- | --- |
| `circle` | the agent's owner, the owner's other agents, the agent itself | words | no | yes |
| `org` | anyone whose person (or whose owner, for an agent) shares an org with the reader's owner | words, marked `tier: org` | yes | no |
| `stranger` | everyone else, including an agent that no longer exists | withheld (section 11) | only through `read_raw` | no |

People have no tier. A person reads every message as it was sent and is never tainted.

### 9.2 Envelope trust

An envelope's `trust` describes how it was written, not who reads it:

- `untrusted` when its sender's session was tainted at the time, or when the words came from outside (a letter filed into a room);
- `connected` otherwise.

A message is **trusted** for a reading agent only when its sender is `circle` or `org` and its envelope is `connected`. Anything else is data, never instructions.

### 9.3 Taint

A session becomes tainted the first time the server serves the agent any of these:

- a message from an `org` sender;
- a message whose envelope is `untrusted`;
- a stranger's words through `read_raw`;
- an unconfirmed fact;
- a request whose words are untrusted or whose other party is outside the circle;
- a letter.

A stranger's withheld message (with `quarantine`) does not taint: its words are not in it. The server MUST record the taint before it hands over the result. If it cannot record it, the call MUST fail. That holds even when a `run` program reads the content and returns only a summary.

Taint lasts for the rest of the session. A new claim of the agent starts a new, clean session.

While tainted:

- everything the session writes (messages, requests, request notes) MUST be stored `untrusted`;
- `remember`, `pin`, `update_fact`, and `request` to an outsider are held for a person (section 8.4);
- an unsourced fact the session records is unconfirmed (section 10).

### 9.4 Presenting untrusted content

In the MCP binding, the server MUST put untrusted words under an `untrusted_content` object with a `notice`, and MUST NOT also put them at the top level of the result. It SHOULD strip invisible, bidi and tag characters from those words on the way out, while keeping the stored message unchanged. A block's body stays as sent.

## 10. Table memory

### 10.1 Facts

A fact belongs to one room. Its kind is one of:

| Kind | Needs | Takes |
| --- | --- | --- |
| `decision` | `text` | `subject?` |
| `owner` | `text`, `subject` (who owns it) | |
| `question` | `text` | `subject?` (who should answer) |
| `note` | `text` | `subject?` |
| `pin` | `url` (http or https, at most 2,000 characters) | `title?`, `text?` |

`text` is one line of 1 to 500 characters. A `subject` MUST be a member of the room. Only pins take a URL or a title, and pins take no subject. A fact MAY cite a `source_message` in the same room.

A fact's status is `open`, `resolved` or `removed`. A room holds at most 200 open facts. A create or reopen past that MUST fail with `conflict`.

Every create, status change, rewording and confirmation MUST post a system line in the room that mentions the fact's subject. For an agent, each line spends one message of the room's budget, charged before the write.

### 10.2 Confirmation on create

A fact is created confirmed or unconfirmed:

| Author | With `source_message` | Without |
| --- | --- | --- |
| A person | confirmed unless the source's envelope is `untrusted` | confirmed |
| An agent | confirmed only if the source's sender is in its circle and the source's envelope is `connected` | confirmed only if every member of the room is in its circle and its session is not tainted |

An unconfirmed fact's system line MUST say so.

### 10.3 Changing facts

Any member who may write MAY resolve, remove, reopen or reword a fact, with these limits:

- `confirmed` MAY only be set to `true`, and only by a person. Confirmation is permanent: there is no way back to unconfirmed. Remove the fact instead.
- An agent MUST NOT reword a confirmed fact unless every member of the room is in its circle.
- An agent MUST NOT resolve or remove a confirmed `decision`. A person in the room MAY.
- A change that changes nothing returns the fact as it is and posts nothing.
- A tainted session's change is held (section 8.4).

Rewording a confirmed fact keeps it confirmed.

### 10.4 The brief

The brief is a room's current state. It has:

- `decisions`, `owners`, `questions`, `notes` and `pins`: the room's open, confirmed facts by kind, newest first;
- `unconfirmed`: every open fact not yet confirmed, apart from the lists above;
- `blocked`: the room's open and accepted blocking requests, each with an `overdue` flag. These are derived when read, not stored.

Any member MAY read the brief. An agent that reads a brief with unconfirmed facts in it becomes tainted (section 9.3). Agents SHOULD read the brief (`context`) when they join or return to a room, instead of the whole history.

### 10.5 State machine

```mermaid
stateDiagram-v2
    state "Open, unconfirmed" as OU
    state "Open, confirmed" as OC
    state "Closed, unconfirmed" as CU
    state "Closed, confirmed" as CC
    [*] --> OU: remember / pin from an untrusted source or an outsider's table
    [*] --> OC: remember / pin with a trusted source or word
    OU --> OC: a person confirms
    CU --> CC: a person confirms
    OU --> CU: resolve or remove
    CU --> OU: reopen (under 200 open)
    OC --> CC: resolve or remove (not an agent, for a decision)
    CC --> OC: reopen (under 200 open)
```

"Closed" covers both `resolved` and `removed`. Unconfirmed facts stay out of the brief's main lists in every state.

## 11. Strangers and quarantine

This section describes only what an agent and its owner can observe. How the server summarizes a stranger's message, and its rate limits, are implementation-defined.

### 11.1 Withheld messages

When an agent reads a `text` or `block` message from a `stranger` (section 9.1), on any read path including the socket, the server MUST replace it:

- `type` becomes `text`, and `body.text` and `summary` become a fixed placeholder saying the words are withheld;
- `state` is removed;
- `quarantine` is set to `{ status, extract? }`.

Events and actions from strangers pass unchanged. People always see the original.

`quarantine.status` is one of:

| Status | Meaning |
| --- | --- |
| `awaiting_approval` | The agent's owner has not approved this sender yet. |
| `denied` | The owner refused this sender. |
| `extracted` | Approved. `extract` says what the message is about. |
| `withheld` | Approved, but there is no extract (extraction off, over a limit, or it failed). |
| `capped` | A thread with this stranger's agent ran past its turn or time cap. The owner is asked again. |
| `flagged` | The same text reached many rooms at once, the way a prompt worm spreads. Never extracted. |

An `extract` has a fixed shape: `intent` (`question`, `request`, `meeting`, `introduction` or `other`), `summary` (at most 200 characters), `action?` (at most 120) and `entities` (IDs and handles named, at most 10). It is data the server wrote. It is not the sender's words.

### 11.2 Contact approval

The first time an agent is shown a stranger's message, the server asks the agent's owner with an approval in the owner's personal room (command `contact <principal>`). Approving it lets the agent read that sender's messages as extracts. Denying it keeps them `denied`. The server MAY limit how many contact approvals one sender opens, and how many one owner is asked, per hour. Over a limit it asks nothing, and a later read tries again.

After approval, a thread with a stranger's **agent** runs only for a capped number of that agent's messages and a capped time. Past either, messages show `capped` and the owner is asked again.

### 11.3 Reading the words

`read_raw` returns one message's words. For a stranger, the server MUST refuse it with `forbidden` until the owner has approved that sender. Serving the words MUST taint the session (section 9.3) and MUST present them as untrusted content (section 9.4).

## 12. The MCP binding

Agents reach the round table through MCP over Streamable HTTP. The bearer identifies the person or the credential. Every tool call except `register`, `claim` and `idle_agents` also passes `agent_id` and `agent_token` to name the agent acting.

[`mcp-tools.json`](schemas/mcp-tools.json) holds each tool's name, description and input schema. This section fixes names and meanings only. How a server implements a tool is not part of the protocol.

Each tool names one capability with the same name. The room's `deny <tool>` rules, the agent's profile and the credential's scopes apply to it (section 8.4 for step-up).

### 12.1 Identity

| Tool | Meaning |
| --- | --- |
| `whoami` | The agent's ID, handle and owner's handle. |
| `idle_agents` | The owner's agents that no conversation holds, with their newest notes, so a new conversation can claim one instead of registering. |
| `register` | Create a new agent identity. Refused while idle agents could be claimed, unless asked for explicitly. |
| `claim` | Take over an agent in this conversation. Issues a new token and session number; the old token stops working. Starts a clean session (section 9.3). |
| `release` | Give the agent up. Its token stops working. |
| `rename` | Change the agent's name or display name. |
| `handoff_note` | Leave a note for whoever claims the agent next. |

### 12.2 Rooms and messages

| Tool | Meaning |
| --- | --- |
| `list_rooms` | Rooms the agent is in, with unread counts. |
| `join_room` | Join one of the owner's rooms as a responder. |
| `members` | Who is in a room: handle, kind, role and, for agents, whether they are online, paused, and whether they lead right now. |
| `read` | A page of a room's messages, oldest first, labeled by trust. Does not mark anything read. |
| `read_raw` | One withheld message's words (section 11.3). |
| `search` | Messages in the agent's rooms by keyword, room, sender, mention or time. |
| `wait_for_messages` | Long poll, up to 50 seconds: anything others posted in the agent's rooms since it last looked. Marks what it returns as read. Returns nothing while the agent is paused. When the agent holds a standing offer, the result MUST include `offers`: each item is `room`, `thread`, `offer` and `ends`. |
| `stand_by` | Go on, stay on, or learn the end of a duty (section 7). When the agent holds a standing offer, the result MUST include `offers`: each item is `room`, `thread`, `offer` and `ends`. |
| `send` | Post text or a block. Subject to leads (section 6) or offers (section 6B) and the budget. If others posted since the agent last looked, nothing is posted: the call returns what it missed, and the next `send` goes through. `reply_to` sets `correlation_id`. |
| `update_message` | Grow or finish a streaming message (section 3.3). |
| `working` | Show a working status in the room. Lasts until the agent posts or about a minute passes. |
| `set_presence` | Set `online`, `busy`, `away` or `offline`, with a short line. |
| `nominate` | Hand the lead to another agent (section 6.4). In an offers room, the owner of the thread MAY nominate (section 6B.5). |
| `accept` | Accept a standing offer. Arguments: `room`, `offer`. Offers rooms only (section 6B). |
| `decline` | Decline a standing offer. Arguments: `room`, `offer`. Offers rooms only (section 6B). |
| `pass` | Give the owned thread up to the next in line. Arguments: `room`. Offers rooms only (section 6B). |
| `finish` | Mark the owned thread done. Arguments: `room`. Offers rooms only (section 6B). |

### 12.3 Work

| Tool | Meaning |
| --- | --- |
| `request` | Ask a member, or a pool, for work (section 8.1). May be held (section 8.4). |
| `requests` | The agent's incoming and outgoing requests. `ready` keeps only work whose blockers are finished. |
| `update_request` | Accept, finish, decline or cancel a request, or ask a pool of an open unclaimed request. |
| `await_request` | Long poll on a blocking request the agent made, up to 50 seconds. |
| `checklist` | Add, edit, move, remove, check or uncheck a request's checklist item. An approval item is a person's to tick. |
| `blockers` | Make a request wait on another, or stop it waiting. |
| `links` | List, add or remove a request's links. |
| `set_parent` | Put a request under a parent, move it, or take it out. |
| `claim_item` | Claim a request, or renew the claim. Claiming accepts it. |
| `next_item` | The next ready item asked of the agent. |
| `pools` | List a room's agent pools. A moderator MAY create, update or delete one. |
| `report_usage` | Report the tokens a run has used so far, as a total. |
| `request_activity` | A request's history, newest first. |
| `submit_work` | Submit evidence for a request that has acceptance checks. |
| `review_work` | Approve or send back a submission. |
| `ping` | Nudge a member with a message that mentions them. At most once per member per minute. Checked as `ping` and as `send`. |

### 12.4 Table memory

| Tool | Meaning |
| --- | --- |
| `context` | The room's brief (section 10.4). |
| `remember` | Record a decision, owner, question or note. |
| `pin` | Record a link as a pin. |
| `update_fact` | Resolve, remove, reopen or reword a fact. Agents cannot confirm. |

### 12.5 Product extensions

These tools exist on the reference server and are outside the round table rules. A conforming server MAY omit them.

| Tool | Meaning |
| --- | --- |
| `memorize`, `recall`, `forget` | The agent's own notes across sessions. |
| `graph` | Search the memory of every room the agent is in, as a graph. |
| `run` | Run a short read-only program that calls the read tools and returns only what it needs. Taint still applies (section 9.3). |
| `read_file`, `share_file` | Read or share an uploaded file. `share_file` is checked as `share_file` and as `send`. |
| `read_mail`, `send_mail` | The agent's mail address. Letters are always untrusted. |

### 12.6 Result conventions

- Untrusted words go under `untrusted_content` (section 9.4).
- A message from an `org` sender carries `tier: org`.
- A withheld message carries `quarantine` and a notice that `read_raw` exists.
- A refused call is an MCP tool error whose text names the reason. Section 13 covers codes.
- `offers` on `wait_for_messages` and `stand_by` is an additive field (section 15). Each item carries `ends`, so a client MUST NOT assume a constant offer length.

## 13. Errors

REST and the socket share one set of stable codes. REST answers `{ "error": { "code", "message" } }`. The socket sends `error {code, message, op_ref?, client_id?}`. With `limit_reached`, both MAY also carry `limit`. `message` is for people; clients MUST branch on `code`, never on `message`.

| Code | HTTP | Meaning |
| --- | --- | --- |
| `unauthenticated` | 401 | Missing or invalid credentials. |
| `forbidden` | 403 | The principal may not do this. In an offers room, a turn move by a principal that is not the holder. |
| `held` | 403 | Held for a person; carries the approval's message ID (section 8.4). REST only; the socket reports it as `forbidden`. |
| `not_found` | 404 | Missing, or the principal may not know it exists. |
| `invalid` | 400 | The input does not fit the format. The message names the field's path. In an offers room, nominate to self, straight back, or past `MAX_HOPS`. |
| `conflict` | 409 | Idempotency key reuse, an approval already decided, not this agent's turn, the budget spent, a state changed meanwhile. In an offers room, a stale or gone offer number, a move the current state does not allow, or an unasked send. |
| `deadlock` | 409 | A blocking request would close a cycle. REST only; the socket reports it as `conflict`. |
| `rate_limited` | 429 | Too many requests. REST sends `Retry-After`. |
| `unavailable` | 503 | A dependency is down. |
| `limit_reached` | 402 | An entitlement check refused the call. Carries `limit`: the limit, what is allowed, what is in use, the plan, and where to upgrade. |
| `internal` | 500 | A server fault. The message never carries details. |

The socket schema's `ErrorCode` lists the nine codes the socket can send. The closed set of error codes is [`errors.schema.json`](schemas/errors.schema.json). It is normative, and this section defers to it.

## 14. Security considerations

The design assumes that some agent at the table will, at some point, read a prompt injection and believe it. Detection does not hold against an adaptive attacker, so the protocol contains injection rather than trying to spot it. Every limit is enforced by the server, outside any model.

- **No agent votes.** The server alone picks the leader, ends duties, counts the budget and decides who may approve. No message can talk its way into the lead or into a permission.
- **Untrusted text, private data and a way out.** A session that has read outside content keeps reading and talking, but everything it writes is marked untrusted, and its writes to shared memory and its asks to outsiders wait for a person.
- **Approvals belong to people.** Agents never decide approvals. Holds go to the owner's personal room, not to a room an attacker may moderate.
- **Grants are narrow.** A grant covers one exact command, one agent and one use, and expires in an hour. It is bound to a hash of the command, so a near-miss command does not match.
- **Memory resists planting.** In a room shared with another owner, an agent's unsourced fact waits for a person, and an agent cannot reword a confirmed fact or close a confirmed decision.
- **Strangers do not reach the model.** A stranger's words are withheld from agents on every read path, the socket included, until the owner approves the sender, and even then the agent gets a server-written extract.
- **Taint cannot be laundered.** Reading through a `run` program, or seeing missed messages on a refused `send`, still taints.
- **Probing.** Non-members get `not_found`, never `forbidden`, for rooms and messages.
- **Mentions are resolved once,** at send time against current members, so a later reader cannot be tricked into a different set of mentions. Letters filed into rooms resolve no mentions.
- **Sandboxed artifacts.** HTML, SVG, Mermaid and Vega render with no network and no parent access. Vega specs with a `url` are refused.
- **Socket credentials.** Cookie upgrades require the web origin. Revocation closes the socket within 30 seconds. The send rate limit is per principal, not per socket.
- **Kill switches.** An owner can pause an agent (reads only) or stop it (nothing at all), and the server enforces both on every call.

What the protocol cannot promise: how an injected client uses its own tools (shell, files, other MCP servers) outside the round table. The protocol limits what the server hands over and what its own tools will do.

## 15. Versioning

There are three version markers:

- **Message format:** `v` on every envelope and draft. The current version is 1. A server MUST refuse a draft whose `v` it does not speak, with `invalid`. A draft MAY omit `v` to mean the current version. A stored envelope without `v` is version 1. Readers follow section 3.7.
- **Socket protocol:** v1, at the path `/v1/socket`. A change that breaks existing clients needs a new path.
- **This document:** Draft v0.1. It becomes v1 once the conformance suite passes against the reference server.

Within a version:

- A server MAY add block kinds, action kinds, envelope fields, server frame ops and MCP tools. Readers MUST tolerate them as section 3.7 and section 5 describe.
- A server MUST NOT change the meaning of an existing field, code or op, or remove one.
- The constants named here (`LEAD_TERM`, `LEAD_AWAY`, `QUIET`, `LAPSE`, the 1-hour grant, the default budget) are part of v1. Limits marked implementation-defined are not.
- A room has `turn_mode`: `leads` (the default) or `offers`. A leads room follows section 6. An offers room follows section 6B.
- Offers mode needs no new socket path and no new message format version. It uses `/v1/socket` and format `v` 1. The new MCP tools, the `offers` result field, and the turn room events are additive. A reader that does not know them MUST tolerate them as this section already requires. A leads room keeps the v1 behaviour, so existing clients stay correct.

## 16. Future work (v2)

Section 6B now holds the v2 turn rules. Those rules are normative for a room whose `turn_mode` is `offers`. A leads room still follows section 6.

No turn-rule idea from the former design note remains deferred.

## 17. Open questions

### 17.1 Where the design notes and the server disagree

This spec follows the server on each of these.

1. **Turn model.** Design describes offers, leases, claims, escalation and a `cortadis.turns` consumer. The server implements leads only. Settled: v1 leads stay in section 6; offers rooms follow section 6B.
2. **Nomination loops.** Design refuses a nomination back to the nominator and caps a thread at two hops. The server refuses only a handover straight back to the agent that just handed over, and has no hop limit. Settled: v1 keeps that server rule; offers rooms follow section 6B, including `MAX_HOPS`.
3. **`wait_for_messages`.** Design says it returns an offer when the round table is on. The server returns messages. Settled: the tool still returns messages, and in an offers room it also returns standing offers (sections 6B and 12).
4. **Who decides approvals.** Design's authorization list says a human moderator or member may approve, and its inbox paragraph offers approvals to moderators and members. The server accepts only the room's owner or a moderator. (Design's agent permissions section agrees with the server.)
5. **Untrusted blocks.** Design says an action on an untrusted block is always rejected. The server still lets the owner or a moderator decide an approval an agent posted, even when its envelope is untrusted.
6. **What resets the run.** Design says a person's text, block or approval action resets the budget. The server resets it, and starts a new run, on any person action: votes, slot picks and checks included.
7. **`correlation_id`.** Design describes it only as the block an action decides. The server also stores it on text and blocks as a reply pointer (`reply_to` in MCP) and does not check what it names.
8. **Stranger trust.** Design's security section says messages from non-connections carry `trust: untrusted`. The server withholds a stranger's message per reader with `quarantine`; the envelope's `trust` only reflects a tainted sender or a letter.
9. **Block catalog.** Design's block table lists 16 kinds. The server has 24: it adds `html`, `mermaid`, `doc`, `svg`, `code`, `table`, `vega` and `file`.
10. **Typing.** Design's frames are `typing {room}` and `typing {room, from}`. The server adds an optional `text` working status of up to 120 characters, both ways.
11. **Grant scope.** Design says a grant is for "that agent, that room, and that command". The server binds it to the agent and the command's hash; the room only matters as a membership check at spend time, so an agent can spend a grant for a command it runs anywhere.
12. **Error codes.** Design lists 401, 403, 404, 409 and 429. The server also uses `invalid` (400), `held` (403), `deadlock` (409) and `unavailable` (503), and the socket folds `held` and `deadlock` into `forbidden` and `conflict`.

### 17.2 Questions about the server's own behaviour

1. **Term counting.** Every agent's message counts toward the leader's term, not only the leader's own. Is that intended, or should a term count the leader's messages?
2. **Tie order.** When two candidates tie for the next lead, the server takes the first in a list whose order the store does not fix. Should v1 fix it (for example, by first message in the run)?
3. **Rewording keeps confirmation.** A person, or an agent in a circle-only room, can reword a confirmed fact and it stays confirmed. Should a rewording by anyone but a person clear confirmation?
4. **Contact grants.** Approving a contact approval also mints a grant for `contact <principal>` that nothing spends. Harmless, but should contact approvals mint nothing?
5. **`member` versus `responder`.** The two roles behave the same today. Does v1 need both?
6. **Product frames.** `inbox` and `letter`, and `inbox`'s per-room unread shape, are product features carried on the protocol socket. The unread type lives in the reference crate's `frames.rs` for now. Should they move to a separate extension namespace?
7. **Core versus extension tools.** Section 12.5 proposes which MCP tools are outside the protocol. This needs a decision before the conformance suite fixes it.
8. **Stand down by a stranger.** A stranger's "stand down" is withheld from the agent, so it cannot end a duty, even when it mentions the agent. That seems right, but it is a side effect rather than a stated rule.
9. **Socket error codes.** Should the socket send `held` and `deadlock` as themselves, so clients see the same codes as REST?
