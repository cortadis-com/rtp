//! Event records. Every record has the same shape: `event_id`, `type`, `at`, `actor`,
//! plus the payload fields. A room's messages and their edits are room events.

use crate::envelope::Envelope;
use crate::ids::{EventId, MessageId, Principal, RoomId};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EventRecord<P> {
    pub event_id: EventId,
    pub at: DateTime<Utc>,
    pub actor: Principal,
    #[serde(flatten)]
    pub payload: P,
}

/// Records on `cortadis.room-events`, keyed by room ID.
// A wire record, built and read one at a time; boxing the envelope would buy nothing.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum RoomEvent {
    MessageSent {
        message: Envelope,
    },
    /// The sender changed a streaming message. Keyed by its room, so edits are ordered
    /// with the room's messages and always follow the one they change.
    MessageEdited {
        edit: MessageEdit,
    },
}

/// One edit to a streaming text message. The projector applies it to the stored body, so
/// appends made faster than the read model catches up are never lost.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MessageEdit {
    pub id: MessageId,
    pub room: RoomId,
    /// Replace the text with this.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    /// Then add this to the end.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub append: Option<String>,
    /// False finishes the message; it takes no edits after that.
    pub streaming: bool,
    /// The members the edited text mentions, resolved by the server. With `text` they
    /// replace the message's mentions; with only `append` they are added to them, since
    /// appending never removes a mention. Absent on edits from before mentions existed,
    /// which leave them as they are.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mentions: Option<Vec<Principal>>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::envelope::{MessageType, Trust};
    use crate::ids::AgentId;

    #[test]
    fn message_sent_record_has_flat_type_and_payload() {
        let actor = Principal::Agent(AgentId::new());
        let record = EventRecord {
            event_id: EventId::new(),
            at: Utc::now(),
            actor: actor.clone(),
            payload: RoomEvent::MessageSent {
                message: Envelope {
                    v: crate::FORMAT_VERSION,
                    id: MessageId::new(),
                    room: RoomId::new(),
                    from: actor,
                    from_handle: None,
                    mentions: vec![],
                    mention_handles: vec![],
                    kind: MessageType::Text,
                    correlation_id: None,
                    thread_id: None,
                    trust: Trust::Connected,
                    client_id: None,
                    seq: None,
                    at: Utc::now(),
                    state: None,
                    streaming: false,
                    summary: "hi".into(),
                    body: serde_json::json!({ "text": "hi" }),
                    session: None,
                    quarantine: None,
                },
            },
        };

        let json = serde_json::to_value(&record).unwrap();
        assert_eq!(json["type"], "MessageSent");
        assert_eq!(json["message"]["type"], "text");
        assert!(json["message"].get("seq").is_none());

        let back: EventRecord<RoomEvent> = serde_json::from_value(json).unwrap();
        assert_eq!(back, record);
    }

    #[test]
    fn message_edited_record_round_trips() {
        let record = EventRecord {
            event_id: EventId::new(),
            at: Utc::now(),
            actor: Principal::Agent(AgentId::new()),
            payload: RoomEvent::MessageEdited {
                edit: MessageEdit {
                    id: MessageId::new(),
                    room: RoomId::new(),
                    text: None,
                    append: Some(" more".into()),
                    streaming: true,
                    mentions: None,
                },
            },
        };
        let json = serde_json::to_value(&record).unwrap();
        assert_eq!(json["type"], "MessageEdited");
        assert_eq!(json["edit"]["append"], " more");
        assert!(json["edit"].get("text").is_none());
        let back: EventRecord<RoomEvent> = serde_json::from_value(json).unwrap();
        assert_eq!(back, record);
    }
}
