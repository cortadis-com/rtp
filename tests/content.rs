//! The message format: parsing, validation, summaries and the published JSON Schema.

use rtp::content::{Block, Content, FORMAT_VERSION, MessageDraft};
use rtp::{Action, MessageType};
use serde_json::{Value, json};

fn draft(value: Value) -> MessageDraft {
    serde_json::from_value(value).expect("parses")
}

fn error_path(value: Value) -> String {
    draft(value).validate().expect_err("should be invalid").path
}

#[test]
fn every_kind_of_message_parses_and_round_trips() {
    let samples = [
        json!({ "type": "text", "body": { "text": "Ship it?" } }),
        json!({ "type": "event", "body": { "text": "@nidheesh/cursor started t_45" } }),
        json!({ "type": "block", "body": { "block": "tools", "items": ["Read", "Edit"] } }),
        json!({ "type": "block", "body": { "block": "task", "id": "t_42", "title": "Migrate auth",
            "steps": [{ "label": "Write migration", "state": "done" }, { "label": "Run it", "state": "waiting" }] } }),
        json!({ "type": "block", "body": { "block": "approval", "task": "t_42", "command": "bun run db:migrate", "body": "Applies 2 migrations to staging" } }),
        json!({ "type": "block", "body": { "block": "terminal", "command": "cargo test", "output": "ok", "ok": true } }),
        json!({ "type": "block", "body": { "block": "files", "files": [{ "path": "src/a.rs", "status": "modified", "add": 3, "del": 1 }] } }),
        json!({ "type": "block", "body": { "block": "diff", "name": "src/a.rs", "before": "a", "after": "b" } }),
        json!({ "type": "block", "body": { "block": "pr", "number": 128, "title": "OAuth", "branch": "auth/oauth",
            "checks": [{ "name": "ci", "state": "passed" }], "reviewers": ["@ada"] } }),
        json!({ "type": "block", "body": { "block": "images", "images": [{ "src": "https://cdn.example/a.png", "alt": "Sign-in, light" }] } }),
        json!({ "type": "block", "body": { "block": "chart", "title": "Coverage", "unit": "%", "bars": [{ "label": "auth", "before": 61.5, "after": 84.0 }] } }),
        json!({ "type": "block", "body": { "block": "meeting", "title": "Auth review", "when": "2026-12-03T15:00:00-08:00", "where": "Zoom", "attendees": ["@ada"] } }),
        json!({ "type": "block", "body": { "block": "poll", "question": "Postgres host?", "options": [{ "id": "neon", "label": "Neon" }, { "id": "rds", "label": "RDS" }] } }),
        json!({ "type": "block", "body": { "block": "checklist", "title": "Groceries", "items": [{ "id": "milk", "label": "Milk" }] } }),
        json!({ "type": "block", "body": { "block": "slots", "prompt": "Dinner for four?", "slots": [{ "id": "fri", "at": "2026-12-04T19:00:00-08:00" }] } }),
        json!({ "type": "block", "body": { "block": "receipt", "place": "Trader Joe's", "currency": "USD",
            "lines": [{ "label": "Milk", "amount": 499 }], "split": [{ "handle": "@ada", "amount": 250 }] } }),
        json!({ "type": "block", "body": { "block": "flight", "airline": "United", "number": "UA 1234",
            "from": { "code": "SFO", "city": "San Francisco", "at": "2026-12-20T08:00:00-08:00" },
            "to": { "code": "JFK", "city": "New York", "at": "2026-12-20T16:30:00-05:00" }, "seat": "14C" } }),
        json!({ "type": "block", "body": { "block": "agenda", "title": "Offsite", "items": [{ "at": "2026-12-05T09:00:00-08:00", "label": "Kickoff" }] } }),
        json!({ "type": "block", "body": { "block": "html", "id": "page", "title": "Sign-in", "html": "<h1>Sign in</h1>" } }),
        json!({ "type": "block", "body": { "block": "mermaid", "id": "flow", "title": "Auth", "source": "graph TD; A-->B" } }),
        json!({ "type": "block", "body": { "block": "doc", "id": "notes", "title": "Notes", "markdown": "Hello **there**" } }),
        json!({ "type": "block", "body": { "block": "svg", "id": "mark", "title": "Mark", "svg": "<svg viewBox=\"0 0 10 10\"></svg>" } }),
        json!({ "type": "block", "body": { "block": "code", "id": "main", "title": "main", "language": "rust", "path": "src/main.rs", "source": "fn main() {}" } }),
        json!({ "type": "block", "body": { "block": "table", "id": "board", "title": "Launch",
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
            ] }] } }),
        json!({ "type": "block", "body": { "block": "vega", "id": "bars", "title": "Coverage",
            "spec": { "mark": "bar", "data": { "values": [{ "x": "auth", "y": 84 }] }, "encoding": { "x": { "field": "x", "type": "nominal" }, "y": { "field": "y", "type": "quantitative" } } } } }),
        json!({ "type": "action", "body": { "action": "approve" }, "correlation_id": "msg_01KAXWB0000000000000000001" }),
        json!({ "type": "action", "body": { "action": "vote", "option_id": "neon" }, "correlation_id": "msg_01KAXWB0000000000000000001" }),
        json!({ "type": "action", "body": { "action": "pick_slot", "slot_id": "fri" }, "correlation_id": "msg_01KAXWB0000000000000000001" }),
        json!({ "type": "action", "body": { "action": "uncheck", "item_id": "milk" }, "correlation_id": "msg_01KAXWB0000000000000000001" }),
    ];

    for sample in samples {
        let parsed = draft(sample.clone());
        assert_eq!(
            parsed.v, FORMAT_VERSION,
            "v defaults to the current version"
        );
        parsed
            .validate()
            .unwrap_or_else(|e| panic!("{sample}: {e}"));

        // The stored form (type + body) reads back to the same content.
        let back = Content::from_parts(parsed.content.kind(), parsed.content.body()).unwrap();
        assert_eq!(back, parsed.content);

        let mut wire = serde_json::to_value(&parsed).unwrap();
        assert_eq!(wire["v"], FORMAT_VERSION);
        wire.as_object_mut().unwrap().remove("v");
        assert_eq!(wire, sample);
    }
}

#[test]
fn parsing_is_strict() {
    let parse = |v: Value| serde_json::from_value::<MessageDraft>(v).map_err(|e| e.to_string());

    let typo = parse(
        json!({ "type": "block", "body": { "block": "diff", "name": "a", "before": "", "after": "", "langauge": "rust" } }),
    );
    assert!(typo.unwrap_err().contains("langauge"));

    // An unknown kind parses (readers keep it) but never validates (writers can't send it).
    let unknown_block = draft(json!({ "type": "block", "body": { "block": "hologram" } }));
    let refused = unknown_block.validate().unwrap_err();
    assert_eq!(refused.path, "body.block");
    assert!(refused.message.contains("hologram"), "{refused}");

    let missing = parse(json!({ "type": "block", "body": { "block": "poll", "question": "?" } }));
    assert!(missing.unwrap_err().contains("options"));

    let money_as_float = parse(
        json!({ "type": "block", "body": { "block": "receipt", "place": "x", "currency": "USD",
        "lines": [{ "label": "a", "amount": 4.99 }], "split": [] } }),
    );
    assert!(money_as_float.is_err());
}

#[test]
fn validation_names_the_offending_field() {
    assert_eq!(
        error_path(json!({ "v": 2, "type": "text", "body": { "text": "hi" } })),
        "v"
    );
    assert_eq!(
        error_path(json!({ "type": "text", "body": { "text": "   " } })),
        "body.text"
    );
    assert_eq!(
        error_path(json!({ "type": "action", "body": { "action": "approve" } })),
        "correlation_id"
    );
    assert_eq!(
        error_path(
            json!({ "type": "block", "body": { "block": "poll", "question": "?",
            "options": [{ "id": "a", "label": "A" }, { "id": "a", "label": "B" }] } })
        ),
        "body.options[1].id"
    );
    assert_eq!(
        error_path(
            json!({ "type": "block", "body": { "block": "poll", "question": "?", "options": [{ "id": "a", "label": "A" }] } })
        ),
        "body.options"
    );
    assert_eq!(
        error_path(
            json!({ "type": "block", "body": { "block": "images", "images": [{ "src": "javascript:alert(1)", "alt": "x" }] } })
        ),
        "body.images[0].src"
    );
    assert_eq!(
        error_path(
            json!({ "type": "block", "body": { "block": "receipt", "place": "x", "currency": "usd",
            "lines": [{ "label": "a", "amount": 1 }], "split": [] } })
        ),
        "body.currency"
    );
    assert_eq!(
        error_path(
            json!({ "type": "block", "body": { "block": "flight", "airline": "U", "number": "1",
            "from": { "code": "SFO", "city": "SF", "at": "2026-12-20T08:00:00-08:00" },
            "to": { "code": "JFK", "city": "NY", "at": "2026-12-20T07:00:00-08:00" } } })
        ),
        "body.to.at"
    );
    assert_eq!(
        error_path(
            json!({ "type": "block", "body": { "block": "diff", "name": "a", "before": "", "after": "" }, "summary": "" })
        ),
        "summary"
    );
    assert_eq!(
        error_path(
            json!({ "type": "block", "body": { "block": "svg", "id": "m", "title": "M", "svg": "<img>" } })
        ),
        "body.svg"
    );
    assert_eq!(
        error_path(
            json!({ "type": "block", "body": { "block": "vega", "id": "c", "title": "C",
            "spec": { "mark": "bar", "data": { "url": "https://example.com/data.json" } } } })
        ),
        "body.spec.data"
    );
    assert_eq!(
        error_path(
            json!({ "type": "block", "body": { "block": "vega", "id": "c", "title": "C",
            "spec": { "signals": [], "marks": [] } } })
        ),
        "body.spec"
    );
    assert_eq!(
        error_path(
            json!({ "type": "block", "body": { "block": "table", "id": "t", "title": "T",
            "columns": [{ "id": "n", "name": "N", "kind": "number" }],
            "rows": [{ "id": "r", "cells": [{ "column": "n", "text": "nope" }] }] } })
        ),
        "body.rows[0].cells[0].text"
    );
    assert_eq!(
        error_path(
            json!({ "type": "block", "body": { "block": "table", "id": "t", "title": "T",
            "columns": [{ "id": "s", "name": "S", "kind": "select", "options": [{ "id": "a", "label": "A" }] }],
            "rows": [{ "id": "r", "cells": [{ "column": "s", "text": "missing" }] }] } })
        ),
        "body.rows[0].cells[0].text"
    );
}

#[test]
fn summaries_fall_back_to_the_content() {
    let pr = draft(
        json!({ "type": "block", "body": { "block": "pr", "number": 128, "title": "OAuth", "branch": "b", "checks": [], "reviewers": [] } }),
    );
    assert_eq!(pr.summary(), "PR #128: OAuth");

    let custom = MessageDraft {
        summary: Some("Opened the OAuth PR".into()),
        ..pr
    };
    assert_eq!(custom.summary(), "Opened the OAuth PR");

    // Text is always its own summary, whatever the sender claims.
    let text =
        draft(json!({ "type": "text", "body": { "text": "hello" }, "summary": "something else" }));
    assert_eq!(text.summary(), "hello");

    let long = draft(json!({ "type": "text", "body": { "text": "x".repeat(5_000) } }));
    assert_eq!(long.summary().chars().count(), 2_000);

    let file = draft(json!({
        "type": "block",
        "body": {
            "block": "file",
            "id": "shot",
            "file": "file_01ARZ3NDEKTSV4RRFFQ69G5FAV",
            "name": "notes.docx",
            "media_type": "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
            "kind": "docx"
        }
    }));
    assert_eq!(file.summary(), "File: notes.docx");

    let vote = Content::Action(Action::Vote {
        option_id: "neon".into(),
    });
    assert_eq!(vote.default_summary(), "Voted for neon");
    assert_eq!(vote.kind(), MessageType::Action);
    assert!(matches!(
        Content::from_parts(
            MessageType::Block,
            json!({ "block": "tools", "items": ["Read"] })
        )
        .unwrap(),
        Content::Block(Block::Tools(_))
    ));
}

/// A reader on this build meets a block kind from a newer one: the message still decodes,
/// the block keeps its JSON, and writing it back changes nothing.
#[test]
fn unknown_block_kinds_decode_for_readers() {
    let body = json!({ "block": "hologram", "depth": 3, "layers": [{ "id": "a" }] });
    let content = Content::from_parts(MessageType::Block, body.clone()).unwrap();
    let Content::Block(Block::Unknown(unknown)) = &content else {
        panic!("expected an unknown block, got {content:?}");
    };
    assert_eq!(unknown.kind(), "hologram");
    assert_eq!(content.body(), body);
    assert_eq!(content.default_summary(), "A hologram block");

    // A whole message with one carries its summary through.
    let message = draft(json!({ "type": "block", "summary": "A hologram", "body": body }));
    assert_eq!(message.summary(), "A hologram");
    let wire = serde_json::to_value(&message).unwrap();
    assert_eq!(wire["body"], body);
}

/// A known kind with a bad body still fails with its own error, not as an unknown kind.
#[test]
fn known_block_kinds_keep_their_errors() {
    let parse = |v: Value| serde_json::from_value::<MessageDraft>(v).map_err(|e| e.to_string());
    let err = parse(json!({ "type": "block", "body": { "block": "poll", "question": "?" } }))
        .unwrap_err();
    assert!(err.contains("options"), "{err}");
    let err = parse(json!({ "type": "block", "body": { "items": ["Read"] } })).unwrap_err();
    assert!(err.contains("block"), "{err}");
}

/// `BLOCK_KINDS` lists exactly the kinds in the published schema.
#[test]
fn block_kinds_match_the_schema() {
    let schema = serde_json::to_value(schemars::schema_for!(Block)).unwrap();
    let mut kinds: Vec<String> = schema["oneOf"]
        .as_array()
        .unwrap()
        .iter()
        .map(|variant| {
            variant["properties"]["block"]["const"]
                .as_str()
                .unwrap()
                .to_owned()
        })
        .collect();
    kinds.sort();
    let mut listed: Vec<String> = rtp::BLOCK_KINDS.iter().map(|k| (*k).to_owned()).collect();
    listed.sort();
    assert_eq!(kinds, listed);
}
