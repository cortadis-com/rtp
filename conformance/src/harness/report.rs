//! The MUSTs the harness checks, and the PASS/FAIL/SKIP report.

use serde_json::{Value, json};

/// One MUST from `spec.md`: a stable ID, its section, and what it says.
pub struct Must {
    pub id: &'static str,
    pub section: &'static str,
    pub text: &'static str,
}

macro_rules! musts {
    ($($id:literal, $section:literal, $text:literal;)+) => {
        /// Every MUST the harness checks, in the order it runs them.
        pub const MUSTS: &[Must] = &[$(Must { id: $id, section: $section, text: $text }),+];
    };
}

musts! {
    "socket.invalid-frame", "5.1",
        "A frame with an unknown `op` is answered with an `error` frame with code `invalid`, and the socket stays open.";
    "socket.subscribe-non-member", "5.4",
        "`subscribe` to a room the principal is not a member of is answered with an `error` with code `not_found`.";
    "rest.non-member-not-found", "4",
        "A principal that is not a member gets `not_found` for the room and anything in it.";
    "resume.first-event", "5.5",
        "After `subscribe` with `after`, the first `event` is `after + 1`.";
    "resume.no-gaps", "5.5",
        "Per room, `event` frames arrive in strictly increasing `seq`, each the previous plus one, with no duplicates.";
    "resume.subscribed-seq", "5.4",
        "`subscribed.seq` is the last `seq` sent, or `after` when nothing was.";
    "resume.live-after-backfill", "5.4",
        "A message posted after `subscribed` arrives live as the next `seq`, with nothing missed in between.";
    "resume.reconnect", "5.4",
        "After a reconnect, `subscribe` with the last `seq` seen delivers what landed meanwhile, with no gap and no duplicate.";
    "leads.first-leader", "6.2",
        "In a run with no mentions, the first agent to speak leads it.";
    "leads.unasked-refused", "6.3",
        "An agent that does not lead, was not mentioned, and is not taking over from an absent leader is refused with `conflict`, and the budget is not charged.";
    "leads.nominate", "6.4",
        "The leader may hand the lead to another agent with `nominate`, and the handover posts a system line naming the new leader in its `mentions`.";
    "leads.nominate-not-straight-back", "6.4",
        "The agent that was just handed the lead cannot nominate the agent that handed it over: `invalid`.";
    "leads.nominate-not-leader", "6.4",
        "`nominate` from an agent that does not lead the current run is refused with `forbidden`.";
    "leads.one-leader", "6.2",
        "A run has one leader: the members list never shows two agents leading at once.";
    "held.held", "8.4",
        "A held call fails with the `held` error, naming the approval's message ID.";
    "held.same-approval", "8.4",
        "A retry before anyone decides finds the same approval, not a new one.";
    "held.personal-room", "8.4",
        "The approval is an `approval` block posted as the agent in its owner's personal room, with the call as its `command`.";
    "grant.single-use", "8.3",
        "A grant is spent at most once: of several spends racing on one grant, exactly one succeeds.";
    "grant.second-spend", "8.3",
        "A spent grant is gone: a second spend fails with `forbidden`.";
    "grant.deny-mints-nothing", "8.3",
        "A deny mints no grant: spending the denied command fails with `forbidden`.";
    "grant.person-refused", "8.3",
        "A person has nothing to spend: a person's spend is refused.";
    "envelope.rest-schema", "3.1",
        "Every message envelope the server serves over REST validates against `Envelope` in `socket.schema.json`.";
    "envelope.socket-schema", "5.1",
        "Every frame the server sends on the socket validates against `ServerFrame` in `socket.schema.json`.";
    "envelope.summary", "3.1",
        "Every envelope carries a `summary` of at most 2,000 characters.";
    "errors.shape", "13",
        "Every REST error is `{ \"error\": { code, message } }` with a code from `errors.schema.json`.";
}

#[derive(Debug, Clone)]
pub enum Outcome {
    Pass(String),
    Fail(String),
    Skip(String),
}

impl Outcome {
    fn label(&self) -> &'static str {
        match self {
            Outcome::Pass(_) => "PASS",
            Outcome::Fail(_) => "FAIL",
            Outcome::Skip(_) => "SKIP",
        }
    }

    fn detail(&self) -> &str {
        match self {
            Outcome::Pass(d) | Outcome::Fail(d) | Outcome::Skip(d) => d,
        }
    }
}

pub struct Check {
    pub must: &'static Must,
    pub outcome: Outcome,
}

#[derive(Default)]
pub struct Report {
    pub checks: Vec<Check>,
}

fn must(id: &str) -> &'static Must {
    MUSTS
        .iter()
        .find(|m| m.id == id)
        .unwrap_or_else(|| panic!("no MUST {id}"))
}

impl Report {
    pub fn record(&mut self, id: &str, outcome: Outcome) {
        let must = must(id);
        // The first verdict on a MUST stands, except that a failure overrides a pass.
        if let Some(c) = self.checks.iter_mut().find(|c| c.must.id == id) {
            if matches!(outcome, Outcome::Fail(_)) && !matches!(c.outcome, Outcome::Fail(_)) {
                c.outcome = outcome;
            }
            return;
        }
        self.checks.push(Check { must, outcome });
    }

    pub fn pass(&mut self, id: &str, detail: impl Into<String>) {
        self.record(id, Outcome::Pass(detail.into()));
    }

    pub fn fail(&mut self, id: &str, detail: impl Into<String>) {
        self.record(id, Outcome::Fail(detail.into()));
    }

    pub fn skip(&mut self, id: &str, detail: impl Into<String>) {
        self.record(id, Outcome::Skip(detail.into()));
    }

    /// Pass when `ok`, else fail; the detail says what was seen either way.
    pub fn check(&mut self, id: &str, ok: bool, detail: impl Into<String>) {
        if ok {
            self.pass(id, detail);
        } else {
            self.fail(id, detail);
        }
    }

    /// Record a skip for every MUST not yet checked.
    pub fn skip_rest(&mut self, ids: &[&str], why: &str) {
        for id in ids {
            if !self.checks.iter().any(|c| c.must.id == *id) {
                self.skip(id, why);
            }
        }
    }

    pub fn count(&self, label: &str) -> usize {
        self.checks
            .iter()
            .filter(|c| c.outcome.label() == label)
            .count()
    }

    /// In `MUSTS` order.
    fn ordered(&self) -> Vec<&Check> {
        MUSTS
            .iter()
            .filter_map(|m| self.checks.iter().find(|c| c.must.id == m.id))
            .collect()
    }

    pub fn print(&self) {
        for c in self.ordered() {
            println!(
                "{}  {:<34} §{:<4} {}",
                c.outcome.label(),
                c.must.id,
                c.must.section,
                c.must.text
            );
            if !c.outcome.detail().is_empty() {
                println!("      {}", c.outcome.detail());
            }
        }
        println!();
        println!(
            "{} passed, {} failed, {} skipped, of {} MUSTs",
            self.count("PASS"),
            self.count("FAIL"),
            self.count("SKIP"),
            MUSTS.len()
        );
    }

    pub fn to_json(&self) -> Value {
        json!({
            "passed": self.count("PASS"),
            "failed": self.count("FAIL"),
            "skipped": self.count("SKIP"),
            "checks": self.ordered().iter().map(|c| json!({
                "id": c.must.id,
                "section": c.must.section,
                "must": c.must.text,
                "result": c.outcome.label(),
                "detail": c.outcome.detail(),
            })).collect::<Vec<_>>(),
        })
    }
}
