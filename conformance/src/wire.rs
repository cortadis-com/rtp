//! Serializable mirrors of the wire shapes the crate `rtp` only reads, or leaves to the
//! server: client frames (`rtp::frames::ClientFrame` is deserialize-only), server frames
//! and the REST error body. They are built from the crate's own types, so a fixture that
//! round-trips through them round-trips through `rtp`.

use rtp::errors::Code;
use rtp::{AgentId, Envelope, MessageDraft, MessageId, Principal, RoomId, Trust};
use serde::{Deserialize, Serialize};
use serde_json::Value;

fn is_false(b: &bool) -> bool {
    !*b
}

/// A frame the client sends (`socket.schema.json#/$defs/ClientFrame`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum ClientFrame {
    Subscribe {
        room: RoomId,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        after: Option<i64>,
    },
    Unsubscribe {
        room: RoomId,
    },
    Send(Box<SendFrame>),
    Update {
        id: MessageId,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        text: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        append: Option<String>,
        #[serde(default, skip_serializing_if = "is_false")]
        done: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        client_id: Option<String>,
    },
    Typing {
        room: RoomId,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        text: Option<String>,
    },
    Ack {
        room: RoomId,
        seq: i64,
    },
    Ping,
}

/// A `send` frame: a draft plus its room.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SendFrame {
    pub room: RoomId,
    #[serde(default, skip_serializing_if = "is_false")]
    pub streaming: bool,
    #[serde(flatten)]
    pub draft: MessageDraft,
}

/// A frame the server sends (`socket.schema.json#/$defs/ServerFrame`). Product payloads
/// (`request`, `letter`, an inbox room) stay JSON; the schema checks them.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum ServerFrame {
    Event {
        message: Box<Envelope>,
    },
    Edited {
        room: RoomId,
        message: Box<Envelope>,
    },
    State {
        room: RoomId,
        message_id: MessageId,
        state: Value,
    },
    Subscribed {
        room: RoomId,
        seq: i64,
    },
    Unsubscribed {
        room: RoomId,
        reason: String,
    },
    Typing {
        room: RoomId,
        from: Principal,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        text: Option<String>,
    },
    Inbox {
        needs_you: u64,
        rooms: Vec<Value>,
    },
    Sent {
        client_id: Option<String>,
        id: MessageId,
    },
    Updated {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        client_id: Option<String>,
        id: MessageId,
        streaming: bool,
    },
    Request {
        request: Value,
    },
    Letter {
        agent: AgentId,
        trust: Trust,
        letter: Value,
    },
    /// v2 (section 6B): the thread in `room` was offered to this agent as offer `offer`,
    /// until `ends` (RFC 3339).
    Offer {
        room: RoomId,
        thread: MessageId,
        offer: u32,
        ends: String,
    },
    Error {
        code: Code,
        message: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        op_ref: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        client_id: Option<String>,
    },
    Pong,
}

/// A REST error: `{ "error": { code, message } }`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ErrorBody {
    pub error: ErrorDetail,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ErrorDetail {
    pub code: Code,
    pub message: String,
}
