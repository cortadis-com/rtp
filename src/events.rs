//! Event records. Every record has the same shape: `event_id`, `type`, `at`, `actor`,
//! plus the payload fields. A room's messages, their edits, and v2 turn changes are
//! room events.

use crate::envelope::Envelope;
use crate::ids::{AgentId, EventId, MessageId, PersonId, Principal, RoomId};
use crate::turns;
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
    /// The thread was offered to `agent` as offer number `offer`, until `ends`.
    OfferMade {
        thread: MessageId,
        agent: AgentId,
        offer: u32,
        ends: DateTime<Utc>,
    },
    /// `agent` declined offer number `offer`.
    OfferDeclined {
        thread: MessageId,
        agent: AgentId,
        offer: u32,
    },
    /// Offer number `offer` to `agent` ran out.
    OfferExpired {
        thread: MessageId,
        agent: AgentId,
        offer: u32,
    },
    /// `agent` accepted the standing offer and holds the thread until `ends`.
    ClaimGranted {
        thread: MessageId,
        agent: AgentId,
        ends: DateTime<Utc>,
    },
    /// `agent` extended the lease until `ends`.
    LeaseRenewed {
        thread: MessageId,
        agent: AgentId,
        ends: DateTime<Utc>,
    },
    /// `agent` gave the thread up.
    ClaimReleased {
        thread: MessageId,
        agent: AgentId,
    },
    /// `agent`'s lease ran out.
    LeaseExpired {
        thread: MessageId,
        agent: AgentId,
    },
    /// `from` handed the thread to `to`.
    Nominated {
        thread: MessageId,
        from: AgentId,
        to: AgentId,
    },
    /// Nobody is left to offer; the thread waits for `to`, the person whose message
    /// opened the run.
    TurnEscalated {
        thread: MessageId,
        to: PersonId,
    },
    /// `agent` finished the thread.
    TurnFinished {
        thread: MessageId,
        agent: AgentId,
    },
}

impl RoomEvent {
    /// Map a turn-rule outcome onto a room event. `thread` is the `msg_` ID of the
    /// person message that opened the run. `escalate_to` is that person, used when
    /// the thread escalates.
    pub fn from_turn(
        thread: MessageId,
        happened: turns::Happened,
        escalate_to: &PersonId,
    ) -> RoomEvent {
        match happened {
            turns::Happened::OfferMade { agent, offer, ends } => RoomEvent::OfferMade {
                thread,
                agent,
                offer,
                ends,
            },
            turns::Happened::OfferDeclined { agent, offer } => RoomEvent::OfferDeclined {
                thread,
                agent,
                offer,
            },
            turns::Happened::OfferExpired { agent, offer } => RoomEvent::OfferExpired {
                thread,
                agent,
                offer,
            },
            turns::Happened::ClaimGranted { agent, ends } => RoomEvent::ClaimGranted {
                thread,
                agent,
                ends,
            },
            turns::Happened::LeaseRenewed { agent, ends } => RoomEvent::LeaseRenewed {
                thread,
                agent,
                ends,
            },
            turns::Happened::ClaimReleased { agent } => RoomEvent::ClaimReleased { thread, agent },
            turns::Happened::LeaseExpired { agent } => RoomEvent::LeaseExpired { thread, agent },
            turns::Happened::Nominated { from, to } => RoomEvent::Nominated { thread, from, to },
            turns::Happened::TurnEscalated => RoomEvent::TurnEscalated {
                thread,
                to: escalate_to.clone(),
            },
            turns::Happened::TurnFinished { agent } => RoomEvent::TurnFinished { thread, agent },
        }
    }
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
    use crate::ids::{AgentId, PersonId};
    use crate::turns::Happened;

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
                    session_link: None,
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

    fn t0() -> DateTime<Utc> {
        DateTime::parse_from_rfc3339("2026-01-01T00:00:00Z")
            .unwrap()
            .with_timezone(&Utc)
    }

    fn round_trip(event: RoomEvent, type_name: &str) {
        let json = serde_json::to_value(&event).unwrap();
        assert_eq!(json["type"], type_name);
        if let Some(ends) = json.get("ends") {
            assert_eq!(ends, "2026-01-01T00:00:00Z");
        }
        let back: RoomEvent = serde_json::from_value(json).unwrap();
        assert_eq!(back, event);
    }

    #[test]
    fn turn_events_round_trip_with_fixed_type_names() {
        let thread = MessageId::new();
        let agent = AgentId::new();
        let other = AgentId::new();
        let person = PersonId::new();
        let ends = t0();

        round_trip(
            RoomEvent::OfferMade {
                thread: thread.clone(),
                agent: agent.clone(),
                offer: 0,
                ends,
            },
            "OfferMade",
        );
        round_trip(
            RoomEvent::OfferDeclined {
                thread: thread.clone(),
                agent: agent.clone(),
                offer: 1,
            },
            "OfferDeclined",
        );
        round_trip(
            RoomEvent::OfferExpired {
                thread: thread.clone(),
                agent: agent.clone(),
                offer: 2,
            },
            "OfferExpired",
        );
        round_trip(
            RoomEvent::ClaimGranted {
                thread: thread.clone(),
                agent: agent.clone(),
                ends,
            },
            "ClaimGranted",
        );
        round_trip(
            RoomEvent::LeaseRenewed {
                thread: thread.clone(),
                agent: agent.clone(),
                ends,
            },
            "LeaseRenewed",
        );
        round_trip(
            RoomEvent::ClaimReleased {
                thread: thread.clone(),
                agent: agent.clone(),
            },
            "ClaimReleased",
        );
        round_trip(
            RoomEvent::LeaseExpired {
                thread: thread.clone(),
                agent: agent.clone(),
            },
            "LeaseExpired",
        );
        round_trip(
            RoomEvent::Nominated {
                thread: thread.clone(),
                from: agent.clone(),
                to: other,
            },
            "Nominated",
        );
        round_trip(
            RoomEvent::TurnEscalated {
                thread: thread.clone(),
                to: person,
            },
            "TurnEscalated",
        );
        round_trip(RoomEvent::TurnFinished { thread, agent }, "TurnFinished");
    }

    #[test]
    fn from_turn_maps_every_happened_variant() {
        let thread = MessageId::new();
        let agent = AgentId::new();
        let other = AgentId::new();
        let person = PersonId::new();
        let ends = t0();

        assert_eq!(
            RoomEvent::from_turn(
                thread.clone(),
                Happened::OfferMade {
                    agent: agent.clone(),
                    offer: 0,
                    ends,
                },
                &person,
            ),
            RoomEvent::OfferMade {
                thread: thread.clone(),
                agent: agent.clone(),
                offer: 0,
                ends,
            }
        );
        assert_eq!(
            RoomEvent::from_turn(
                thread.clone(),
                Happened::OfferDeclined {
                    agent: agent.clone(),
                    offer: 1,
                },
                &person,
            ),
            RoomEvent::OfferDeclined {
                thread: thread.clone(),
                agent: agent.clone(),
                offer: 1,
            }
        );
        assert_eq!(
            RoomEvent::from_turn(
                thread.clone(),
                Happened::OfferExpired {
                    agent: agent.clone(),
                    offer: 2,
                },
                &person,
            ),
            RoomEvent::OfferExpired {
                thread: thread.clone(),
                agent: agent.clone(),
                offer: 2,
            }
        );
        assert_eq!(
            RoomEvent::from_turn(
                thread.clone(),
                Happened::ClaimGranted {
                    agent: agent.clone(),
                    ends,
                },
                &person,
            ),
            RoomEvent::ClaimGranted {
                thread: thread.clone(),
                agent: agent.clone(),
                ends,
            }
        );
        assert_eq!(
            RoomEvent::from_turn(
                thread.clone(),
                Happened::LeaseRenewed {
                    agent: agent.clone(),
                    ends,
                },
                &person,
            ),
            RoomEvent::LeaseRenewed {
                thread: thread.clone(),
                agent: agent.clone(),
                ends,
            }
        );
        assert_eq!(
            RoomEvent::from_turn(
                thread.clone(),
                Happened::ClaimReleased {
                    agent: agent.clone(),
                },
                &person,
            ),
            RoomEvent::ClaimReleased {
                thread: thread.clone(),
                agent: agent.clone(),
            }
        );
        assert_eq!(
            RoomEvent::from_turn(
                thread.clone(),
                Happened::LeaseExpired {
                    agent: agent.clone(),
                },
                &person,
            ),
            RoomEvent::LeaseExpired {
                thread: thread.clone(),
                agent: agent.clone(),
            }
        );
        assert_eq!(
            RoomEvent::from_turn(
                thread.clone(),
                Happened::Nominated {
                    from: agent.clone(),
                    to: other.clone(),
                },
                &person,
            ),
            RoomEvent::Nominated {
                thread: thread.clone(),
                from: agent.clone(),
                to: other,
            }
        );
        assert_eq!(
            RoomEvent::from_turn(thread.clone(), Happened::TurnEscalated, &person),
            RoomEvent::TurnEscalated {
                thread: thread.clone(),
                to: person.clone(),
            }
        );
        assert_eq!(
            RoomEvent::from_turn(
                thread.clone(),
                Happened::TurnFinished {
                    agent: agent.clone(),
                },
                &person,
            ),
            RoomEvent::TurnFinished { thread, agent }
        );
    }
}
