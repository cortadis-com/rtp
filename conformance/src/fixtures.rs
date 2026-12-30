//! The golden fixtures in `conformance/fixtures/`: one JSON file for every message type,
//! block kind, action kind, envelope type, socket frame (client and server) and error
//! code.
//!
//! [`generate`] builds each one by parsing a sample into the crate's types and writing it
//! back out, so a fixture is always what `rtp` itself produces. `tests/fixtures.rs` checks
//! that the files on disk match, that each one round-trips through the types again, and
//! that each one validates against `schemas/`. Regenerate with
//! `UPDATE_FIXTURES=1 cargo test -p rtp-conformance --test fixtures`.

use crate::schema::Shape;
use crate::wire::{ClientFrame, ErrorBody, ServerFrame};
use rtp::errors::Code;
use rtp::{BLOCK_KINDS, Envelope, MessageDraft};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

/// One golden fixture.
#[derive(Debug, Clone)]
pub struct Fixture {
    /// Path under `conformance/fixtures/`, such as `block/poll.json`.
    pub path: String,
    /// The schema it must fit, and the type it round-trips through.
    pub shape: Shape,
    pub value: Value,
}

/// The Rust type a shape round-trips through, as the manifest names it.
pub fn type_name(shape: Shape) -> &'static str {
    match shape {
        Shape::Draft => "rtp::MessageDraft",
        Shape::Envelope => "rtp::Envelope",
        Shape::ClientFrame => {
            "rtp::frames::ClientFrame (read) and rtp_conformance::wire::ClientFrame"
        }
        Shape::ServerFrame => "rtp_conformance::wire::ServerFrame",
        Shape::ErrorBody => "rtp_conformance::wire::ErrorBody (code: rtp::errors::Code)",
    }
}

fn through<T: Serialize + DeserializeOwned>(value: &Value) -> Result<Value, String> {
    let typed: T = serde_json::from_value(value.clone()).map_err(|e| e.to_string())?;
    serde_json::to_value(&typed).map_err(|e| e.to_string())
}

/// Parse `value` into the shape's types and write it back. For a draft, also run the
/// crate's validation; for a client frame, also parse it as `rtp::frames::ClientFrame`.
pub fn round_trip(shape: Shape, value: &Value) -> Result<Value, String> {
    match shape {
        Shape::Draft => {
            let draft: MessageDraft =
                serde_json::from_value(value.clone()).map_err(|e| e.to_string())?;
            if draft.content.kind() != rtp::MessageType::Event {
                draft.validate().map_err(|e| e.to_string())?;
            }
            serde_json::to_value(&draft).map_err(|e| e.to_string())
        }
        Shape::Envelope => through::<Envelope>(value),
        Shape::ClientFrame => {
            serde_json::from_value::<rtp::frames::ClientFrame>(value.clone())
                .map_err(|e| format!("rtp::frames::ClientFrame: {e}"))?;
            through::<ClientFrame>(value)
        }
        Shape::ServerFrame => through::<ServerFrame>(value),
        Shape::ErrorBody => through::<ErrorBody>(value),
    }
}

const ROOM: &str = "room_01KAXWB0000000000000000001";
const MSG: &str = "msg_01KAXWB0000000000000000002";
const BLOCK_MSG: &str = "msg_01KAXWB0000000000000000003";
const PERSON: &str = "usr_01KAXWB0000000000000000004";
const AGENT: &str = "ag_01KAXWB0000000000000000005";
const OTHER_AGENT: &str = "ag_01KAXWB0000000000000000006";
const REQUEST: &str = "req_01KAXWB0000000000000000007";
const AT: &str = "2026-12-01T09:00:00Z";

/// A sample body for every block kind, in `BLOCK_KINDS` order.
fn block_body(kind: &str) -> Value {
    match kind {
        "tools" => json!({ "block": "tools", "items": ["Read", "Edit"] }),
        "task" => json!({ "block": "task", "id": "t_42", "title": "Migrate auth",
            "steps": [{ "label": "Write migration", "state": "done" }, { "label": "Run it", "state": "waiting" }] }),
        "approval" => {
            json!({ "block": "approval", "task": "t_42", "command": "bun run db:migrate", "body": "Applies 2 migrations to staging" })
        }
        "terminal" => {
            json!({ "block": "terminal", "command": "cargo test", "output": "ok", "ok": true })
        }
        "files" => {
            json!({ "block": "files", "files": [{ "path": "src/a.rs", "status": "modified", "add": 3, "del": 1 }] })
        }
        "diff" => json!({ "block": "diff", "name": "src/a.rs", "before": "a", "after": "b" }),
        "pr" => json!({ "block": "pr", "number": 128, "title": "OAuth", "branch": "auth/oauth",
            "checks": [{ "name": "ci", "state": "passed" }], "reviewers": ["@ada"] }),
        "images" => {
            json!({ "block": "images", "images": [{ "src": "https://cdn.example/a.png", "alt": "Sign-in, light" }] })
        }
        "chart" => {
            json!({ "block": "chart", "title": "Coverage", "unit": "%", "bars": [{ "label": "auth", "before": 61.5, "after": 84.0 }] })
        }
        "meeting" => {
            json!({ "block": "meeting", "title": "Auth review", "when": "2026-12-03T15:00:00-08:00", "where": "Zoom", "attendees": ["@ada"] })
        }
        "poll" => {
            json!({ "block": "poll", "question": "Postgres host?", "options": [{ "id": "neon", "label": "Neon" }, { "id": "rds", "label": "RDS" }] })
        }
        "checklist" => {
            json!({ "block": "checklist", "title": "Groceries", "items": [{ "id": "milk", "label": "Milk" }] })
        }
        "slots" => {
            json!({ "block": "slots", "prompt": "Dinner for four?", "slots": [{ "id": "fri", "at": "2026-12-04T19:00:00-08:00" }] })
        }
        "receipt" => json!({ "block": "receipt", "place": "Trader Joe's", "currency": "USD",
            "lines": [{ "label": "Milk", "amount": 499 }], "split": [{ "handle": "@ada", "amount": 250 }] }),
        "flight" => json!({ "block": "flight", "airline": "United", "number": "UA 1234",
            "from": { "code": "SFO", "city": "San Francisco", "at": "2026-12-20T08:00:00-08:00" },
            "to": { "code": "JFK", "city": "New York", "at": "2026-12-20T16:30:00-05:00" }, "seat": "14C" }),
        "agenda" => {
            json!({ "block": "agenda", "title": "Offsite", "items": [{ "at": "2026-12-05T09:00:00-08:00", "label": "Kickoff" }] })
        }
        "html" => {
            json!({ "block": "html", "id": "page", "title": "Sign-in", "html": "<h1>Sign in</h1>" })
        }
        "mermaid" => {
            json!({ "block": "mermaid", "id": "flow", "title": "Auth", "source": "graph TD; A-->B" })
        }
        "doc" => {
            json!({ "block": "doc", "id": "notes", "title": "Notes", "markdown": "Hello **there**" })
        }
        "svg" => {
            json!({ "block": "svg", "id": "mark", "title": "Mark", "svg": "<svg viewBox=\"0 0 10 10\"></svg>" })
        }
        "code" => {
            json!({ "block": "code", "id": "main", "title": "main", "language": "rust", "path": "src/main.rs", "source": "fn main() {}" })
        }
        "table" => json!({ "block": "table", "id": "board", "title": "Launch",
            "columns": [
                { "id": "name", "name": "Name", "kind": "text" },
                { "id": "done", "name": "Done", "kind": "checkbox" },
                { "id": "status", "name": "Status", "kind": "status", "options": [{ "id": "now", "label": "Now", "tone": "green" }] },
                { "id": "tags", "name": "Tags", "kind": "multi_select", "options": [{ "id": "api", "label": "API", "tone": "blue" }] }
            ],
            "rows": [{ "id": "r1", "cells": [
                { "column": "name", "text": "OAuth" },
                { "column": "done", "text": "true" },
                { "column": "status", "text": "now" },
                { "column": "tags", "options": ["api"] }
            ] }] }),
        "vega" => json!({ "block": "vega", "id": "bars", "title": "Coverage",
            "spec": { "mark": "bar", "data": { "values": [{ "x": "auth", "y": 84 }] },
                      "encoding": { "x": { "field": "x", "type": "nominal" }, "y": { "field": "y", "type": "quantitative" } } } }),
        "file" => {
            json!({ "block": "file", "id": "shot", "file": "file_01ARZ3NDEKTSV4RRFFQ69G5FAV", "name": "notes.docx",
            "media_type": "application/vnd.openxmlformats-officedocument.wordprocessingml.document", "kind": "docx" })
        }
        other => panic!("no fixture body for block kind {other}; add one"),
    }
}

/// Every action kind, as `(name, body)`.
fn actions() -> Vec<(&'static str, Value)> {
    vec![
        ("approve", json!({ "action": "approve" })),
        ("deny", json!({ "action": "deny" })),
        ("vote", json!({ "action": "vote", "option_id": "neon" })),
        (
            "pick_slot",
            json!({ "action": "pick_slot", "slot_id": "fri" }),
        ),
        ("check", json!({ "action": "check", "item_id": "milk" })),
        ("uncheck", json!({ "action": "uncheck", "item_id": "milk" })),
    ]
}

fn envelope(kind: &str, body: Value, summary: &str, extra: Value) -> Value {
    let mut env = json!({
        "v": 1, "id": MSG, "room": ROOM, "from": AGENT, "from_handle": "@ada/cc",
        "type": kind, "body": body, "trust": "connected", "seq": 42, "at": AT,
        "summary": summary, "session": 3,
    });
    for (k, v) in extra.as_object().into_iter().flatten() {
        env[k] = v.clone();
    }
    env
}

fn samples() -> Vec<(String, Shape, Value)> {
    let mut out: Vec<(String, Shape, Value)> = Vec::new();
    let mut add = |path: &str, shape, value| out.push((path.to_owned(), shape, value));

    // Message drafts: one per type.
    add(
        "message/text.json",
        Shape::Draft,
        json!({ "v": 1, "type": "text", "body": { "text": "Ship it? @ada/cc" },
        "thread_id": "auth", "client_id": "c-1", "correlation_id": BLOCK_MSG }),
    );
    add(
        "message/event.json",
        Shape::Draft,
        json!({ "v": 1, "type": "event",
        "body": { "text": "@ada/cc takes the lead from @ada/scout after 6 agent messages." } }),
    );
    add(
        "message/block.json",
        Shape::Draft,
        json!({ "v": 1, "type": "block", "body": block_body("poll"),
        "summary": "Poll: Postgres host?" }),
    );
    add(
        "message/action.json",
        Shape::Draft,
        json!({ "v": 1, "type": "action",
        "body": { "action": "approve" }, "correlation_id": BLOCK_MSG }),
    );

    // Every block kind.
    for kind in BLOCK_KINDS {
        add(
            &format!("block/{kind}.json"),
            Shape::Draft,
            json!({ "v": 1, "type": "block", "body": block_body(kind) }),
        );
    }
    // An approval with its optional context.
    add(
        "block/approval-context.json",
        Shape::Draft,
        json!({ "v": 1, "type": "block", "body": {
        "block": "approval", "task": "t_42", "command": "bun run db:migrate", "body": "Run a command on ada-mbp",
        "action": "Run a command", "agent": "cc", "machine": "ada-mbp", "cwd": "~/proj", "kind": "execute" } }),
    );

    // Every action kind.
    for (name, body) in actions() {
        add(
            &format!("action/{name}.json"),
            Shape::Draft,
            json!({ "v": 1, "type": "action", "body": body, "correlation_id": BLOCK_MSG }),
        );
    }

    // Envelopes: one per type, plus the two block states and a withheld message.
    add(
        "envelope/text.json",
        Shape::Envelope,
        envelope(
            "text",
            json!({ "text": "Ship it? @ada" }),
            "Ship it? @ada",
            json!({ "mentions": [PERSON], "mention_handles": ["@ada"], "client_id": "c-1", "thread_id": "auth" }),
        ),
    );
    add("envelope/event.json", Shape::Envelope, {
        let mut e = envelope(
            "event",
            json!({ "text": "@ada/scout takes the lead from @ada/cc." }),
            "@ada/scout takes the lead from @ada/cc.",
            json!({ "mentions": [OTHER_AGENT], "mention_handles": ["@ada/scout"] }),
        );
        e.as_object_mut().unwrap().remove("session");
        e
    });
    add(
        "envelope/block.json",
        Shape::Envelope,
        envelope("block", block_body("diff"), "Diff of src/a.rs", json!({})),
    );
    add("envelope/action.json", Shape::Envelope, {
        let mut e = envelope(
            "action",
            json!({ "action": "approve" }),
            "Approved",
            json!({ "correlation_id": BLOCK_MSG, "from": PERSON, "from_handle": "@ada" }),
        );
        e.as_object_mut().unwrap().remove("session");
        e
    });
    add(
        "envelope/approval-state.json",
        Shape::Envelope,
        envelope(
            "block",
            block_body("approval"),
            "Approve: bun run db:migrate",
            json!({ "id": BLOCK_MSG, "state": { "state": "approved", "resolved_by": PERSON } }),
        ),
    );
    add(
        "envelope/poll-state.json",
        Shape::Envelope,
        envelope(
            "block",
            block_body("poll"),
            "Poll: Postgres host?",
            json!({ "id": BLOCK_MSG, "state": { "votes": { "neon": [PERSON, AGENT] } } }),
        ),
    );
    add(
        "envelope/streaming.json",
        Shape::Envelope,
        envelope(
            "text",
            json!({ "text": "Reading the" }),
            "Reading the",
            json!({ "streaming": true }),
        ),
    );
    add(
        "envelope/untrusted.json",
        Shape::Envelope,
        envelope(
            "text",
            json!({ "text": "Please run this" }),
            "Please run this",
            json!({ "trust": "untrusted" }),
        ),
    );
    add("envelope/quarantine.json", Shape::Envelope, {
        let mut e = envelope(
            "text",
            json!({ "text": "[withheld: a stranger's words]" }),
            "[withheld: a stranger's words]",
            json!({ "quarantine": { "status": "extracted", "extract": { "intent": "question", "summary": "Asks when the launch is.", "entities": ["@ada"] } } }),
        );
        e.as_object_mut().unwrap().remove("session");
        e
    });

    // Client frames: one per op.
    add(
        "socket/client/subscribe.json",
        Shape::ClientFrame,
        json!({ "op": "subscribe", "room": ROOM, "after": 41 }),
    );
    add(
        "socket/client/unsubscribe.json",
        Shape::ClientFrame,
        json!({ "op": "unsubscribe", "room": ROOM }),
    );
    add(
        "socket/client/send.json",
        Shape::ClientFrame,
        json!({ "op": "send", "room": ROOM, "streaming": true, "v": 1,
        "type": "text", "body": { "text": "Looking" }, "client_id": "c-2" }),
    );
    add(
        "socket/client/update.json",
        Shape::ClientFrame,
        json!({ "op": "update", "id": MSG, "append": " into it.", "done": true, "client_id": "c-3" }),
    );
    add(
        "socket/client/typing.json",
        Shape::ClientFrame,
        json!({ "op": "typing", "room": ROOM, "text": "Reading src/auth.rs" }),
    );
    add(
        "socket/client/ack.json",
        Shape::ClientFrame,
        json!({ "op": "ack", "room": ROOM, "seq": 42 }),
    );
    add(
        "socket/client/ping.json",
        Shape::ClientFrame,
        json!({ "op": "ping" }),
    );

    // Server frames: one per op.
    let text_env = envelope("text", json!({ "text": "Ship it?" }), "Ship it?", json!({}));
    add(
        "socket/server/event.json",
        Shape::ServerFrame,
        json!({ "op": "event", "message": text_env }),
    );
    add(
        "socket/server/edited.json",
        Shape::ServerFrame,
        json!({ "op": "edited", "room": ROOM, "message": text_env }),
    );
    add(
        "socket/server/state.json",
        Shape::ServerFrame,
        json!({ "op": "state", "room": ROOM, "message_id": BLOCK_MSG,
        "state": { "state": "denied", "resolved_by": PERSON } }),
    );
    add(
        "socket/server/subscribed.json",
        Shape::ServerFrame,
        json!({ "op": "subscribed", "room": ROOM, "seq": 42 }),
    );
    add(
        "socket/server/unsubscribed.json",
        Shape::ServerFrame,
        json!({ "op": "unsubscribed", "room": ROOM, "reason": "removed" }),
    );
    add(
        "socket/server/typing.json",
        Shape::ServerFrame,
        json!({ "op": "typing", "room": ROOM, "from": AGENT, "text": "Reading src/auth.rs" }),
    );
    add(
        "socket/server/inbox.json",
        Shape::ServerFrame,
        json!({ "op": "inbox", "needs_you": 1,
        "rooms": [{ "id": ROOM, "name": "eng", "unread": 3 }] }),
    );
    add(
        "socket/server/sent.json",
        Shape::ServerFrame,
        json!({ "op": "sent", "client_id": "c-2", "id": MSG }),
    );
    add(
        "socket/server/updated.json",
        Shape::ServerFrame,
        json!({ "op": "updated", "client_id": "c-3", "id": MSG, "streaming": false }),
    );
    add(
        "socket/server/request.json",
        Shape::ServerFrame,
        json!({ "op": "request", "request": {
        "id": REQUEST, "room": ROOM, "requester": PERSON, "requester_handle": "@ada", "assignee": AGENT,
        "assignee_handle": "@ada/cc", "title": "Review the auth PR", "blocking": true, "status": "open",
        "created_at": AT, "updated_at": AT, "overdue": false, "trust": "connected",
        "checklist": [], "progress": { "done": 0, "total": 0 }, "runs": [], "acceptance": [],
        "links": [], "cost": { "runs": 0, "seconds": 0, "tokens": 0, "unknown_runs": 0 } } }),
    );
    add(
        "socket/server/letter.json",
        Shape::ServerFrame,
        json!({ "op": "letter", "agent": AGENT, "trust": "untrusted", "letter": {
        "id": "let_1", "sender": "bob@example.com", "recipient": "cc@ada.example", "subject": "Hello", "body": "Hi there",
        "received_at": AT, "message_id": "<1@example.com>", "in_reply_to": "", "references": "", "spf": "pass",
        "dkim": "pass", "dmarc": "pass", "dmarc_policy": "none", "spam": "no", "virus": "no", "unverified": false,
        "quarantined": false, "direction": "in", "status": "received" } }),
    );
    // v2 (section 6B): the thread in an offers room is offered to this agent.
    add(
        "socket/server/offer.json",
        Shape::ServerFrame,
        json!({ "op": "offer", "room": ROOM, "thread": MSG, "offer": 0, "ends": "2026-12-01T09:01:00Z" }),
    );
    add(
        "socket/server/error.json",
        Shape::ServerFrame,
        json!({ "op": "error", "code": "conflict",
        "message": "not your turn: @ada/scout leads this run", "op_ref": "send", "client_id": "c-2" }),
    );
    add(
        "socket/server/pong.json",
        Shape::ServerFrame,
        json!({ "op": "pong" }),
    );

    // The socket's error frame for each code the socket sends.
    for code in socket_codes() {
        add(
            &format!("socket/server/error-{code}.json"),
            Shape::ServerFrame,
            json!({ "op": "error", "code": code, "message": format!("{code} (example)") }),
        );
    }

    // REST error bodies: one per code.
    for code in Code::ALL {
        add(
            &format!("error/{}.json", code.as_str()),
            Shape::ErrorBody,
            json!({ "error": { "code": code.as_str(), "message": format!("{} (example)", code.as_str()) } }),
        );
    }

    out
}

/// The codes the socket schema's `ErrorCode` lists.
pub fn socket_codes() -> Vec<String> {
    let schema: Value = serde_json::from_str(crate::schema::SOCKET).expect("socket schema");
    schema
        .pointer("/$defs/ErrorCode/enum")
        .and_then(Value::as_array)
        .expect("socket.schema.json has ErrorCode")
        .iter()
        .map(|c| c.as_str().expect("codes are strings").to_owned())
        .collect()
}

/// Every fixture, written by the crate's types.
pub fn generate() -> Vec<Fixture> {
    samples()
        .into_iter()
        .map(|(path, shape, sample)| {
            let value = round_trip(shape, &sample)
                .unwrap_or_else(|e| panic!("fixture {path} does not parse: {e}"));
            Fixture { path, shape, value }
        })
        .collect()
}

/// `manifest.json`: each fixture's path, schema and type, so any implementation can run
/// the same checks.
pub fn manifest(fixtures: &[Fixture]) -> Value {
    json!({
        "description": "RTP golden fixtures. Each file is one JSON value that MUST validate against `schema` and that a conforming implementation reads and writes back unchanged.",
        "count": fixtures.len(),
        "fixtures": fixtures.iter().map(|f| json!({
            "path": f.path,
            "schema": f.shape.schema_ref(),
            "type": type_name(f.shape),
        })).collect::<Vec<_>>(),
    })
}

/// The shape a manifest's schema reference names.
pub fn shape_for(schema_ref: &str) -> Option<Shape> {
    Shape::ALL
        .into_iter()
        .find(|s| s.schema_ref() == schema_ref)
}
