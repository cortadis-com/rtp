//! Room membership roles. See docs/design.md#services for what each may do.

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
