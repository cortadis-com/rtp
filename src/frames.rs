//! The socket frames of protocol v1 that carry no product payload: every client frame,
//! and the shapes server frames share. A server's own `ServerFrame` builds on these.

use crate::content::MessageDraft;
use crate::ids::{MessageId, RoomId};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// A frame the client sends.
#[derive(Deserialize, JsonSchema)]
#[serde(tag = "op", rename_all = "snake_case")]
#[allow(dead_code)]
pub enum ClientFrame {
    /// Start receiving a room's messages: everything after `after` (or the latest page),
    /// then live. Answered with `event`s and then `subscribed`.
    Subscribe(Subscribe),
    /// Stop receiving a room's messages.
    Unsubscribe(Unsubscribe),
    /// Post a message. Answered with `sent` or an `error` carrying the same `client_id`.
    /// With `streaming`, a text message stays open for `update`.
    Send(Box<SendFrame>),
    /// Replace or extend a streaming message you sent, or finish it. Answered with
    /// `updated` or an `error` carrying the same `client_id`; readers get `edited`.
    Update(UpdateFrame),
    /// Show others you are typing, with an optional working status.
    Typing(Typing),
    /// Mark a room read up to `seq`. Answered with `inbox`.
    Ack(Ack),
    /// Answered with `pong`.
    Ping,
}

#[derive(Deserialize, JsonSchema)]
pub struct Subscribe {
    pub room: RoomId,
    /// The last `seq` you saw; omit for the latest page.
    #[serde(default)]
    pub after: Option<i64>,
}

#[derive(Deserialize, JsonSchema)]
pub struct Unsubscribe {
    pub room: RoomId,
}

#[derive(Deserialize, JsonSchema)]
pub struct Typing {
    pub room: RoomId,
    /// A working status ("Reading src/auth.rs"), at most 120 characters.
    #[serde(default)]
    pub text: Option<String>,
}

#[derive(Deserialize, JsonSchema)]
pub struct Ack {
    pub room: RoomId,
    pub seq: i64,
}

/// A message draft plus its room. `client_id` is required here: it matches the reply.
#[derive(Deserialize, JsonSchema)]
#[schemars(transform = require_client_id)]
pub struct SendFrame {
    pub room: RoomId,
    /// Text only: keep the message open and grow it with `update`.
    #[serde(default)]
    pub streaming: bool,
    #[serde(flatten)]
    pub draft: MessageDraft,
}

/// Change a streaming message. Give `text` or `append`, `done`, or both.
#[derive(Deserialize, JsonSchema)]
pub struct UpdateFrame {
    pub id: MessageId,
    /// Replace the whole text. At most one of `text` and `append`.
    #[serde(default)]
    pub text: Option<String>,
    /// Add to the end of the text.
    #[serde(default)]
    pub append: Option<String>,
    /// Finish the message.
    #[serde(default)]
    pub done: bool,
    /// Echoed on the answer.
    #[serde(default)]
    pub client_id: Option<String>,
}

/// The session refuses a `send` without a `client_id`.
pub fn require_client_id(schema: &mut schemars::Schema) {
    if let Some(Value::Array(required)) = schema.get_mut("required") {
        required.push(json!("client_id"));
    }
    if let Some(client_id) = schema
        .get_mut("properties")
        .and_then(|p| p.get_mut("client_id"))
    {
        client_id["type"] = json!("string");
    }
}

#[derive(Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum UnsubscribeReason {
    Removed,
}

/// The stable error codes, the same ones REST uses.
#[derive(JsonSchema)]
#[serde(rename_all = "snake_case")]
#[allow(dead_code)]
pub enum ErrorCode {
    Unauthenticated,
    Forbidden,
    NotFound,
    Invalid,
    Conflict,
    RateLimited,
    Unavailable,
    Internal,
}

// One room's unread count, as the `inbox` frame lists it. A plain comment: the
// published schema has no description here.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct RoomUnread {
    #[schemars(with = "RoomId")]
    pub id: String,
    pub name: String,
    pub unread: i64,
}
