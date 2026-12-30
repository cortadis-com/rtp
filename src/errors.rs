//! The closed set of error and refusal codes, as the wire spells them: REST's
//! `{ "error": { code, message } }`, a socket `error` frame's `code`, and the
//! `code: message` text of a failed MCP tool call. A client branches on the code; the
//! message is for people and may change. What `schemas/errors.schema.json` is generated
//! from.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// A stable error code.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Code {
    /// Missing or invalid credentials.
    Unauthenticated,
    /// The caller may not do this.
    Forbidden,
    /// No such thing, or the caller may not know it exists.
    NotFound,
    /// The input is malformed or breaks a rule; the message says which.
    Invalid,
    /// The change conflicts with the current state.
    Conflict,
    /// A blocking request that would close a cycle of requests waiting on each other. The
    /// message names the chain.
    Deadlock,
    /// Device flow: nobody has approved the code yet; poll again.
    AuthorizationPending,
    /// Device flow: the code expired or was already used; start over.
    ExpiredToken,
    /// Too many requests: retry after the wait the server gives (`Retry-After` over REST).
    RateLimited,
    /// Something the call needs is not available on this server.
    Unavailable,
    /// The call is held for a person: the session is tainted, or the token's scope leaves
    /// the tool out. An approval is posted in the owner's room; once it is approved,
    /// repeating the call with the same arguments runs it once.
    Held,
    /// An entitlement check refused the call. REST answers 402. The error carries `limit`:
    /// which limit, what is allowed, what is in use, the plan, and where to upgrade.
    LimitReached,
    /// The server failed. The message never says why.
    Internal,
}

impl Code {
    /// Every code, in schema order.
    pub const ALL: [Code; 13] = [
        Code::Unauthenticated,
        Code::Forbidden,
        Code::NotFound,
        Code::Invalid,
        Code::Conflict,
        Code::Deadlock,
        Code::AuthorizationPending,
        Code::ExpiredToken,
        Code::RateLimited,
        Code::Unavailable,
        Code::Held,
        Code::LimitReached,
        Code::Internal,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Code::Unauthenticated => "unauthenticated",
            Code::Forbidden => "forbidden",
            Code::NotFound => "not_found",
            Code::Invalid => "invalid",
            Code::Conflict => "conflict",
            Code::Deadlock => "deadlock",
            Code::AuthorizationPending => "authorization_pending",
            Code::ExpiredToken => "expired_token",
            Code::RateLimited => "rate_limited",
            Code::Unavailable => "unavailable",
            Code::Held => "held",
            Code::LimitReached => "limit_reached",
            Code::Internal => "internal",
        }
    }
}

/// `schemas/errors.schema.json`: the codes as JSON Schema 2020-12, one `const` each.
pub fn schema() -> Value {
    let mut schema = schemars::generate::SchemaSettings::draft2020_12()
        .into_generator()
        .into_root_schema_for::<Code>()
        .to_value();
    schema["title"] = json!("Cortadis error codes");
    schema["description"] = json!(
        "The closed set of error and refusal codes. REST answers errors with \
         `{ \"error\": { code, message } }`, a socket `error` frame carries `code`, and a \
         failed MCP tool call's text is `code: message`. Branch on the code; the message \
         is for people and may change."
    );
    schema
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_code_serializes_as_its_wire_string() {
        for code in Code::ALL {
            assert_eq!(serde_json::to_value(code).unwrap(), json!(code.as_str()));
        }
    }
}
