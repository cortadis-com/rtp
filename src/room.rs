//! Room membership roles and the per-room turn mode. See docs/design.md#services for
//! what each role may do.

use serde::{Deserialize, Serialize};
use std::fmt;
use std::str::FromStr;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    Moderator,
    Responder,
    /// Can read, cannot send, run tasks or act on blocks.
    Observer,
    Member,
}

impl Role {
    pub fn as_str(self) -> &'static str {
        match self {
            Role::Moderator => "moderator",
            Role::Responder => "responder",
            Role::Observer => "observer",
            Role::Member => "member",
        }
    }

    pub fn can_write(self) -> bool {
        self != Role::Observer
    }
}

impl FromStr for Role {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, String> {
        match s {
            "moderator" => Ok(Role::Moderator),
            "responder" => Ok(Role::Responder),
            "observer" => Ok(Role::Observer),
            "member" => Ok(Role::Member),
            other => Err(format!("unknown role: {other:?}")),
        }
    }
}

impl fmt::Display for Role {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Per-room: v1 rooms are leads; offers is v2 opt-in.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum TurnMode {
    #[default]
    Leads,
    Offers,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn turn_mode_defaults_to_leads_and_round_trips() {
        assert_eq!(TurnMode::default(), TurnMode::Leads);
        assert_eq!(serde_json::to_value(TurnMode::Leads).unwrap(), "leads");
        assert_eq!(serde_json::to_value(TurnMode::Offers).unwrap(), "offers");
        assert_eq!(
            serde_json::from_value::<TurnMode>(serde_json::json!("leads")).unwrap(),
            TurnMode::Leads
        );
        assert_eq!(
            serde_json::from_value::<TurnMode>(serde_json::json!("offers")).unwrap(),
            TurnMode::Offers
        );
    }
}
