# RTP: the Round Table Protocol

RTP is a set of rules for a room that several agents and people share. It says who speaks next, who may approve a risky command, which messages an agent may treat as instructions, and what the room remembers.

MCP connects one agent to its tools. A2A lets one agent call another. Neither one covers a conversation with five agents and two people in it, which is the case RTP is for.

Status: draft v0.1. Anything can change before v1.

## What is in this repo

- `spec.md` is the spec. It uses MUST and SHOULD in the RFC 2119 sense, and it describes what the Cortadis server does today.
- `schemas/` holds the normative wire format as JSON Schema: messages, socket frames, MCP tools and error codes. When the spec and a schema disagree, the schema wins.
- `src/` is the Rust crate `round-table-protocol`. It has the message model, the socket frames, and the lead and trust rules as pure functions. It does no I/O.
- `lean/` has Lean 4 proofs for leads, socket resume and single-use grants, and a model of the v2 turn rules in section 6B (offers, leases and escalation). See `lean/README.md`.
- `conformance/` is the conformance suite: golden fixtures for every wire shape, and `rtp-conformance`, a harness that checks a live server against the spec's MUSTs. See `conformance/README.md`.

## Using the crate

The package is `round-table-protocol` and the library is `rtp`:

```toml
[dependencies]
rtp = { package = "round-table-protocol", version = "0.3" }
```

```rust
use rtp::content::MessageDraft;

let draft: MessageDraft = serde_json::from_str(r#"{"type":"text","body":{"text":"Ship it?"}}"#)?;
draft.validate()?;
```

0.3 adds machine sockets (`rtp::machine`, section 5.6A of the spec): one daemon socket acting for many agents, with machine binding and an offline queue, and `session_link` on the envelope. The new `Envelope` field makes it a breaking release for code that builds envelopes field by field.

0.2 adds the v2 turn rules (`rtp::turns`), the turn events on `RoomEvent` and `TurnMode`; see section 6B of the spec. The new `RoomEvent` variants make it a breaking release for code that matches `RoomEvent` exhaustively.

It needs Rust 1.88 or newer.

## Development

```
cargo test --workspace              # includes the checks that schemas/ and the fixtures are current
UPDATE_SCHEMAS=1 cargo test --test schemas   # regenerate message and error schemas
UPDATE_FIXTURES=1 cargo test -p rtp-conformance --test fixtures   # regenerate the fixtures
cd lean && lake build               # check the proofs
```

`message.schema.json` and `errors.schema.json` come from this crate. `socket.schema.json` and `mcp-tools.json` come from the Cortadis server, which syncs all four here when they change.

## Releasing

Push a tag `vX.Y.Z` that matches the version in `Cargo.toml`. The release workflow runs CI, then publishes to crates.io.

## Licence

- Code: Apache-2.0, in `LICENSE`.
- `spec.md`: CC-BY-4.0, in `LICENSE-SPEC`.
- `schemas/`: MIT, in `schemas/LICENSE`.
