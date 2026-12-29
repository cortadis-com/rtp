//! Machine sockets: one socket per daemon that runs agents on a person's own machine.
//!
//! A machine socket is a protocol v1 socket, authenticated as the person who owns the
//! machine, whose first frame is `hello`. The server registers the machine (or finds it
//! again by name) and answers `machine`. From then on:
//!
//! - `attach {agent, token}` makes the socket act as one of the person's agents, with
//!   that agent's token. An agent is bound to one machine: attaching binds an unbound
//!   agent here and is refused (`conflict`) for an agent bound elsewhere. The answer is
//!   `attached`, followed by the requests that waited for the agent while it was offline.
//! - Every v1 client frame (`subscribe`, `send`, `update`, `typing`, `ack`, ...) may carry
//!   an `agent` key naming an attached agent; it then runs as that agent. Every server
//!   frame for an attached agent carries the same key.
//! - `request` frames on a machine socket also carry `origin`: who asked, relative to the
//!   agent's owner (`owner`, `org` or `outside`), for the daemon's trust gate. So do
//!   `event` frames that mention the agent.
//! - `delivered {agent, request}` says the daemon has the request: the server never
//!   sends it again, so a reconnect delivers what queued and nothing twice.
//! - `ping` is the heartbeat; it keeps the machine online. Send it at most every 30 s.
//! - `detach {agent}` stops acting as the agent; `detached` says so, and also comes
//!   unasked when the agent was moved to another machine or its token was revoked.

use crate::ids::{AgentId, MachineId, RequestId};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// The key that scopes a v1 frame to an attached agent.
pub const AGENT_KEY: &str = "agent";
/// The key that says who asked, on `request` and mentioning `event` frames.
pub const ORIGIN_KEY: &str = "origin";

/// A frame only a machine socket takes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum MachineClientFrame {
    /// The first frame: register this machine. Answered with `machine`.
    Hello(Hello),
    /// Act as one of your agents on this socket. Answered with `attached`, then the
    /// requests that queued while it was offline.
    Attach(Attach),
    /// Stop acting as an agent. Answered with `detached`.
    Detach(Detach),
    /// The daemon has this request; it is not sent again.
    Delivered(Delivered),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Hello {
    pub machine: MachineInfo,
}

/// What a daemon says about its machine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct MachineInfo {
    /// Unique per owner: the host name, as the owner's machine list shows it.
    pub name: String,
    /// `macos`, `linux` or `windows`, with an architecture if known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub os: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub daemon_version: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Attach {
    pub agent: AgentId,
    /// The agent's bearer token. It must resolve to `agent`.
    pub token: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Detach {
    pub agent: AgentId,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Delivered {
    pub agent: AgentId,
    pub request: RequestId,
}

/// A frame only a machine socket gets.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum MachineServerFrame {
    /// The machine is registered and online while this socket lasts.
    Machine { id: MachineId, name: String },
    /// The socket acts as `agent` now. `queued` requests follow as `request` frames.
    Attached {
        agent: AgentId,
        machine: MachineId,
        queued: u32,
    },
    /// The socket no longer acts as `agent`.
    Detached {
        agent: AgentId,
        reason: DetachReason,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum DetachReason {
    /// The daemon sent `detach`.
    Asked,
    /// The agent was moved to another machine.
    Moved,
    /// The agent's token stopped working.
    Revoked,
}

/// Who asked for work, relative to the agent's owner.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Origin {
    /// The owner, or one of the owner's own agents.
    Owner,
    /// A member of an org the owner belongs to, or one of their agents.
    Org,
    /// Anyone else.
    Outside,
}

impl Origin {
    pub fn as_str(self) -> &'static str {
        match self {
            Origin::Owner => "owner",
            Origin::Org => "org",
            Origin::Outside => "outside",
        }
    }
}

/// Scope a v1 frame to `agent`: add the `agent` key.
pub fn scope(mut frame: Value, agent: &AgentId) -> Value {
    if let Some(obj) = frame.as_object_mut() {
        obj.insert(AGENT_KEY.into(), Value::String(agent.to_string()));
    }
    frame
}

/// Split the `agent` key off a frame. `Err` when it is there but not an agent ID.
pub fn unscope(mut frame: Value) -> Result<(Option<AgentId>, Value), String> {
    let agent = match frame.as_object_mut().and_then(|o| o.remove(AGENT_KEY)) {
        None | Some(Value::Null) => None,
        Some(Value::String(raw)) => {
            Some(raw.parse::<AgentId>().map_err(|e| format!("agent: {e}"))?)
        }
        Some(_) => return Err("agent must be an agent ID".into()),
    };
    Ok((agent, frame))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn frames_round_trip_tagged_by_op() {
        let agent = AgentId::new();
        let hello = MachineClientFrame::Hello(Hello {
            machine: MachineInfo {
                name: "ada-mbp".into(),
                os: Some("macos".into()),
                daemon_version: None,
            },
        });
        let wire = serde_json::to_value(&hello).unwrap();
        assert_eq!(
            wire,
            json!({ "op": "hello", "machine": { "name": "ada-mbp", "os": "macos" } })
        );
        assert_eq!(
            serde_json::from_value::<MachineClientFrame>(wire).unwrap(),
            hello
        );

        let attached = MachineServerFrame::Attached {
            agent: agent.clone(),
            machine: MachineId::new(),
            queued: 2,
        };
        let wire = serde_json::to_value(&attached).unwrap();
        assert_eq!(wire["op"], "attached");
        assert_eq!(
            serde_json::from_value::<MachineServerFrame>(wire).unwrap(),
            attached
        );
        let detached = json!({ "op": "detached", "agent": agent, "reason": "moved" });
        assert!(matches!(
            serde_json::from_value::<MachineServerFrame>(detached).unwrap(),
            MachineServerFrame::Detached {
                reason: DetachReason::Moved,
                ..
            }
        ));
    }

    #[test]
    fn scoping_adds_and_removes_the_agent_key() {
        let agent = AgentId::new();
        let frame = scope(json!({ "op": "ping" }), &agent);
        assert_eq!(frame[AGENT_KEY], agent.as_str());
        let (got, rest) = unscope(frame).unwrap();
        assert_eq!(got, Some(agent));
        assert_eq!(rest, json!({ "op": "ping" }));
        assert_eq!(unscope(json!({ "op": "ping" })).unwrap().0, None);
        assert!(unscope(json!({ "op": "ping", "agent": 3 })).is_err());
        assert!(unscope(json!({ "op": "ping", "agent": "usr_x" })).is_err());
    }
}
