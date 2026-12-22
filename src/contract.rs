//! Shared machinery for the published contracts every SDK is generated from:
//! `schemas/openapi.json` (REST) and `schemas/socket.schema.json` (realtime frames).
//!
//! Types describe themselves with `schemars`. A type can read differently on the way in
//! and on the way out (`#[serde(default)]` makes a field optional to send, while
//! `skip_serializing_if` makes it optional to receive), so `Contract` keeps two
//! generators and names a type's request shape `<Name>Input` only where the two differ.
//! `tag_unions` then marks every internally tagged enum as a discriminated union, so
//! generated clients get exhaustive variants.

use schemars::generate::SchemaSettings;
use schemars::{JsonSchema, SchemaGenerator};
use serde_json::{Map, Value, json};
use std::collections::BTreeSet;

/// Collects request (deserialized) and response (serialized) schemas into one set of
/// definitions under `definitions_path`.
pub struct Contract {
    path: String,
    de: SchemaGenerator,
    ser: SchemaGenerator,
}

/// The merged definitions, and how to point a request schema at them.
pub struct Definitions {
    path: String,
    /// Names whose request shape differs from the response shape; requests use
    /// `<name>Input`.
    renamed: BTreeSet<String>,
    pub schemas: Map<String, Value>,
}

impl Contract {
    pub fn new(definitions_path: &str) -> Self {
        let settings = |s: SchemaSettings| {
            s.with(|s| {
                s.definitions_path = definitions_path.to_owned().into();
                s.meta_schema = None;
            })
        };
        Self {
            path: definitions_path.to_owned(),
            de: settings(SchemaSettings::draft2020_12()).into_generator(),
            ser: settings(SchemaSettings::draft2020_12().for_serialize()).into_generator(),
        }
    }

    /// `T` as a client sends it. Pass the result through `Definitions::input`.
    pub fn input<T: JsonSchema + ?Sized>(&mut self) -> Value {
        self.de.subschema_for::<T>().to_value()
    }

    /// `T` as the server sends it.
    pub fn output<T: JsonSchema + ?Sized>(&mut self) -> Value {
        self.ser.subschema_for::<T>().to_value()
    }

    pub fn finish(mut self) -> Definitions {
        let de = self.de.take_definitions(true);
        let ser = self.ser.take_definitions(true);
        let mut defs = Definitions {
            path: self.path,
            renamed: BTreeSet::new(),
            schemas: Map::new(),
        };
        // Renaming one type changes every request schema that refers to it, so repeat
        // until nothing else differs.
        loop {
            let differs: Vec<String> = de
                .iter()
                .filter(|(name, _)| !defs.renamed.contains(*name))
                .filter(|(name, schema)| {
                    ser.get(*name)
                        .is_some_and(|out| *out != defs.input((*schema).clone()))
                })
                .map(|(name, _)| name.clone())
                .collect();
            if differs.is_empty() {
                break;
            }
            defs.renamed.extend(differs);
        }
        let mut schemas = ser;
        for (name, schema) in &de {
            let schema = defs.input(schema.clone());
            if defs.renamed.contains(name) {
                schemas.insert(format!("{name}Input"), schema);
            } else if !schemas.contains_key(name) {
                schemas.insert(name.clone(), schema);
            }
        }
        defs.schemas = schemas;
        defs
    }
}

impl Definitions {
    /// Point a schema from `Contract::input` at the request shapes.
    pub fn input(&self, mut schema: Value) -> Value {
        rewrite_refs(&mut schema, &|r| {
            let name = r.strip_prefix(self.path.as_str())?;
            self.renamed
                .contains(name)
                .then(|| format!("{}{name}Input", self.path))
        });
        schema
    }
}

/// Rewrite every `$ref` for which `map` returns a new target.
pub fn rewrite_refs(value: &mut Value, map: &dyn Fn(&str) -> Option<String>) {
    match value {
        Value::Object(obj) => {
            for (key, v) in obj.iter_mut() {
                if key == "$ref"
                    && let Value::String(r) = v
                {
                    if let Some(new) = map(r) {
                        *r = new;
                    }
                } else {
                    rewrite_refs(v, map);
                }
            }
        }
        Value::Array(items) => items.iter_mut().for_each(|v| rewrite_refs(v, map)),
        _ => {}
    }
}

/// Every `$ref` in `value`.
pub fn refs(value: &Value, out: &mut BTreeSet<String>) {
    match value {
        Value::Object(obj) => {
            for (key, v) in obj {
                match (key.as_str(), v) {
                    ("$ref", Value::String(r)) => {
                        out.insert(r.clone());
                    }
                    _ => refs(v, out),
                }
            }
        }
        Value::Array(items) => items.iter().for_each(|v| refs(v, out)),
        _ => {}
    }
}

/// The definitions reachable from `roots` (by `$ref` under `path`), and nothing else.
pub fn prune(schemas: &mut Map<String, Value>, roots: &Value, path: &str) {
    let mut keep = BTreeSet::new();
    let mut todo = BTreeSet::new();
    refs(roots, &mut todo);
    while let Some(r) = todo.pop_first() {
        let Some(name) = r.strip_prefix(path) else {
            continue;
        };
        if !keep.insert(name.to_owned()) {
            continue;
        }
        if let Some(schema) = schemas.get(name) {
            refs(schema, &mut todo);
        }
    }
    schemas.retain(|name, _| keep.contains(name));
}

/// The property every variant fixes with `const`, and each variant's value for it.
fn tag_of(variants: &[Value]) -> Option<(String, Vec<String>)> {
    let first = variants.first()?.get("properties")?.as_object()?;
    'candidates: for (prop, _) in first {
        let mut values = Vec::new();
        for variant in variants {
            let required = variant.get("required").and_then(Value::as_array);
            let constant = variant
                .get("properties")
                .and_then(|p| p.get(prop))
                .and_then(|p| p.get("const"))
                .and_then(Value::as_str);
            match (required, constant) {
                (Some(required), Some(c)) if required.iter().any(|r| r == prop.as_str()) => {
                    values.push(c.to_owned())
                }
                _ => continue 'candidates,
            }
        }
        let distinct: BTreeSet<_> = values.iter().collect();
        if distinct.len() == values.len() {
            return Some((prop.clone(), values));
        }
    }
    None
}

fn pascal(s: &str) -> String {
    s.split(['_', '-', '.', ' '])
        .filter(|w| !w.is_empty())
        .map(|w| {
            let mut c = w.chars();
            c.next()
                .map(|f| f.to_uppercase().chain(c).collect::<String>())
                .unwrap_or_default()
        })
        .collect()
}

/// Mark each definition that is a `oneOf` of objects told apart by one `const` property
/// (a `#[serde(tag = ...)]` enum) as a discriminated union: each variant becomes its own
/// definition `<Union><Variant>`, referenced from `oneOf`, with
/// `discriminator: { propertyName, mapping }`. Returns the unions it tagged.
pub fn tag_unions(schemas: &mut Map<String, Value>, path: &str) -> Vec<String> {
    let mut tagged = Vec::new();
    let names: Vec<String> = schemas.keys().cloned().collect();
    for name in names {
        let Some(variants) = schemas[&name]
            .get("oneOf")
            .and_then(Value::as_array)
            .cloned()
        else {
            continue;
        };
        let Some((prop, values)) = tag_of(&variants) else {
            continue;
        };
        let mut refs = Vec::new();
        let mut mapping = Map::new();
        for (variant, value) in variants.into_iter().zip(values) {
            let mut variant_name = format!("{name}{}", pascal(&value));
            while schemas.contains_key(&variant_name) {
                variant_name.push_str("Variant");
            }
            let r = format!("{path}{variant_name}");
            schemas.insert(variant_name, variant);
            mapping.insert(value, json!(r));
            refs.push(json!({ "$ref": r }));
        }
        let union = schemas[&name]
            .as_object_mut()
            .expect("a oneOf schema is an object");
        union.insert("oneOf".into(), Value::Array(refs));
        union.insert(
            "discriminator".into(),
            json!({ "propertyName": prop, "mapping": mapping }),
        );
        tagged.push(name);
    }
    tagged
}

/// Make each `oneOf` of documented string constants (an enum whose variants have doc
/// comments) a plain string `enum`, which every generator reads as one; the variants'
/// docs move into the description.
pub fn flatten_enums(value: &mut Value) {
    match value {
        Value::Object(obj) => {
            let consts: Option<Vec<(String, Option<String>)>> = obj
                .get("oneOf")
                .and_then(Value::as_array)
                .and_then(|variants| {
                    let mut out = Vec::new();
                    for v in variants {
                        let extra = v.as_object()?.keys().any(|k| {
                            !matches!(k.as_str(), "const" | "enum" | "type" | "description")
                        });
                        if extra || v.get("type").is_some_and(|t| t != "string") {
                            return None;
                        }
                        let doc = v
                            .get("description")
                            .and_then(Value::as_str)
                            .map(str::to_owned);
                        if let Some(c) = v.get("const") {
                            out.push((c.as_str()?.to_owned(), doc));
                        } else {
                            for c in v.get("enum")?.as_array()? {
                                out.push((c.as_str()?.to_owned(), doc.clone()));
                            }
                        }
                    }
                    Some(out)
                });
            if let Some(consts) = consts {
                obj.remove("oneOf");
                obj.insert("type".into(), json!("string"));
                obj.insert(
                    "enum".into(),
                    json!(consts.iter().map(|(c, _)| c).collect::<Vec<_>>()),
                );
                let notes: Vec<String> = consts
                    .iter()
                    .filter_map(|(c, d)| d.as_ref().map(|d| format!("- `{c}`: {d}")))
                    .collect();
                if !notes.is_empty() {
                    let head = obj
                        .get("description")
                        .and_then(Value::as_str)
                        .map(str::to_owned);
                    let text = head
                        .into_iter()
                        .chain([notes.join("\n")])
                        .collect::<Vec<_>>()
                        .join("\n\n");
                    obj.insert("description".into(), json!(text));
                }
            }
            obj.values_mut().for_each(flatten_enums);
        }
        Value::Array(items) => items.iter_mut().for_each(flatten_enums),
        _ => {}
    }
}

const SUBSCHEMA_LISTS: [&str; 4] = ["oneOf", "anyOf", "allOf", "prefixItems"];
const SUBSCHEMAS: [&str; 7] = [
    "items",
    "additionalProperties",
    "not",
    "contains",
    "if",
    "then",
    "else",
];
const SUBSCHEMA_MAPS: [&str; 4] = [
    "properties",
    "$defs",
    "patternProperties",
    "dependentSchemas",
];
/// Keywords that say what a value is. A schema with none of them accepts anything.
const TYPING: [&str; 8] = [
    "type", "$ref", "oneOf", "anyOf", "allOf", "enum", "const", "not",
];

/// JSON pointers of schemas that leave a value untyped: `{}`/`true`, an object with no
/// properties and no typed `additionalProperties`, `additionalProperties: true`, or an
/// array without `items`.
pub fn untyped(schema: &Value, pointer: &str, out: &mut Vec<String>) {
    let Some(obj) = schema.as_object() else {
        if schema == &Value::Bool(true) {
            out.push(pointer.to_owned());
        }
        return;
    };
    let types: Vec<&str> = match obj.get("type") {
        Some(Value::String(t)) => vec![t.as_str()],
        Some(Value::Array(ts)) => ts.iter().filter_map(Value::as_str).collect(),
        _ => vec![],
    };
    let is_open = |v: Option<&Value>| match v {
        None => true,
        Some(Value::Bool(b)) => *b,
        Some(Value::Object(o)) => o.is_empty(),
        _ => false,
    };
    let no_type = !TYPING.iter().any(|k| obj.contains_key(*k));
    let open_object = types.contains(&"object")
        && !obj.contains_key("properties")
        && is_open(obj.get("additionalProperties"));
    let open_array = types.contains(&"array") && !obj.contains_key("items");
    if no_type || open_object || open_array {
        out.push(pointer.to_owned());
    } else if obj.get("additionalProperties") == Some(&Value::Bool(true)) {
        out.push(format!("{pointer}/additionalProperties"));
    }
    let escape = |k: &str| k.replace('~', "~0").replace('/', "~1");
    for key in SUBSCHEMAS {
        if let Some(sub) = obj.get(key)
            && !(key == "additionalProperties" && sub.is_boolean())
        {
            untyped(sub, &format!("{pointer}/{key}"), out);
        }
    }
    for key in SUBSCHEMA_LISTS {
        if let Some(Value::Array(subs)) = obj.get(key) {
            for (i, sub) in subs.iter().enumerate() {
                untyped(sub, &format!("{pointer}/{key}/{i}"), out);
            }
        }
    }
    for key in SUBSCHEMA_MAPS {
        if let Some(Value::Object(subs)) = obj.get(key) {
            for (name, sub) in subs {
                untyped(sub, &format!("{pointer}/{key}/{}", escape(name)), out);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn internally_tagged_enums_become_discriminated_unions() {
        let mut schemas = Map::new();
        schemas.insert(
            "Frame".into(),
            json!({ "oneOf": [
                { "type": "object", "properties": { "op": { "const": "ping" } }, "required": ["op"] },
                { "type": "object", "properties": { "op": { "const": "send_it" }, "n": { "type": "integer" } }, "required": ["op", "n"] },
            ] }),
        );
        assert_eq!(tag_unions(&mut schemas, "#/$defs/"), ["Frame"]);
        assert_eq!(schemas["Frame"]["discriminator"]["propertyName"], "op");
        assert_eq!(
            schemas["Frame"]["discriminator"]["mapping"]["send_it"],
            "#/$defs/FrameSendIt"
        );
        assert_eq!(schemas["FramePing"]["properties"]["op"]["const"], "ping");
    }

    #[test]
    fn untyped_schemas_are_found() {
        let mut out = Vec::new();
        let schema = json!({ "type": "object", "properties": {
            "a": {}, "b": { "type": "object" }, "c": { "type": "array" },
            "d": { "type": "object", "additionalProperties": { "type": "string" } },
            "e": { "type": ["string", "null"] },
        } });
        untyped(&schema, "#", &mut out);
        assert_eq!(out, ["#/properties/a", "#/properties/b", "#/properties/c"]);
    }
}
