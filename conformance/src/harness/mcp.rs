//! A minimal MCP client over Streamable HTTP: `initialize`, then `tools/call`.

use serde_json::{Value, json};
use std::time::Duration;

const PROTOCOL: &str = "2025-06-18";

pub struct Mcp {
    url: String,
    bearer: String,
    session: Option<String>,
    next_id: u64,
    agent: ureq::Agent,
}

/// What a tool call returned.
#[derive(Debug, Clone)]
pub struct ToolResult {
    pub is_error: bool,
    /// The text content, joined.
    pub text: String,
}

impl ToolResult {
    /// The refusal code: the text before the first `:` of a failed call (`held: ...`).
    pub fn code(&self) -> Option<&str> {
        if !self.is_error {
            return None;
        }
        let head = self.text.trim_start();
        let end = head.find(':')?;
        let code = &head[..end];
        code.chars()
            .all(|c| c.is_ascii_lowercase() || c == '_')
            .then_some(code)
    }
}

impl Mcp {
    /// Connect and initialize.
    pub fn connect(url: &str, bearer: &str) -> Result<Mcp, String> {
        let mut mcp = Mcp {
            url: url.to_owned(),
            bearer: bearer.to_owned(),
            session: None,
            next_id: 1,
            agent: ureq::AgentBuilder::new()
                .timeout(Duration::from_secs(60))
                .build(),
        };
        mcp.rpc(
            "initialize",
            json!({
                "protocolVersion": PROTOCOL,
                "capabilities": {},
                "clientInfo": { "name": "rtp-conformance", "version": env!("CARGO_PKG_VERSION") }
            }),
        )?;
        mcp.notify("notifications/initialized")?;
        Ok(mcp)
    }

    fn request(&self) -> ureq::Request {
        let mut req = self
            .agent
            .post(&self.url)
            .set("Authorization", &format!("Bearer {}", self.bearer))
            .set("Content-Type", "application/json")
            .set("Accept", "application/json, text/event-stream")
            .set("MCP-Protocol-Version", PROTOCOL);
        if let Some(s) = &self.session {
            req = req.set("Mcp-Session-Id", s);
        }
        req
    }

    fn notify(&mut self, method: &str) -> Result<(), String> {
        let body = json!({ "jsonrpc": "2.0", "method": method });
        match self.request().send_string(&body.to_string()) {
            Ok(_) | Err(ureq::Error::Status(_, _)) => Ok(()),
            Err(e) => Err(format!("MCP {method}: {e}")),
        }
    }

    fn rpc(&mut self, method: &str, params: Value) -> Result<Value, String> {
        let id = self.next_id;
        self.next_id += 1;
        let body = json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params });
        let resp = match self.request().send_string(&body.to_string()) {
            Ok(r) => r,
            Err(ureq::Error::Status(code, r)) => {
                let text = r.into_string().unwrap_or_default();
                return Err(format!("MCP {method}: HTTP {code}: {text}"));
            }
            Err(e) => return Err(format!("MCP {method}: {e}")),
        };
        if let Some(s) = resp.header("Mcp-Session-Id") {
            self.session = Some(s.to_owned());
        }
        let sse = resp
            .header("Content-Type")
            .is_some_and(|c| c.starts_with("text/event-stream"));
        let text = resp
            .into_string()
            .map_err(|e| format!("MCP {method}: reading the body: {e}"))?;
        let message = if sse {
            text.lines()
                .filter_map(|l| l.strip_prefix("data:"))
                .filter_map(|d| serde_json::from_str::<Value>(d.trim()).ok())
                .find(|m| m["id"] == id)
                .ok_or_else(|| format!("MCP {method}: no answer in the event stream"))?
        } else {
            serde_json::from_str(&text).map_err(|e| format!("MCP {method}: {e}: {text}"))?
        };
        if let Some(err) = message.get("error") {
            return Err(format!("MCP {method}: {err}"));
        }
        Ok(message["result"].clone())
    }

    /// Call a tool. A refusal is `Ok` with `is_error` set.
    pub fn call(&mut self, tool: &str, args: Value) -> Result<ToolResult, String> {
        let result = self.rpc("tools/call", json!({ "name": tool, "arguments": args }))?;
        let text = result["content"]
            .as_array()
            .map(|parts| {
                parts
                    .iter()
                    .filter_map(|p| p["text"].as_str())
                    .collect::<Vec<_>>()
                    .join("\n")
            })
            .unwrap_or_default();
        Ok(ToolResult {
            is_error: result["isError"].as_bool().unwrap_or(false),
            text,
        })
    }
}
