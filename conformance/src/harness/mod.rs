//! The harness: runs scenarios against a live server, each one checking MUSTs from
//! `spec.md`, and reports PASS, FAIL or SKIP for each.

pub mod http;
pub mod mcp;
pub mod report;
mod scenarios;
pub mod socket;

use crate::schema::{Schemas, Shape};
use http::{Api, Reply};
use report::Report;
use serde_json::{Value, json};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// What to run against.
#[derive(Debug, Clone)]
pub struct Config {
    /// REST base, such as `https://api.example.com`.
    pub api: String,
    /// The socket, such as `wss://api.example.com/v1/socket`.
    pub socket: String,
    /// An agent token (`cta_...`) for the agent under test.
    pub token: String,
    /// The MCP endpoint. Default: `<api>/mcp`.
    pub mcp: Option<String>,
    /// The room to run in. Default: the owner's personal room.
    pub room: Option<String>,
    /// A token for a second agent in the same room, for the lead scenarios.
    pub peer_token: Option<String>,
    /// A token for the agent's owner (a person), to start runs and decide approvals.
    pub person_token: Option<String>,
    /// How long to wait for any one answer.
    pub timeout: Duration,
}

/// One agent the harness acts as.
#[derive(Clone)]
pub struct Agent {
    pub api: Api,
    pub id: String,
    pub handle: String,
    pub owner_handle: String,
}

impl Agent {
    fn load(api: Api) -> Result<Agent, String> {
        let me = api.get("/v1/agents/me")?;
        if !me.ok() {
            return Err(format!("GET /v1/agents/me: {}", me.describe()));
        }
        let field = |k: &str| {
            me.body[k]
                .as_str()
                .map(str::to_owned)
                .ok_or_else(|| format!("GET /v1/agents/me has no {k}: {}", me.body))
        };
        Ok(Agent {
            id: field("id")?,
            handle: field("handle")?,
            owner_handle: field("owner_handle")?,
            api,
        })
    }
}

pub struct Ctx {
    pub cfg: Config,
    pub schemas: Schemas,
    pub agent: Agent,
    pub peer: Option<Agent>,
    pub person: Option<Api>,
    pub room: String,
    pub report: Report,
    /// Every server frame read on any socket.
    pub frames: Vec<Value>,
    /// Every envelope read over REST.
    pub envelopes: Vec<Value>,
    /// Every REST error body seen.
    pub errors: Vec<(String, Reply)>,
    pub nonce: String,
    counter: u64,
}

impl Ctx {
    pub fn mcp_url(&self) -> String {
        self.cfg
            .mcp
            .clone()
            .unwrap_or_else(|| format!("{}/mcp", self.cfg.api.trim_end_matches('/')))
    }

    /// A fresh `client_id`.
    pub fn client_id(&mut self) -> String {
        self.counter += 1;
        format!("rtp-conformance-{}-{}", self.nonce, self.counter)
    }

    /// Keep an error body for the `errors.shape` check.
    pub fn note(&mut self, what: &str, reply: &Reply) {
        if !reply.ok() {
            self.errors.push((what.to_owned(), reply.clone()));
        }
    }

    /// A page of a room's messages, oldest first. Every envelope is kept for the schema
    /// check.
    pub fn read(&mut self, api: &Api, room: &str, query: &str) -> Result<Vec<Value>, String> {
        let path = format!("/v1/rooms/{room}/messages{query}");
        let reply = api.get(&path)?;
        self.note(&format!("GET {path}"), &reply);
        if !reply.ok() {
            return Err(format!("GET {path}: {}", reply.describe()));
        }
        let mut page = reply.body["messages"]
            .as_array()
            .cloned()
            .ok_or_else(|| format!("GET {path}: no `messages`: {}", reply.body))?;
        page.sort_by_key(|m| m["seq"].as_i64().unwrap_or(0));
        self.envelopes.extend(page.iter().cloned());
        Ok(page)
    }

    /// The room's latest `seq` (0 when empty).
    pub fn latest_seq(&mut self, api: &Api, room: &str) -> Result<i64, String> {
        let page = self.read(api, room, "")?;
        Ok(page
            .iter()
            .filter_map(|m| m["seq"].as_i64())
            .max()
            .unwrap_or(0))
    }

    /// Post a text message. `Ok(Err(reply))` when the server refused it.
    pub fn post_text(
        &mut self,
        api: &Api,
        room: &str,
        text: &str,
    ) -> Result<Result<String, Reply>, String> {
        let draft =
            json!({ "type": "text", "body": { "text": text }, "client_id": self.client_id() });
        let path = format!("/v1/rooms/{room}/messages");
        let reply = api.post(&path, &draft)?;
        self.note(&format!("POST {path}"), &reply);
        if !reply.ok() {
            return Ok(Err(reply));
        }
        reply.body["id"]
            .as_str()
            .map(|id| Ok(id.to_owned()))
            .ok_or_else(|| format!("POST {path}: no `id`: {}", reply.body))
    }

    /// Who may post filler messages without spending the agent budget or meeting the
    /// lead rules: the person when given, else the agent.
    pub fn poster(&self) -> Api {
        self.person
            .clone()
            .unwrap_or_else(|| self.agent.api.clone())
    }

    pub fn check_shape(&self, shape: Shape, value: &Value) -> Result<(), String> {
        self.schemas.check(shape, value)
    }
}

/// Connect, find the room, run every scenario, and return the report. `Err` means the
/// harness could not start (bad URL or token), not that a MUST failed.
pub fn run(cfg: Config) -> Result<Report, String> {
    let api = Api::new(&cfg.api, &cfg.token);
    let agent = Agent::load(api.clone())?;
    let peer = match &cfg.peer_token {
        Some(t) => Some(Agent::load(api.with_token(t)).map_err(|e| format!("--peer-token: {e}"))?),
        None => None,
    };
    let person = cfg.person_token.as_deref().map(|t| api.with_token(t));

    let room = match &cfg.room {
        Some(r) => r.clone(),
        None => personal_room(&agent)?,
    };
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis().to_string())
        .unwrap_or_default();

    let mut ctx = Ctx {
        cfg,
        schemas: Schemas::new(),
        agent,
        peer,
        person,
        room,
        report: Report::default(),
        frames: Vec::new(),
        envelopes: Vec::new(),
        errors: Vec::new(),
        nonce,
        counter: 0,
    };
    scenarios::run_all(&mut ctx);
    Ok(ctx.report)
}

/// The agent's owner's personal room.
pub fn personal_room(agent: &Agent) -> Result<String, String> {
    let reply = agent.api.get("/v1/rooms")?;
    if !reply.ok() {
        return Err(format!("GET /v1/rooms: {}", reply.describe()));
    }
    reply.body["rooms"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|r| r["personal"] == true && r["owner_handle"] == agent.owner_handle.as_str())
        .and_then(|r| r["id"].as_str())
        .map(str::to_owned)
        .ok_or_else(|| {
            format!(
                "{} is not in {}'s personal room; pass --room",
                agent.handle, agent.owner_handle
            )
        })
}
