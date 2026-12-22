//! Who leads a room's agents. A run starts whenever a person speaks; through it one agent
//! leads: the first agent that person @mentioned, or else the first to answer. Other agents
//! speak when the latest message from a person or the leader @mentions them, so a stretch
//! of agent talk has one voice steering it and a whole-room question gets one answer. After
//! `LEAD_TERM` agent messages the lead passes to the agent in the run that led least
//! recently; the leader can also hand it on (`nominate`), but not straight back to the
//! agent that just handed it over. A leader that is offline yields to an agent that is
//! here, so a chat that left cannot hold the room shut. The server decides all of it: no
//! agent votes, so no message can talk its way into the lead. The room's agent budget
//! stays the outer limit.
//!
//! These are the rules as pure functions over plain inputs; the server gathers the inputs.

use crate::ids::{AgentId, Principal};
use chrono::{DateTime, Utc};

/// Agent messages in one leader's term.
pub const LEAD_TERM: i32 = 6;
/// How long a chat can go unseen before it is no longer here. Same window as a runner's
/// machine going quiet: past this, the chat has left.
pub const LEAD_AWAY: chrono::Duration = chrono::Duration::minutes(2);

/// What the lead gate knows about an agent, apart from its runner.
pub struct Presence {
    pub stopped: bool,
    /// A chat holds it now.
    pub held: bool,
    pub last_seen: Option<DateTime<Utc>>,
    /// On duty in some room right now.
    pub on_duty: bool,
}

/// What the lead gate knows about an agent's runner, when it has one.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Runner {
    /// Its owner has it paused right now.
    pub paused: bool,
    /// It set its presence to `offline`.
    pub offline: bool,
    /// It is running, and its machine was seen recently.
    pub live: bool,
}

/// Whether this agent can answer. A live runner, a duty it is still polling, or a chat
/// seen within `LEAD_AWAY`. Stopped, paused, or a presence of `offline` cannot.
///
/// No runner and no chat is not here. Chat agents often have no runner at all, so a
/// missing runner on its own is not what makes a leader offline: two of those still
/// follow the lead. A held chat that has gone quiet, or a runner that started and died,
/// is offline.
pub fn agent_present(p: &Presence, runner: Option<Runner>, now: DateTime<Utc>) -> bool {
    if p.stopped {
        return false;
    }
    if let Some(runner) = runner {
        if runner.paused || runner.offline {
            return false;
        }
        if runner.live {
            return true;
        }
    }
    if p.on_duty {
        return true;
    }
    p.held && p.last_seen.is_some_and(|seen| seen > now - LEAD_AWAY)
}

/// The run's first leader: the first of `mentioned` (the person's message, in order) that
/// passes `is_agent_member`, else `sender`.
pub fn first_leader(
    mentioned: &[Principal],
    is_agent_member: impl Fn(&AgentId) -> bool,
    sender: &AgentId,
) -> AgentId {
    mentioned
        .iter()
        .find_map(|p| match p {
            Principal::Agent(a) if is_agent_member(a) => Some(a.clone()),
            _ => None,
        })
        .unwrap_or_else(|| sender.clone())
}

/// Who takes over from `current` at the end of a term: of `candidates` other than it, the
/// one that led least recently in the room (never first), the first listed on a tie. None
/// when nobody else is in the run.
pub fn next_leader(
    current: &AgentId,
    candidates: &[AgentId],
    history: &[(AgentId, DateTime<Utc>)],
) -> Option<AgentId> {
    let led = |a: &AgentId| history.iter().find(|(h, _)| h == a).map(|(_, at)| *at);
    let mut best: Option<(&AgentId, Option<DateTime<Utc>>)> = None;
    for a in candidates.iter().filter(|a| *a != current) {
        let at = led(a);
        let better = match &best {
            None => true,
            // Never led beats having led; otherwise the older lead wins.
            Some((_, best_at)) => match (at, best_at) {
                (None, Some(_)) => true,
                (Some(at), Some(best_at)) => at < *best_at,
                _ => false,
            },
        };
        if better {
            best = Some((a, at));
        }
    }
    best.map(|(a, _)| a.clone())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ids::PersonId;
    use chrono::Duration;

    #[test]
    fn the_person_picks_the_first_leader_by_mentioning_it() {
        let (cc, scout, me) = (AgentId::new(), AgentId::new(), AgentId::new());
        let person = Principal::Person(PersonId::new());
        let mentioned = [
            person,
            Principal::Agent(cc.clone()),
            Principal::Agent(scout.clone()),
        ];
        assert_eq!(first_leader(&mentioned, |_| true, &me), cc);
        // Someone mentioned who isn't an agent in the room doesn't count.
        assert_eq!(first_leader(&mentioned, |a| *a == scout, &me), scout);
        // Nobody mentioned: the first agent to answer leads.
        assert_eq!(first_leader(&[], |_| true, &me), me);
    }

    #[test]
    fn the_lead_passes_to_whoever_led_least_recently() {
        let (a, b, c) = (AgentId::new(), AgentId::new(), AgentId::new());
        let now = Utc::now();
        let all = [a.clone(), b.clone(), c.clone()];
        // c never led: it goes first.
        let history = [(a.clone(), now), (b.clone(), now - Duration::hours(1))];
        assert_eq!(next_leader(&a, &all, &history), Some(c.clone()));
        // Everyone led: the oldest lead wins.
        let history = [
            (a.clone(), now),
            (b.clone(), now - Duration::hours(2)),
            (c.clone(), now - Duration::hours(1)),
        ];
        assert_eq!(next_leader(&a, &all, &history), Some(b.clone()));
        // Alone in the run: nobody takes over.
        assert_eq!(next_leader(&a, std::slice::from_ref(&a), &history), None);
        // A tie goes to the first listed.
        assert_eq!(next_leader(&a, &all, &[]), Some(b.clone()));
    }

    fn presence(held: bool, seen: Option<DateTime<Utc>>) -> Presence {
        Presence {
            stopped: false,
            held,
            last_seen: seen,
            on_duty: false,
        }
    }

    const LIVE: Runner = Runner {
        paused: false,
        offline: false,
        live: true,
    };

    #[test]
    fn a_chat_that_left_is_offline_and_one_with_no_runner_is_not_here_either() {
        let now = Utc::now();
        // Never held, no runner: not here. The lead still holds between two of these.
        assert!(!agent_present(&presence(false, None), None, now));
        // Held and just seen: here, runner or not.
        assert!(agent_present(&presence(true, Some(now)), None, now));
        // Held, then quiet past the window: offline.
        let away = now - LEAD_AWAY - Duration::seconds(1);
        assert!(!agent_present(&presence(true, Some(away)), None, now));

        assert!(agent_present(&presence(false, None), Some(LIVE), now));
        // A runner that started and died is not here.
        let exited = Runner {
            live: false,
            ..LIVE
        };
        assert!(!agent_present(&presence(false, None), Some(exited), now));
        // A dead runner does not hide a chat seen just now.
        assert!(agent_present(&presence(true, Some(now)), Some(exited), now));

        let said_offline = Runner {
            offline: true,
            ..LIVE
        };
        assert!(!agent_present(
            &presence(true, Some(now)),
            Some(said_offline),
            now
        ));

        let paused = Runner {
            paused: true,
            ..LIVE
        };
        assert!(!agent_present(
            &presence(true, Some(now)),
            Some(paused),
            now
        ));

        let mut stopped = presence(true, Some(now));
        stopped.stopped = true;
        assert!(!agent_present(&stopped, Some(LIVE), now));

        let mut duty = presence(false, None);
        duty.on_duty = true;
        assert!(agent_present(&duty, None, now));
        // Paused beats on duty.
        assert!(!agent_present(&duty, Some(paused), now));
    }
}
