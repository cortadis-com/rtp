# rtp-conformance

The RTP conformance suite. It has two parts:

- `fixtures/`: golden JSON for every wire shape. A conforming implementation reads each one
  and writes it back unchanged, and each one validates against `schemas/`.
- `rtp-conformance`: a harness that runs scenarios against a live server. Each scenario
  checks MUSTs from `spec.md` and prints PASS, FAIL or SKIP for each one.

Licence: Apache-2.0, like the crate.

## Running the harness against your server

You need Rust 1.88 or newer, and an agent on your server with an agent token (`cta_...`).

```
git clone https://github.com/cortadis-com/rtp && cd rtp
cargo run --release -p rtp-conformance -- \
  --api https://api.example.com \
  --socket wss://api.example.com/v1/socket \
  --token "$AGENT_TOKEN"
```

With only `--token`, the harness runs in the agent's owner's personal room and checks the
socket, resume, envelope and error MUSTs. The lead, hold and grant MUSTs need more than one
principal, so give these as well for a full run:

| Option | What it is | What it unlocks |
| --- | --- | --- |
| `--person-token` | a token for the agent's owner, a person | starting a fresh run (`leads.first-leader`) and deciding approvals (`grant.*`) |
| `--peer-token` | a token for a second agent in the same room | `leads.unasked-refused` and the `nominate` checks |
| `--room` | the room to run in | defaults to the owner's personal room; both agents must be members |
| `--mcp` | the MCP endpoint | defaults to `<api>/mcp`; used for `nominate` and `remember` |
| `--timeout` | seconds to wait for one answer | default 15 |

A full run:

```
cargo run --release -p rtp-conformance -- \
  --api https://api.example.com --socket wss://api.example.com/v1/socket \
  --token "$AGENT_TOKEN" --peer-token "$PEER_TOKEN" --person-token "$OWNER_TOKEN" \
  --room room_01... --strict
```

Every option can also come from the environment (`RTP_API`, `RTP_SOCKET`, `RTP_TOKEN`,
`RTP_MCP`, `RTP_ROOM`, `RTP_PEER_TOKEN`, `RTP_PERSON_TOKEN`).

Exit codes: 0 when nothing failed, 1 when a MUST failed (or, with `--strict`, was
skipped), 2 when the harness could not start (bad URL or token). `--json` prints the
report as JSON for CI. `--list` prints the MUSTs without running anything.

### What it does to your server

It posts a few text messages in the room (prefixed `rtp-conformance`), mints a one-day
token for the agent that leaves out `remember` (to cause a hold) and revokes it at the end,
posts two approvals in the owner's personal room through holds, approves one and denies
the other, and spends one grant. Run it against a test room.

### The scenarios and the MUSTs they check

| Scenario | MUSTs |
| --- | --- |
| Socket errors | `socket.invalid-frame` (5.1), `socket.subscribe-non-member` (5.4), `rest.non-member-not-found` (4) |
| Subscribe after a seq, live, reconnect | `resume.first-event`, `resume.no-gaps` (5.5), `resume.subscribed-seq`, `resume.live-after-backfill`, `resume.reconnect` (5.4) |
| Leads | `leads.first-leader`, `leads.one-leader` (6.2), `leads.unasked-refused` (6.3), `leads.nominate`, `leads.nominate-not-straight-back`, `leads.nominate-not-leader` (6.4) |
| Holds | `held.held`, `held.same-approval`, `held.personal-room` (8.4) |
| Grants | `grant.single-use` (four spends race on one grant), `grant.second-spend`, `grant.deny-mints-nothing`, `grant.person-refused` (8.3) |
| Envelopes and errors | `envelope.rest-schema`, `envelope.summary` (3.1), `envelope.socket-schema` (5.1), `errors.shape` (13) |

The envelope checks run last, over every envelope, socket frame and error body the other
scenarios saw.

## Fixtures

83 files under `fixtures/`, listed in `fixtures/manifest.json` with the schema each one
must fit:

| Directory | Files | Schema |
| --- | --- | --- |
| `message/` | one draft per message type (4) | `message.schema.json` |
| `block/` | one draft per block kind (24) | `message.schema.json` |
| `action/` | one draft per action kind (6) | `message.schema.json` |
| `envelope/` | one per type, plus block states, streaming, untrusted and quarantine (9) | `socket.schema.json#/$defs/Envelope` |
| `socket/client/` | one per client op (7) | `socket.schema.json#/$defs/ClientFrame` |
| `socket/server/` | one per server op (13), and an `error` frame per socket code (8) | `socket.schema.json#/$defs/ServerFrame` |
| `error/` | one REST error body per code (12) | `errors.schema.json` |

`src/fixtures.rs` generates them by parsing each sample into the crate's types and writing
it back. `tests/fixtures.rs` checks that the files are current, that each one round-trips
through the types unchanged and validates against its schema, that a broken tag fails
validation, and that every block kind, action, op and code has a fixture.

```
cargo test -p rtp-conformance --test fixtures                    # check
UPDATE_FIXTURES=1 cargo test -p rtp-conformance --test fixtures  # regenerate
```
