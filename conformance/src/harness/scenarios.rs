//! The scenarios. Each one records a verdict for the MUSTs it checks; a scenario that
//! cannot run (a missing token, a refused setup step) records SKIP with the reason.

use super::http::Api;
use super::mcp::Mcp;
use super::socket::{Socket, event_seqs};
use super::{Agent, Ctx};
use crate::schema::Shape;
use rtp::errors::Code;
use serde_json::{Value, json};
use std::sync::{Arc, Barrier};

pub fn run_all(ctx: &mut Ctx) {
    socket_errors(ctx);
    resume(ctx);
    leads(ctx);
    held_and_grants(ctx);
    envelopes(ctx);
}

/// Are `seqs` strictly increasing by one, starting at `first`?
fn consecutive(seqs: &[i64], first: i64) -> Result<(), String> {
    let mut want = first;
    for &s in seqs {
        if s != want {
            return Err(format!("expected seq {want}, got {s} (seqs: {seqs:?})"));
        }
        want += 1;
    }
    Ok(())
}

// ---------------------------------------------------------------------------------------
// Socket errors and probing (5.1, 5.4, 4)

fn socket_errors(ctx: &mut Ctx) {
    let fake_room = rtp::RoomId::new().to_string();
    let t = ctx.cfg.timeout;

    match Socket::connect(&ctx.cfg.socket, ctx.agent.api.token()) {
        Err(e) => {
            ctx.report.fail("socket.invalid-frame", &e);
            ctx.report.fail("socket.subscribe-non-member", &e);
        }
        Ok(mut s) => {
            let r = (|| -> Result<String, String> {
                s.send_raw(r#"{"op":"no_such_op"}"#)?;
                let (_, err) = s.until(t, |f| f["op"] == "error")?;
                let err = err.ok_or("no `error` frame came back")?;
                if err["code"] != "invalid" {
                    return Err(format!("the error's code is {}, not invalid", err["code"]));
                }
                s.send(&json!({ "op": "ping" }))?;
                let (_, pong) = s.until(t, |f| f["op"] == "pong")?;
                pong.ok_or("after the error, `ping` got no `pong`: the socket did not stay open")?;
                Ok("error invalid, then ping answered with pong".into())
            })();
            match r {
                Ok(d) => ctx.report.pass("socket.invalid-frame", d),
                Err(e) => ctx.report.fail("socket.invalid-frame", e),
            }

            let r = (|| -> Result<String, String> {
                let (_, end) = s.subscribe(&fake_room, Some(0), t)?;
                let end = end.ok_or("neither `error` nor `subscribed` came back")?;
                if end["op"] != "error" || end["code"] != "not_found" {
                    return Err(format!("expected error not_found, got {end}"));
                }
                Ok(format!("subscribe {fake_room}: error not_found"))
            })();
            match r {
                Ok(d) => ctx.report.pass("socket.subscribe-non-member", d),
                Err(e) => ctx.report.fail("socket.subscribe-non-member", e),
            }
            ctx.frames.extend(s.close());
        }
    }

    let path = format!("/v1/rooms/{fake_room}/messages");
    match ctx.agent.api.get(&path) {
        Err(e) => ctx.report.fail("rest.non-member-not-found", e),
        Ok(reply) => {
            ctx.note(&format!("GET {path}"), &reply);
            ctx.report.check(
                "rest.non-member-not-found",
                reply.status == 404 && reply.code() == Some("not_found"),
                format!("GET {path}: {}", reply.describe()),
            );
        }
    }
}

// ---------------------------------------------------------------------------------------
// Subscribe after a seq, live delivery, and resume after a reconnect (5.4, 5.5)

const RESUME: &[&str] = &[
    "resume.first-event",
    "resume.no-gaps",
    "resume.subscribed-seq",
    "resume.live-after-backfill",
    "resume.reconnect",
];

fn resume(ctx: &mut Ctx) {
    if let Err(e) = resume_inner(ctx) {
        for id in RESUME {
            ctx.report.fail(id, &e);
        }
    }
}

fn resume_inner(ctx: &mut Ctx) -> Result<(), String> {
    let room = ctx.room.clone();
    let poster = ctx.poster();
    let t = ctx.cfg.timeout;
    let token = ctx.agent.api.token().to_owned();

    // At least three messages, so `after` can be two behind the end.
    let mut latest = ctx.latest_seq(&ctx.agent.api.clone(), &room)?;
    while latest < 3 {
        let n = ctx.nonce.clone();
        if let Err(r) = ctx.post_text(&poster, &room, &format!("rtp-conformance {n}: filler"))? {
            ctx.report.skip_rest(
                RESUME,
                &format!(
                    "the room has {latest} messages and posting more was refused: {}",
                    r.describe()
                ),
            );
            return Ok(());
        }
        latest = ctx.latest_seq(&ctx.agent.api.clone(), &room)?;
    }
    let after = latest - 2;

    // Backfill.
    let mut s = Socket::connect(&ctx.cfg.socket, &token)?;
    let (frames, end) = s.subscribe(&room, Some(after), t)?;
    let end = end.ok_or("no `subscribed` came back")?;
    if end["op"] == "error" {
        return Err(format!("subscribe was refused: {end}"));
    }
    let seqs = event_seqs(&frames, &room);
    ctx.report.check(
        "resume.first-event",
        seqs.first() == Some(&(after + 1)),
        format!(
            "subscribe after {after}: first event seq {:?}",
            seqs.first()
        ),
    );
    match consecutive(&seqs, after + 1) {
        Ok(()) => ctx
            .report
            .pass("resume.no-gaps", format!("backfill {seqs:?}")),
        Err(e) => ctx.report.fail("resume.no-gaps", format!("backfill: {e}")),
    }
    let sub_seq = end["seq"].as_i64().unwrap_or(-1);
    let want = seqs.last().copied().unwrap_or(after);
    ctx.report.check(
        "resume.subscribed-seq",
        sub_seq == want,
        format!("subscribed.seq {sub_seq}, last event {want}"),
    );

    // Live.
    let n = ctx.nonce.clone();
    let live_id = match ctx.post_text(&poster, &room, &format!("rtp-conformance {n}: live"))? {
        Ok(id) => id,
        Err(r) => {
            ctx.report
                .skip_rest(RESUME, &format!("posting was refused: {}", r.describe()));
            ctx.frames.extend(s.close());
            return Ok(());
        }
    };
    let (mut live, hit) = s.until(t, |f| {
        f["op"] == "event" && f["message"]["id"] == live_id.as_str()
    })?;
    if let Some(hit) = hit {
        live.push(hit);
        let seqs = event_seqs(&live, &room);
        match consecutive(&seqs, sub_seq + 1) {
            Ok(()) => ctx.report.pass(
                "resume.live-after-backfill",
                format!("live events {seqs:?} after subscribed {sub_seq}"),
            ),
            Err(e) => ctx.report.fail("resume.live-after-backfill", e),
        }
    } else {
        ctx.report.fail(
            "resume.live-after-backfill",
            format!("{live_id} never arrived on the socket"),
        );
    }
    let last_seen = event_seqs(&s.seen, &room)
        .last()
        .copied()
        .unwrap_or(sub_seq);
    ctx.frames.extend(s.close());

    // Missed while away, then resume.
    let missed_id =
        match ctx.post_text(&poster, &room, &format!("rtp-conformance {n}: while away"))? {
            Ok(id) => id,
            Err(r) => {
                ctx.report.skip(
                    "resume.reconnect",
                    format!("posting was refused: {}", r.describe()),
                );
                return Ok(());
            }
        };
    let mut s = Socket::connect(&ctx.cfg.socket, &token)?;
    let (frames, end) = s.subscribe(&room, Some(last_seen), t)?;
    ctx.frames.extend(s.close());
    let seqs = event_seqs(&frames, &room);
    let got_missed = frames
        .iter()
        .any(|f| f["op"] == "event" && f["message"]["id"] == missed_id.as_str());
    let r = consecutive(&seqs, last_seen + 1).and_then(|()| {
        if !got_missed {
            return Err(format!("{missed_id}, posted while away, was not delivered"));
        }
        match end {
            Some(e) if e["op"] == "subscribed" && e["seq"].as_i64() == seqs.last().copied() => {
                Ok(())
            }
            other => Err(format!(
                "expected subscribed with seq {:?}, got {other:?}",
                seqs.last()
            )),
        }
    });
    match r {
        Ok(()) => ctx.report.pass(
            "resume.reconnect",
            format!("resubscribed after {last_seen}: {seqs:?}"),
        ),
        Err(e) => ctx.report.fail("resume.reconnect", e),
    }
    Ok(())
}

// ---------------------------------------------------------------------------------------
// Leads: one leader per run, refusal, nominate (6.2 to 6.4)

const LEADS: &[&str] = &[
    "leads.first-leader",
    "leads.unasked-refused",
    "leads.nominate",
    "leads.nominate-not-straight-back",
    "leads.nominate-not-leader",
    "leads.one-leader",
];

/// The agents the members list shows as leading.
fn leaders(ctx: &mut Ctx) -> Result<Vec<String>, String> {
    let path = format!("/v1/rooms/{}/members", ctx.room);
    let reply = ctx.agent.api.get(&path)?;
    ctx.note(&format!("GET {path}"), &reply);
    if !reply.ok() {
        return Err(format!("GET {path}: {}", reply.describe()));
    }
    Ok(reply.body["members"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|m| m["leads"] == true)
        .filter_map(|m| m["principal_id"].as_str().map(str::to_owned))
        .collect())
}

fn budget_used(ctx: &mut Ctx) -> Result<i64, String> {
    let path = format!("/v1/rooms/{}/agent-budget", ctx.room);
    let reply = ctx.agent.api.get(&path)?;
    ctx.note(&format!("GET {path}"), &reply);
    reply.body["used"]
        .as_i64()
        .ok_or_else(|| format!("GET {path}: {}", reply.describe()))
}

fn leads(ctx: &mut Ctx) {
    let mut seen_two: Option<Vec<String>> = None;
    let r = leads_inner(ctx, &mut seen_two);
    match (&r, &seen_two) {
        (_, Some(two)) => ctx.report.fail(
            "leads.one-leader",
            format!("the members list showed {} leaders: {two:?}", two.len()),
        ),
        (Err(e), None) => ctx.report.fail("leads.one-leader", e.clone()),
        (Ok(n), None) => ctx.report.pass(
            "leads.one-leader",
            format!("{n} observations, never more than one leader"),
        ),
    }
    if let Err(e) = r {
        ctx.report.skip_rest(LEADS, &format!("stopped: {e}"));
    }
}

fn leads_inner(ctx: &mut Ctx, seen_two: &mut Option<Vec<String>>) -> Result<usize, String> {
    let room = ctx.room.clone();
    let n = ctx.nonce.clone();
    let mut observations = 0;
    let mut observe = |ctx: &mut Ctx| -> Result<Vec<String>, String> {
        let l = leaders(ctx)?;
        observations += 1;
        if l.len() > 1 && seen_two.is_none() {
            *seen_two = Some(l.clone());
        }
        Ok(l)
    };

    observe(ctx)?;
    let a = ctx.agent.clone();
    let Some(person) = ctx.person.clone() else {
        // No fresh run: only check the agent's message leaves one leader.
        let _ = ctx.post_text(&a.api, &room, &format!("rtp-conformance {n}: lead check"))?;
        observe(ctx)?;
        ctx.report.skip_rest(
            &LEADS[..5],
            "needs --person-token (to start a run) and --peer-token (a second agent)",
        );
        return Ok(observations);
    };

    // A person speaks with no mentions: a new run. The first agent to speak leads it.
    if let Err(r) = ctx.post_text(
        &person,
        &room,
        &format!("rtp-conformance {n}: a new run, no mentions"),
    )? {
        return Err(format!("the person could not post: {}", r.describe()));
    }
    match ctx.post_text(
        &a.api,
        &room,
        &format!("rtp-conformance {n}: first to speak"),
    )? {
        Err(r) => ctx.report.fail(
            "leads.first-leader",
            format!("{} was refused: {}", a.handle, r.describe()),
        ),
        Ok(_) => {
            let l = observe(ctx)?;
            ctx.report.check(
                "leads.first-leader",
                l == vec![a.id.clone()],
                format!("after {} spoke first, the leaders are {l:?}", a.handle),
            );
        }
    }

    let Some(b) = ctx.peer.clone() else {
        ctx.report.skip_rest(
            &LEADS[..5],
            "needs --peer-token (a second agent in the room)",
        );
        return Ok(observations);
    };

    // The second agent speaks unasked.
    let before = budget_used(ctx)?;
    match ctx.post_text(&b.api, &room, &format!("rtp-conformance {n}: unasked"))? {
        Err(r) => {
            let after = budget_used(ctx)?;
            ctx.report.check(
                "leads.unasked-refused",
                r.code() == Some("conflict") && after == before,
                format!(
                    "{}: {}; budget used {before} before, {after} after",
                    b.handle,
                    r.describe()
                ),
            );
        }
        Ok(_) => {
            // Allowed only as a takeover from an absent leader (6.3, 6.5): then it leads.
            let l = observe(ctx)?;
            ctx.report.check(
                "leads.unasked-refused",
                l == vec![b.id.clone()],
                format!(
                    "{} spoke unasked and was accepted, which is a takeover only if {} counts as absent; leaders now {l:?}",
                    b.handle, a.handle
                ),
            );
        }
    }
    observe(ctx)?;

    // Nominate, over MCP.
    let l = observe(ctx)?;
    let (leader, other) = if l == vec![b.id.clone()] {
        (b.clone(), a.clone())
    } else {
        (a.clone(), b.clone())
    };
    let mut ml = Mcp::connect(&ctx.mcp_url(), leader.api.token())
        .map_err(|e| format!("MCP for {}: {e}", leader.handle))?;
    let mut mo = Mcp::connect(&ctx.mcp_url(), other.api.token())
        .map_err(|e| format!("MCP for {}: {e}", other.handle))?;
    let args = |who: &Agent, to: &Agent| json!({ "agent_id": who.id, "agent_token": who.api.token(), "room": room, "to": to.handle });

    let since = ctx.latest_seq(&a.api, &room)?;
    let r = ml.call("nominate", args(&leader, &other))?;
    if r.is_error {
        ctx.report.fail(
            "leads.nominate",
            format!("{} nominating {}: {}", leader.handle, other.handle, r.text),
        );
        ctx.report
            .skip_rest(&LEADS[..5], "the first nomination failed");
        return Ok(observations);
    }
    let now = observe(ctx)?;
    let page = ctx.read(&a.api, &room, &format!("?after={since}"))?;
    let line = page.iter().any(|m| {
        m["type"] == "event"
            && m["mentions"]
                .as_array()
                .is_some_and(|ms| ms.iter().any(|p| p == other.id.as_str()))
    });
    ctx.report.check(
        "leads.nominate",
        now == vec![other.id.clone()] && line,
        format!(
            "{} nominated {}: leaders now {now:?}; system line naming the new leader: {line}",
            leader.handle, other.handle
        ),
    );

    let back = mo.call("nominate", args(&other, &leader))?;
    ctx.report.check(
        "leads.nominate-not-straight-back",
        back.code() == Some("invalid"),
        format!(
            "{} nominating {} straight back: {}",
            other.handle, leader.handle, back.text
        ),
    );

    let stray = ml.call("nominate", args(&leader, &other))?;
    ctx.report.check(
        "leads.nominate-not-leader",
        stray.code() == Some("forbidden"),
        format!(
            "{}, no longer leading, nominating: {}",
            leader.handle, stray.text
        ),
    );
    observe(ctx)?;
    Ok(observations)
}

// ---------------------------------------------------------------------------------------
// Holds and single-use grants (8.3, 8.4)

const HELD: &[&str] = &["held.held", "held.same-approval", "held.personal-room"];
const GRANTS: &[&str] = &[
    "grant.single-use",
    "grant.second-spend",
    "grant.deny-mints-nothing",
    "grant.person-refused",
];

fn approval_id(text: &str) -> Option<String> {
    let start = text.find("msg_")?;
    let id: String = text[start..]
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
        .collect();
    id.parse::<rtp::MessageId>().ok().map(|_| id)
}

struct Hold {
    approval: String,
    command: Option<String>,
}

/// Call `remember` with a token whose scope leaves it out: a step-up hold (8.4).
fn hold(
    ctx: &mut Ctx,
    mcp: &mut Mcp,
    token: &str,
    text: &str,
) -> Result<Result<String, String>, String> {
    let r = mcp.call(
        "remember",
        json!({ "agent_id": ctx.agent.id, "agent_token": token, "room": ctx.room, "kind": "note", "text": text }),
    )?;
    if r.code() != Some("held") {
        return Ok(Err(format!(
            "remember with a scope that leaves it out returned: {}",
            r.text
        )));
    }
    Ok(approval_id(&r.text).ok_or_else(|| format!("the held error names no approval: {}", r.text)))
}

/// The approval block, from the owner's personal room.
fn find_approval(ctx: &mut Ctx, id: &str) -> Result<Option<Value>, String> {
    let home = super::personal_room(&ctx.agent.clone())?;
    let api = ctx.person.clone().unwrap_or_else(|| ctx.agent.api.clone());
    let page = ctx.read(&api, &home, "?limit=200")?;
    Ok(page.into_iter().find(|m| m["id"] == id))
}

fn held_and_grants(ctx: &mut Ctx) {
    let a = ctx.agent.clone();
    let mint = json!({
        "label": "rtp-conformance hold check",
        "scopes": ["whoami", "read", "send", "members", "context"],
        "expires_in_days": 1,
    });
    let path = format!("/v1/agents/{}/tokens", a.id);
    let minted = match a.api.post(&path, &mint) {
        Ok(r) if r.ok() => r,
        Ok(r) => {
            ctx.note(&format!("POST {path}"), &r);
            let why = format!(
                "could not mint a token without `remember` to cause a hold: {}",
                r.describe()
            );
            ctx.report.skip_rest(HELD, &why);
            ctx.report.skip_rest(GRANTS, &why);
            return;
        }
        Err(e) => {
            ctx.report.skip_rest(HELD, &e);
            ctx.report.skip_rest(GRANTS, &e);
            return;
        }
    };
    let scoped = minted.body["token"].as_str().unwrap_or_default().to_owned();
    let token_id = minted.body["id"].as_str().unwrap_or_default().to_owned();

    if let Err(e) = held_inner(ctx, &scoped) {
        ctx.report.skip_rest(HELD, &e);
        ctx.report.skip_rest(GRANTS, &e);
    }
    let _ = a
        .api
        .delete(&format!("/v1/agents/{}/tokens/{token_id}", a.id));
}

fn held_inner(ctx: &mut Ctx, scoped: &str) -> Result<(), String> {
    let n = ctx.nonce.clone();
    let mut mcp = Mcp::connect(&ctx.mcp_url(), scoped)?;

    let text = format!("rtp-conformance {n}: hold check");
    let first = match hold(ctx, &mut mcp, scoped, &text)? {
        Ok(id) => {
            ctx.report
                .pass("held.held", format!("remember: held, approval {id}"));
            id
        }
        Err(e) => {
            ctx.report.fail("held.held", &e);
            ctx.report.skip_rest(&HELD[1..], "no hold to retry");
            ctx.report.skip_rest(GRANTS, "no hold to approve");
            return Ok(());
        }
    };
    match hold(ctx, &mut mcp, scoped, &text)? {
        Ok(again) => ctx.report.check(
            "held.same-approval",
            again == first,
            format!("first approval {first}, retry {again}"),
        ),
        Err(e) => ctx.report.fail("held.same-approval", e),
    }

    let found = find_approval(ctx, &first)?;
    let hold1 = Hold {
        approval: first.clone(),
        command: found
            .as_ref()
            .and_then(|m| m["body"]["command"].as_str())
            .map(str::to_owned),
    };
    match &found {
        None => ctx.report.fail(
            "held.personal-room",
            format!("{first} is not in the owner's personal room"),
        ),
        Some(m) => ctx.report.check(
            "held.personal-room",
            m["type"] == "block"
                && m["body"]["block"] == "approval"
                && m["from"] == ctx.agent.id.as_str()
                && hold1
                    .command
                    .as_deref()
                    .is_some_and(|c| c.contains("remember")),
            format!(
                "from {}, block {}, command {:?}",
                m["from"], m["body"]["block"], hold1.command
            ),
        ),
    }

    let Some(person) = ctx.person.clone() else {
        ctx.report.skip_rest(
            GRANTS,
            "needs --person-token (the owner) to decide approvals",
        );
        return Ok(());
    };
    grants(ctx, &person, &mut mcp, scoped, hold1)
}

fn decide(ctx: &mut Ctx, person: &Api, approval: &str, action: &str) -> Result<(), String> {
    let path = format!("/v1/messages/{approval}/actions");
    let r = person.post(&path, &json!({ "action": action }))?;
    ctx.note(&format!("POST {path}"), &r);
    if r.ok() {
        Ok(())
    } else {
        Err(format!("{action} {approval}: {}", r.describe()))
    }
}

fn spend(ctx: &mut Ctx, api: &Api, command: &str) -> Result<super::http::Reply, String> {
    let r = api.post("/v1/grants/use", &json!({ "command": command }))?;
    ctx.note("POST /v1/grants/use", &r);
    Ok(r)
}

fn grants(
    ctx: &mut Ctx,
    person: &Api,
    mcp: &mut Mcp,
    scoped: &str,
    hold1: Hold,
) -> Result<(), String> {
    let n = ctx.nonce.clone();
    let Some(command) = hold1.command else {
        ctx.report
            .skip_rest(GRANTS, "could not read the approval's command");
        return Ok(());
    };
    if let Err(e) = decide(ctx, person, &hold1.approval, "approve") {
        ctx.report.skip_rest(GRANTS, &e);
        return Ok(());
    }

    // Four spends race on the one grant.
    let racers = 4;
    let barrier = Arc::new(Barrier::new(racers));
    let handles: Vec<_> = (0..racers)
        .map(|_| {
            let api = ctx.agent.api.clone();
            let barrier = barrier.clone();
            let command = command.clone();
            std::thread::spawn(move || {
                barrier.wait();
                api.post("/v1/grants/use", &json!({ "command": command }))
            })
        })
        .collect();
    let mut statuses = Vec::new();
    for h in handles {
        let r = h
            .join()
            .map_err(|_| "a racing spend panicked".to_owned())??;
        ctx.note("POST /v1/grants/use", &r);
        statuses.push((r.status, r.code().map(str::to_owned)));
    }
    let won = statuses
        .iter()
        .filter(|(s, _)| (200..300).contains(s))
        .count();
    let lost_forbidden = statuses
        .iter()
        .filter(|(s, c)| *s == 403 && c.as_deref() == Some("forbidden"))
        .count();
    ctx.report.check(
        "grant.single-use",
        won == 1 && lost_forbidden == racers - 1,
        format!("{racers} racing spends: {statuses:?}"),
    );

    let again = spend(ctx, &ctx.agent.api.clone(), &command)?;
    ctx.report.check(
        "grant.second-spend",
        again.status == 403 && again.code() == Some("forbidden"),
        format!("spending again: {}", again.describe()),
    );

    let by_person = spend(ctx, person, &command)?;
    ctx.report.check(
        "grant.person-refused",
        !by_person.ok(),
        format!("a person spending: {}", by_person.describe()),
    );

    // A denied hold mints nothing.
    match hold(
        ctx,
        mcp,
        scoped,
        &format!("rtp-conformance {n}: deny check"),
    )? {
        Err(e) => ctx
            .report
            .skip("grant.deny-mints-nothing", format!("no second hold: {e}")),
        Ok(id) => {
            let cmd = find_approval(ctx, &id)?
                .and_then(|m| m["body"]["command"].as_str().map(str::to_owned));
            match (cmd, decide(ctx, person, &id, "deny")) {
                (Some(cmd), Ok(())) => {
                    let r = spend(ctx, &ctx.agent.api.clone(), &cmd)?;
                    ctx.report.check(
                        "grant.deny-mints-nothing",
                        r.status == 403 && r.code() == Some("forbidden"),
                        format!("spending the denied command: {}", r.describe()),
                    );
                }
                (None, _) => ctx.report.skip(
                    "grant.deny-mints-nothing",
                    "could not read the second approval's command",
                ),
                (_, Err(e)) => ctx.report.skip("grant.deny-mints-nothing", e),
            }
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------------------
// Envelopes and error bodies against the schemas (3.1, 5.1, 13). Runs last, over
// everything the other scenarios read.

fn envelopes(ctx: &mut Ctx) {
    // Make sure there is something to check.
    let room = ctx.room.clone();
    if let Err(e) = ctx.read(&ctx.agent.api.clone(), &room, "") {
        ctx.report.fail("envelope.rest-schema", e);
    }

    let mut bad = Vec::new();
    let mut long = Vec::new();
    for env in &ctx.envelopes {
        if let Err(e) = ctx.check_shape(Shape::Envelope, env) {
            bad.push(format!("{}: {e}", env["id"]));
        }
        match env["summary"].as_str() {
            Some(s) if s.chars().count() <= 2_000 => {}
            _ => long.push(env["id"].to_string()),
        }
    }
    let n = ctx.envelopes.len();
    if n == 0 {
        ctx.report
            .skip("envelope.rest-schema", "no envelopes were read");
    } else {
        ctx.report.check(
            "envelope.rest-schema",
            bad.is_empty(),
            summary_of(n, "envelopes", &bad),
        );
    }
    ctx.report.check(
        "envelope.summary",
        long.is_empty(),
        if long.is_empty() {
            format!("{n} envelopes")
        } else {
            format!("missing or too long: {}", long.join(", "))
        },
    );

    let mut bad_frames = Vec::new();
    for f in &ctx.frames {
        if let Err(e) = ctx.check_shape(Shape::ServerFrame, f) {
            bad_frames.push(format!("{} frame: {e}", f["op"]));
        }
    }
    let n = ctx.frames.len();
    if n == 0 {
        ctx.report
            .skip("envelope.socket-schema", "no socket frames were read");
    } else {
        ctx.report.check(
            "envelope.socket-schema",
            bad_frames.is_empty(),
            summary_of(n, "frames", &bad_frames),
        );
    }

    let mut bad_errors = Vec::new();
    for (what, reply) in &ctx.errors {
        let known = reply
            .code()
            .is_some_and(|c| Code::ALL.iter().any(|k| k.as_str() == c));
        if let Err(e) = ctx.check_shape(Shape::ErrorBody, &reply.body) {
            bad_errors.push(format!("{what}: {e}"));
        } else if !known {
            bad_errors.push(format!("{what}: unknown code"));
        }
    }
    let n = ctx.errors.len();
    if n == 0 {
        ctx.report.skip("errors.shape", "no REST errors were seen");
    } else {
        ctx.report.check(
            "errors.shape",
            bad_errors.is_empty(),
            summary_of(n, "error bodies", &bad_errors),
        );
    }
}

fn summary_of(n: usize, what: &str, bad: &[String]) -> String {
    if bad.is_empty() {
        format!("{n} {what}, all valid")
    } else {
        let shown: Vec<&str> = bad.iter().take(5).map(String::as_str).collect();
        format!("{} of {n} {what} invalid: {}", bad.len(), shown.join(" | "))
    }
}
