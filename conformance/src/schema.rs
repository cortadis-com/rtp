//! Validators built from the normative schemas in `schemas/`.

use jsonschema::Validator;
use serde_json::{Value, json};

/// `schemas/message.schema.json`: a `MessageDraft`.
pub const MESSAGE: &str = include_str!("../../schemas/message.schema.json");
/// `schemas/socket.schema.json`: client and server frames, and the envelope.
pub const SOCKET: &str = include_str!("../../schemas/socket.schema.json");
/// `schemas/errors.schema.json`: the closed set of error codes.
pub const ERRORS: &str = include_str!("../../schemas/errors.schema.json");

/// Which schema a value must fit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shape {
    /// `message.schema.json`.
    Draft,
    /// `socket.schema.json#/$defs/Envelope`.
    Envelope,
    /// `socket.schema.json#/$defs/ClientFrame`.
    ClientFrame,
    /// `socket.schema.json#/$defs/ServerFrame`.
    ServerFrame,
    /// A REST error body, `{ "error": { code, message } }`, with `code` from
    /// `errors.schema.json`.
    ErrorBody,
}

impl Shape {
    pub const ALL: [Shape; 5] = [
        Shape::Draft,
        Shape::Envelope,
        Shape::ClientFrame,
        Shape::ServerFrame,
        Shape::ErrorBody,
    ];

    /// Where the schema lives, as the fixture manifest names it.
    pub fn schema_ref(self) -> &'static str {
        match self {
            Shape::Draft => "schemas/message.schema.json",
            Shape::Envelope => "schemas/socket.schema.json#/$defs/Envelope",
            Shape::ClientFrame => "schemas/socket.schema.json#/$defs/ClientFrame",
            Shape::ServerFrame => "schemas/socket.schema.json#/$defs/ServerFrame",
            Shape::ErrorBody => "schemas/errors.schema.json (as error.code)",
        }
    }
}

/// The compiled validators.
pub struct Schemas {
    draft: Validator,
    envelope: Validator,
    client_frame: Validator,
    server_frame: Validator,
    error_body: Validator,
}

fn parse(text: &str) -> Value {
    serde_json::from_str(text).expect("the embedded schemas are JSON")
}

/// The socket schema with its root pointed at one of its `$defs`.
fn socket_def(name: &str) -> Value {
    let mut root = parse(SOCKET);
    let obj = root
        .as_object_mut()
        .expect("the socket schema is an object");
    obj.remove("oneOf");
    obj.remove("title");
    obj.remove("description");
    obj.insert("$ref".into(), json!(format!("#/$defs/{name}")));
    root
}

fn error_body() -> Value {
    let mut codes = parse(ERRORS);
    let obj = codes
        .as_object_mut()
        .expect("the errors schema is an object");
    obj.remove("$schema");
    json!({
        "$schema": "https://json-schema.org/draft/2020-12/schema",
        "type": "object",
        "required": ["error"],
        "additionalProperties": false,
        "properties": {
            "error": {
                "type": "object",
                "required": ["code", "message"],
                "properties": { "code": codes, "message": { "type": "string" } }
            }
        }
    })
}

fn compile(schema: &Value) -> Validator {
    jsonschema::draft202012::new(schema).expect("the schemas compile")
}

impl Default for Schemas {
    fn default() -> Self {
        Self::new()
    }
}

impl Schemas {
    pub fn new() -> Self {
        Schemas {
            draft: compile(&parse(MESSAGE)),
            envelope: compile(&socket_def("Envelope")),
            client_frame: compile(&socket_def("ClientFrame")),
            server_frame: compile(&socket_def("ServerFrame")),
            error_body: compile(&error_body()),
        }
    }

    fn validator(&self, shape: Shape) -> &Validator {
        match shape {
            Shape::Draft => &self.draft,
            Shape::Envelope => &self.envelope,
            Shape::ClientFrame => &self.client_frame,
            Shape::ServerFrame => &self.server_frame,
            Shape::ErrorBody => &self.error_body,
        }
    }

    /// `Ok` when `value` fits, else every violation with its path.
    pub fn check(&self, shape: Shape, value: &Value) -> Result<(), String> {
        let errors: Vec<String> = self
            .validator(shape)
            .iter_errors(value)
            .map(|e| format!("{} (at `{}`)", e, e.instance_path))
            .collect();
        if errors.is_empty() {
            Ok(())
        } else {
            Err(errors.join("; "))
        }
    }
}
