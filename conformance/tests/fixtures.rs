//! The golden fixtures in `conformance/fixtures/`: they are current, each one round-trips
//! through the crate's types and validates against `schemas/`, and together they cover
//! every message type, block kind, action kind, socket op and error code.
//!
//! Regenerate with `UPDATE_FIXTURES=1 cargo test -p rtp-conformance --test fixtures`.

use rtp::BLOCK_KINDS;
use rtp::errors::Code;
use rtp_conformance::fixtures::{self, Fixture};
use rtp_conformance::schema::{SOCKET, Schemas};
use serde_json::Value;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

fn dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("fixtures")
}

fn pretty(value: &Value) -> String {
    serde_json::to_string_pretty(value).unwrap() + "\n"
}

fn on_disk(root: &Path) -> BTreeSet<String> {
    fn walk(root: &Path, at: &Path, out: &mut BTreeSet<String>) {
        for entry in std::fs::read_dir(at).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                walk(root, &path, out);
            } else if path.extension().is_some_and(|e| e == "json") {
                let rel = path.strip_prefix(root).unwrap().to_string_lossy();
                out.insert(rel.replace('\\', "/"));
            }
        }
    }
    let mut out = BTreeSet::new();
    if root.exists() {
        walk(root, root, &mut out);
    }
    out
}

#[test]
fn fixtures_are_current() {
    let generated = fixtures::generate();
    let manifest = fixtures::manifest(&generated);
    let root = dir();
    if std::env::var_os("UPDATE_FIXTURES").is_some() {
        if root.exists() {
            std::fs::remove_dir_all(&root).unwrap();
        }
        for f in &generated {
            let path = root.join(&f.path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, pretty(&f.value)).unwrap();
        }
        std::fs::write(root.join("manifest.json"), pretty(&manifest)).unwrap();
    }

    let mut expected: BTreeSet<String> = generated.iter().map(|f| f.path.clone()).collect();
    expected.insert("manifest.json".into());
    assert_eq!(
        on_disk(&root),
        expected,
        "conformance/fixtures/ has stray or missing files; rerun with UPDATE_FIXTURES=1"
    );
    for f in &generated {
        let text = std::fs::read_to_string(root.join(&f.path)).unwrap();
        assert!(
            text == pretty(&f.value),
            "fixtures/{} is stale; rerun with UPDATE_FIXTURES=1",
            f.path
        );
    }
    let text = std::fs::read_to_string(root.join("manifest.json")).unwrap();
    assert!(
        text == pretty(&manifest),
        "fixtures/manifest.json is stale; rerun with UPDATE_FIXTURES=1"
    );
}

/// Read every fixture the manifest lists, from disk.
fn load() -> Vec<Fixture> {
    let root = dir();
    let manifest: Value =
        serde_json::from_str(&std::fs::read_to_string(root.join("manifest.json")).unwrap())
            .unwrap();
    manifest["fixtures"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| {
            let path = entry["path"].as_str().unwrap().to_owned();
            let shape = fixtures::shape_for(entry["schema"].as_str().unwrap())
                .unwrap_or_else(|| panic!("{path}: unknown schema {}", entry["schema"]));
            let value = serde_json::from_str(&std::fs::read_to_string(root.join(&path)).unwrap())
                .unwrap_or_else(|e| panic!("{path}: {e}"));
            Fixture { path, shape, value }
        })
        .collect()
}

#[test]
fn every_fixture_round_trips_and_validates() {
    let schemas = Schemas::new();
    let fixtures = load();
    assert_eq!(fixtures.len(), fixtures::generate().len());
    let mut failures = Vec::new();
    for f in &fixtures {
        match fixtures::round_trip(f.shape, &f.value) {
            Ok(back) if back == f.value => {}
            Ok(back) => failures.push(format!("{}: round trip changed it to {back}", f.path)),
            Err(e) => failures.push(format!("{}: does not parse: {e}", f.path)),
        }
        if let Err(e) = schemas.check(f.shape, &f.value) {
            failures.push(format!("{}: {e}", f.path));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// A schema accepts what it should and refuses what it should: a fixture with a broken
/// field fails, so the validation above has teeth.
#[test]
fn validation_refuses_broken_fixtures() {
    let schemas = Schemas::new();
    for f in load() {
        let mut broken = f.value.clone();
        let obj = broken.as_object_mut().unwrap();
        // Every shape tags itself with one of these; a bogus tag fits no branch.
        for tag in ["op", "type", "error"] {
            if obj.contains_key(tag) {
                obj.insert(tag.into(), Value::from("bogus"));
                break;
            }
        }
        assert!(
            schemas.check(f.shape, &broken).is_err(),
            "{}: a bogus tag still validates",
            f.path
        );
    }
}

fn ops(def: &str) -> BTreeSet<String> {
    let schema: Value = serde_json::from_str(SOCKET).unwrap();
    schema
        .pointer(&format!("/$defs/{def}/discriminator/mapping"))
        .and_then(Value::as_object)
        .unwrap()
        .keys()
        .cloned()
        .collect()
}

fn stems(prefix: &str) -> BTreeSet<String> {
    fixtures::generate()
        .into_iter()
        .filter_map(|f| {
            f.path
                .strip_prefix(prefix)
                .and_then(|s| s.strip_suffix(".json"))
                .map(str::to_owned)
        })
        .collect()
}

#[test]
fn fixtures_cover_every_kind_op_and_code() {
    let blocks: BTreeSet<String> = BLOCK_KINDS
        .iter()
        .chain(&["approval-context"])
        .map(|s| s.to_string())
        .collect();
    assert_eq!(
        stems("block/"),
        blocks,
        "one fixture per block kind, plus an approval with context"
    );

    let types: BTreeSet<String> = ["text", "event", "block", "action"]
        .map(String::from)
        .into();
    assert_eq!(stems("message/"), types, "one fixture per message type");
    assert!(
        types.is_subset(&stems("envelope/")),
        "one envelope per message type"
    );

    assert_eq!(
        stems("action/"),
        ops("Action"),
        "one fixture per action kind"
    );
    assert_eq!(
        stems("socket/client/"),
        ops("ClientFrame"),
        "one fixture per client op"
    );

    let server: BTreeSet<String> = stems("socket/server/")
        .into_iter()
        .filter(|s| !s.starts_with("error-"))
        .collect();
    assert_eq!(server, ops("ServerFrame"), "one fixture per server op");

    let socket_errors: BTreeSet<String> = stems("socket/server/error-");
    let socket_codes: BTreeSet<String> = fixtures::socket_codes().into_iter().collect();
    assert_eq!(
        socket_errors, socket_codes,
        "one socket error frame per socket code"
    );

    let codes: BTreeSet<String> = Code::ALL.iter().map(|c| c.as_str().to_owned()).collect();
    assert_eq!(stems("error/"), codes, "one REST error body per code");
}
