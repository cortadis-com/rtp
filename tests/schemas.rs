//! The schemas in `schemas/` this crate generates stay current, and the socket's error
//! codes come from the closed set. `socket.schema.json` and `mcp-tools.json` are generated
//! by the Cortadis server and synced here; only their error codes are checked.
//!
//! Regenerate with `UPDATE_SCHEMAS=1 cargo test --test schemas`.

use rtp::content::MessageDraft;
use rtp::errors::{self, Code};
use serde_json::Value;
use std::collections::BTreeSet;
use std::path::PathBuf;

fn schema_path(file: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("schemas")
        .join(file)
}

fn check(file: &str, generated: String) {
    let path = schema_path(file);
    if std::env::var_os("UPDATE_SCHEMAS").is_some() {
        std::fs::write(&path, &generated).unwrap();
    }
    let published = std::fs::read_to_string(&path).unwrap_or_default();
    assert!(
        published == generated,
        "schemas/{file} is stale; rerun with UPDATE_SCHEMAS=1"
    );
}

#[test]
fn message_schema_is_current() {
    let schema = schemars::schema_for!(MessageDraft);
    check(
        "message.schema.json",
        serde_json::to_string_pretty(&schema).unwrap() + "\n",
    );
}

#[test]
fn errors_schema_is_current() {
    check(
        "errors.schema.json",
        serde_json::to_string_pretty(&errors::schema()).unwrap() + "\n",
    );
}

#[test]
fn socket_codes_are_in_the_closed_set() {
    let all: BTreeSet<String> = Code::ALL.iter().map(|c| c.as_str().to_owned()).collect();
    let text = std::fs::read_to_string(schema_path("socket.schema.json")).unwrap();
    let schema: Value = serde_json::from_str(&text).unwrap();
    let codes = schema
        .pointer("/$defs/ErrorCode/enum")
        .and_then(Value::as_array)
        .expect("socket.schema.json has no ErrorCode");
    for code in codes {
        let code = code.as_str().unwrap();
        assert!(
            all.contains(code),
            "socket.schema.json names {code}, which errors.schema.json lacks"
        );
    }
}
