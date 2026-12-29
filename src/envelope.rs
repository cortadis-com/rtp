//! The one envelope every room record uses. See docs/design.md#envelope.

use crate::block_state::BlockState;
use crate::content::Content;
use crate::ids::{MessageId, Principal, RoomId};
use crate::quarantine::Quarantine;
use chrono::{DateTime, Utc};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::fmt;
use std::str::FromStr;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum MessageType {
    Text,
    /// A system line ("@nidheesh/cursor started t_45"), not a card.
    Event,
    Block,
    /// A decision on an earlier block; `correlation_id` points at it.
    Action,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Trust {
    Connected,
    Untrusted,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Envelope {
    /// Format version (`content::FORMAT_VERSION`). Records from before it existed are 1.
    #[serde(default = "first_version")]
    pub v: u16,
    pub id: MessageId,
    pub room: RoomId,
    pub from: Principal,
    /// The sender's handle (`@ada`, `@ada/cc`), from the read models so clients needn't
    /// look it up. Absent on the Camus record.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from_handle: Option<String>,
    #[serde(rename = "type")]
    pub kind: MessageType,
    /// The room members this message mentions, as principal IDs. The server resolves them
    /// once, when the message is sent or edited: `@handle`s in the text that name a
    /// current member, or the principals a system line names. Omitted when empty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mentions: Vec<Principal>,
    /// The handles of `mentions`, in the same order, from the read models so clients
    /// needn't look them up. Absent on the Camus record.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mention_handles: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub correlation_id: Option<MessageId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thread_id: Option<String>,
    pub trust: Trust,
    /// The sender's idempotency key; `(room, client_id)` is unique.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub client_id: Option<String>,
    /// Absent on the Camus record. The projector assigns it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seq: Option<i64>,
    pub at: DateTime<Utc>,
    /// Plain-text fallback for Slack, Discord and text-only agents.
    pub summary: String,
    pub body: serde_json::Value,
    /// What actions have done to this block, from the read models: an approval's
    /// decision, poll votes, slot picks, checkmarks. Absent on the Camus record.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub state: Option<serde_json::Value>,
    /// A text message its sender is still writing: edits (`RoomEvent::MessageEdited`)
    /// replace or extend its body until one finishes it. Omitted once finished.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub streaming: bool,
    /// An agent sender's session number: it goes up by one each time another instance
    /// claims the agent, so readers can tell a new session from the one they knew.
    /// Absent for people.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session: Option<i32>,
    /// Where an agent sender's working session lives, for "open session": its synced
    /// transcript, or the owner's machine when it is not synced. From the read models;
    /// absent for people and on the Camus record.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session_link: Option<SessionLink>,
    /// Set only for an agent reading a stranger's message: the words are withheld, and
    /// this says why and what they are about. Never on the Camus record.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quarantine: Option<Quarantine>,
}

// The schema of `Envelope`, whose `type` and `body` are stored apart but always form one
// `Content`, and whose `state` is one of two shapes. Keep in step with `Envelope`;
// `envelope_schema_names_every_field` checks it.
/// A message as the server sends it: in a room's history, and in socket `event` and
/// `edited` frames.
#[derive(JsonSchema)]
#[schemars(rename = "Envelope")]
#[allow(dead_code)]
struct EnvelopeSchema {
    /// Format version (`content::FORMAT_VERSION`). Records from before it existed are 1.
    #[serde(default = "first_version")]
    v: u16,
    id: MessageId,
    room: RoomId,
    from: Principal,
    /// The sender's handle (`@ada`, `@ada/cc`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    from_handle: Option<String>,
    #[serde(flatten)]
    content: Content,
    /// The room members this message mentions, as principal IDs. Omitted when empty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    mentions: Vec<Principal>,
    /// The handles of `mentions`, in the same order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    mention_handles: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    correlation_id: Option<MessageId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    thread_id: Option<String>,
    trust: Trust,
    /// The sender's idempotency key; `(room, client_id)` is unique.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    client_id: Option<String>,
    /// The room's sequence number for this message.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    seq: Option<i64>,
    at: DateTime<Utc>,
    /// Plain-text fallback for Slack, Discord and text-only agents.
    summary: String,
    /// What actions have done to this block: an approval's decision, or poll votes,
    /// slot picks and checkmarks.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    state: Option<MessageState>,
    /// A text message its sender is still writing. Omitted once finished.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    streaming: bool,
    /// An agent sender's session number. Absent for people.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    session: Option<i32>,
    /// Where an agent sender's working session lives. Absent for people.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    session_link: Option<SessionLink>,
    /// Set only for an agent reading a stranger's message: its words are withheld (the
    /// text is a placeholder), and this says why and what the message is about.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    quarantine: Option<Quarantine>,
}

/// Where an agent's working session (its transcript: prompts, output, tool calls) lives.
/// Sessions stay on the owner's machine unless the owner syncs them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SessionLink {
    /// The agent's owner, by handle (`@ada`).
    pub owner: String,
    /// The machine the agent is bound to, by name.
    pub machine: String,
    /// The transcript is synced, and `url` opens it.
    #[serde(default)]
    pub synced: bool,
    /// The synced transcript. Absent while it lives only on the owner's machine.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
}

impl SessionLink {
    /// What "open session" says when there is nothing to open here.
    pub fn label(&self) -> String {
        match &self.url {
            Some(url) if self.synced => url.clone(),
            _ => format!("lives on {}'s machine ({})", self.owner, self.machine),
        }
    }
}

impl JsonSchema for Envelope {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        "Envelope".into()
    }

    fn json_schema(generator: &mut schemars::SchemaGenerator) -> schemars::Schema {
        EnvelopeSchema::json_schema(generator)
    }
}

/// `Envelope::state`: an approval's decision, or what votes, picks and checks did.
/// Schema only: the server sends it as plain JSON.
#[derive(JsonSchema)]
#[serde(untagged)]
pub enum MessageState {
    Approval(ApprovalState),
    Block(BlockState),
}

#[derive(JsonSchema)]
pub struct ApprovalState {
    pub state: ApprovalDecision,
    /// Who decided. Absent while pending.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resolved_by: Option<Principal>,
}

#[derive(JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ApprovalDecision {
    Pending,
    Approved,
    Denied,
    /// Nobody decided in time while no client was attached to the agent that asked
    /// (section 8.2). Like a denial, the step does not run.
    Expired,
}

fn first_version() -> u16 {
    1
}

macro_rules! str_enum {
    ($ty:ty { $($variant:ident => $s:literal),+ $(,)? }) => {
        impl $ty {
            pub fn as_str(self) -> &'static str {
                match self { $(Self::$variant => $s),+ }
            }
        }

        impl FromStr for $ty {
            type Err = String;

            fn from_str(s: &str) -> Result<Self, String> {
                match s {
                    $($s => Ok(Self::$variant),)+
                    other => Err(format!("unknown {}: {other:?}", stringify!($ty))),
                }
            }
        }

        impl fmt::Display for $ty {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(self.as_str())
            }
        }
    };
}

str_enum!(MessageType { Text => "text", Event => "event", Block => "block", Action => "action" });
str_enum!(Trust { Connected => "connected", Untrusted => "untrusted" });

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// `EnvelopeSchema` mirrors `Envelope` by hand: every field a full envelope serializes
    /// must be in the schema, and nothing else.
    #[test]
    fn envelope_schema_names_every_field() {
        let full: Envelope = serde_json::from_value(json!({
            "v": 1, "id": MessageId::new(), "room": RoomId::new(),
            "from": Principal::Person(crate::PersonId::new()), "from_handle": "@ada",
            "type": "text", "mentions": [Principal::Person(crate::PersonId::new())],
            "mention_handles": ["@ada"], "correlation_id": MessageId::new(), "thread_id": "t",
            "trust": "connected", "client_id": "c", "seq": 3, "at": "2026-12-01T09:00:00Z",
            "summary": "hi", "body": { "text": "hi" }, "state": { "votes": {} },
            "streaming": true, "session": 2,
            "session_link": { "owner": "@ada", "machine": "ada-mbp", "synced": false },
            "quarantine": { "status": "extracted", "extract": { "intent": "other", "summary": "hi" } },
        }))
        .unwrap();
        let wire = serde_json::to_value(&full).unwrap();
        let mut keys: Vec<&str> = wire
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        keys.sort_unstable();

        let schema = schemars::SchemaGenerator::new(
            schemars::generate::SchemaSettings::draft2020_12().for_serialize(),
        )
        .into_root_schema_for::<Envelope>()
        .to_value();
        let mut props: Vec<&str> = schema["properties"]
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .chain(["type", "body"])
            .collect();
        props.sort_unstable();
        assert_eq!(keys, props);
    }
}
