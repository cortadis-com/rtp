//! The closed set of error codes and the JSON Schema generated from it.

use rtp::errors::{self, Code};
use serde_json::Value;
use std::collections::BTreeSet;

fn listed(schema: &Value) -> BTreeSet<String> {
    schema["oneOf"]
        .as_array()
        .expect("the codes are a oneOf")
        .iter()
        .map(|c| {
            c["const"]
                .as_str()
                .expect("each code is a const")
                .to_owned()
        })
        .collect()
}

#[test]
fn the_schema_lists_every_code_once() {
    let schema = errors::schema();
    let codes = listed(&schema);
    assert_eq!(codes.len(), schema["oneOf"].as_array().unwrap().len());
    let all: BTreeSet<String> = Code::ALL.iter().map(|c| c.as_str().to_owned()).collect();
    assert_eq!(codes, all);
    for code in schema["oneOf"].as_array().unwrap() {
        assert!(code["description"].is_string(), "{code} has no description");
    }
}
