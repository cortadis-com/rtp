//! Who takes a turn on a thread. A person's message opens a thread; the server ranks the
//! agents and offers the thread to the first, which is the agent v1 would make the run's
//! first leader. The offered agent accepts by naming the offer, or declines, or lets the
//! offer run out, and the thread passes to the next in line. Accepting gives a lease; the
//! owner can renew it, finish the work, give the thread up, or nominate another agent, but
//! not itself, not the agent that just handed it over, and not past two hops. When nobody
//! is left the thread escalates to a person. A send by the offered agent accepts, a send
//! by the owner renews, and an agent that was asked may speak without taking the thread.
//! Anyone else is refused. There is no takeover from an absent holder and no rotation
//! after a term of messages: those are v1.
//!
//! These are the rules as pure functions over plain inputs; the server gathers the
//! inputs. Every call takes `now` and first expires a lapsed offer or lease (`ends <=
//! now`), so an accept at or after `ends` is refused. Expiry that happens before a refused
//! move is returned on the refusal. A timer can also call [`Thread::expire`] on its own.

use crate::errors::Code;
use crate::ids::{AgentId, Principal};
use crate::leads;
use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::fmt;

/// Shortest offer a room may set.
pub const OFFER_MIN: Duration = Duration::seconds(60);
/// How long an offer stands, unless the room sets longer.
pub const DEFAULT_OFFER: Duration = Duration::seconds(60);
/// How long a lease lasts unless its owner renews it.
pub const DEFAULT_LEASE: Duration = Duration::seconds(300);
/// Nomination hops per thread.
pub const MAX_HOPS: u32 = 2;

/// How long an offer stands and how long a lease lasts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(into = "TimingWire", try_from = "TimingWire")]
pub struct Timing {
    offer: Duration,
    lease: Duration,
}

/// Why [`Timing::new`] refused the pair.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimingError {
    /// `offer` is shorter than [`OFFER_MIN`].
    OfferTooShort,
    /// `lease` is shorter than `offer`.
    LeaseShorterThanOffer,
}

impl fmt::Display for TimingError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::OfferTooShort => f.write_str("offer is shorter than 60 seconds"),
            Self::LeaseShorterThanOffer => f.write_str("lease is shorter than offer"),
        }
    }
}

/// Whole seconds: chrono's `Duration` has no serde impl in this crate.
mod duration_secs {
    use chrono::Duration;
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(duration: &Duration, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_i64(duration.num_seconds())
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Duration, D::Error> {
        let secs = i64::deserialize(deserializer)?;
        Duration::try_seconds(secs)
            .ok_or_else(|| serde::de::Error::custom("duration seconds out of range"))
    }
}

#[derive(Serialize, Deserialize)]
struct TimingWire {
    #[serde(with = "duration_secs")]
    offer_secs: Duration,
    #[serde(with = "duration_secs")]
    lease_secs: Duration,
}

impl From<Timing> for TimingWire {
    fn from(timing: Timing) -> Self {
        Self {
            offer_secs: timing.offer,
            lease_secs: timing.lease,
        }
    }
}

impl TryFrom<TimingWire> for Timing {
    type Error = TimingError;

    fn try_from(wire: TimingWire) -> Result<Self, Self::Error> {
        Self::new(wire.offer_secs, wire.lease_secs)
    }
}

impl Timing {
    /// `offer` at least [`OFFER_MIN`], and `lease` at least `offer`.
    pub fn new(offer: Duration, lease: Duration) -> Result<Self, TimingError> {
        if offer < OFFER_MIN {
            return Err(TimingError::OfferTooShort);
        }
        if lease < offer {
            return Err(TimingError::LeaseShorterThanOffer);
        }
        Ok(Self { offer, lease })
    }

    /// How long an offer stands.
    pub fn offer(self) -> Duration {
        self.offer
    }

    /// How long a lease lasts.
    pub fn lease(self) -> Duration {
        self.lease
    }
}

impl Default for Timing {
    fn default() -> Self {
        Self {
            offer: DEFAULT_OFFER,
            lease: DEFAULT_LEASE,
        }
    }
}

/// Where the thread is.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum Status {
    /// Offer number `offer` stands for `agent` until `ends`.
    Offered {
        agent: AgentId,
        offer: u32,
        ends: DateTime<Utc>,
    },
    /// `agent` holds a lease until `ends`.
    Owned { agent: AgentId, ends: DateTime<Utc> },
    /// Every agent passed; the thread waits for a person.
    Escalated,
    /// The owner finished it.
    Done,
}

/// What the holder can do.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(into = "MoveWire", from = "MoveWire")]
pub enum Move {
    /// Accept offer number `n`.
    Accept(u32),
    /// Pass on offer number `n`.
    Decline(u32),
    /// Extend the lease.
    Renew,
    /// Give the thread up: it goes to the next agent in line.
    Release,
    /// The work is done.
    Finish,
    /// Hand the thread to another agent.
    Nominate(AgentId),
}

/// Internally tagged like [`Status`]: tuple variants cannot carry `tag = "type"` themselves.
#[derive(Serialize, Deserialize)]
#[serde(tag = "type")]
enum MoveWire {
    Accept { offer: u32 },
    Decline { offer: u32 },
    Renew,
    Release,
    Finish,
    Nominate { to: AgentId },
}

impl From<Move> for MoveWire {
    fn from(mv: Move) -> Self {
        match mv {
            Move::Accept(offer) => Self::Accept { offer },
            Move::Decline(offer) => Self::Decline { offer },
            Move::Renew => Self::Renew,
            Move::Release => Self::Release,
            Move::Finish => Self::Finish,
            Move::Nominate(to) => Self::Nominate { to },
        }
    }
}

impl From<MoveWire> for Move {
    fn from(wire: MoveWire) -> Self {
        match wire {
            MoveWire::Accept { offer } => Self::Accept(offer),
            MoveWire::Decline { offer } => Self::Decline(offer),
            MoveWire::Renew => Self::Renew,
            MoveWire::Release => Self::Release,
            MoveWire::Finish => Self::Finish,
            MoveWire::Nominate { to } => Self::Nominate(to),
        }
    }
}

/// What a call did, in order. The server can turn these into room events later.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum Happened {
    OfferMade {
        agent: AgentId,
        offer: u32,
        ends: DateTime<Utc>,
    },
    OfferDeclined {
        agent: AgentId,
        offer: u32,
    },
    OfferExpired {
        agent: AgentId,
        offer: u32,
    },
    ClaimGranted {
        agent: AgentId,
        ends: DateTime<Utc>,
    },
    LeaseRenewed {
        agent: AgentId,
        ends: DateTime<Utc>,
    },
    ClaimReleased {
        agent: AgentId,
    },
    LeaseExpired {
        agent: AgentId,
    },
    Nominated {
        from: AgentId,
        to: AgentId,
    },
    TurnEscalated,
    TurnFinished {
        agent: AgentId,
    },
}

/// Why a call was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    /// The caller is not the agent the thread is offered to or owned by.
    NotHolder,
    /// The offer number is not the one standing.
    StaleOffer,
    /// The thread is not in a state that allows this move.
    WrongState,
    /// Nominate named the caller.
    NominateSelf,
    /// Nominate named the agent that just handed the thread over.
    NominateBack,
    /// The thread has already used [`MAX_HOPS`] nominations.
    HopsSpent,
    /// A send by an agent that was not asked, and does not hold the thread.
    Unasked,
}

impl Error {
    /// The wire code this refusal maps to.
    pub fn code(self) -> Code {
        match self {
            Self::NotHolder => Code::Forbidden,
            Self::StaleOffer | Self::WrongState | Self::Unasked => Code::Conflict,
            Self::NominateSelf | Self::NominateBack | Self::HopsSpent => Code::Invalid,
        }
    }
}

/// A refused call. `happened` is the expiry that ran first, if any.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refusal {
    pub error: Error,
    pub happened: Vec<Happened>,
}

impl Refusal {
    pub fn code(&self) -> Code {
        self.error.code()
    }
}

/// One thread: a v1 run, with a ranked line of agents still to offer.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Thread {
    status: Status,
    queue: VecDeque<AgentId>,
    offers: u32,
    hops: u32,
    handed_by: Option<AgentId>,
    timing: Timing,
    line_len: u32,
}

impl Thread {
    /// Open a thread. The first agent in line is [`leads::first_leader`]; `rest` is the
    /// rest of the ranked line, as the server built it. An agent listed twice keeps only
    /// its first place: no agent is offered the thread twice from the line. Returns the
    /// thread and its first [`Happened::OfferMade`].
    pub fn open(
        mentioned: &[Principal],
        is_agent_member: impl Fn(&AgentId) -> bool,
        sender: &AgentId,
        rest: &[AgentId],
        timing: Timing,
        now: DateTime<Utc>,
    ) -> (Self, Vec<Happened>) {
        let first = leads::first_leader(mentioned, is_agent_member, sender);
        let mut queue = VecDeque::with_capacity(1 + rest.len());
        queue.push_back(first);
        for agent in rest {
            if !queue.contains(agent) {
                queue.push_back(agent.clone());
            }
        }
        let line_len = queue.len() as u32;
        let mut thread = Self {
            status: Status::Done,
            queue,
            offers: 0,
            hops: 0,
            handed_by: None,
            timing,
            line_len,
        };
        let mut happened = Vec::new();
        thread.advance(now, &mut happened);
        (thread, happened)
    }

    /// Expire a lapsed offer or lease. Every other call does this first; a timer can
    /// call it on its own.
    pub fn expire(&mut self, now: DateTime<Utc>) -> Vec<Happened> {
        self.expire_lapsed(now)
    }

    /// A move by `agent`. Only the current holder may move.
    pub fn apply(
        &mut self,
        agent: &AgentId,
        mv: Move,
        now: DateTime<Utc>,
    ) -> Result<Vec<Happened>, Refusal> {
        let mut happened = self.expire_lapsed(now);
        if self.holder() != Some(agent) {
            // An accept or decline names an offer; once that offer is gone (it expired,
            // or the thread moved on) the caller raced a change, not a permission.
            let error = match mv {
                Move::Accept(_) | Move::Decline(_) => Error::StaleOffer,
                _ => Error::NotHolder,
            };
            return Err(Refusal { error, happened });
        }
        match self.try_move(agent, mv, now) {
            Ok(more) => {
                happened.extend(more);
                Ok(happened)
            }
            Err(error) => Err(Refusal { error, happened }),
        }
    }

    /// The v2 send gate. After expiry: the offered speaker accepts, the owner renews, an
    /// asked speaker is allowed without changing the thread, anyone else is refused.
    pub fn send(
        &mut self,
        speaker: &AgentId,
        asked: bool,
        now: DateTime<Utc>,
    ) -> Result<Vec<Happened>, Refusal> {
        let mut happened = self.expire_lapsed(now);
        match &self.status {
            Status::Offered { agent, .. } if agent == speaker => {
                let agent = speaker.clone();
                let ends = now + self.timing.lease;
                self.status = Status::Owned {
                    agent: agent.clone(),
                    ends,
                };
                happened.push(Happened::ClaimGranted { agent, ends });
                Ok(happened)
            }
            Status::Owned { agent, .. } if agent == speaker => {
                let ends = now + self.timing.lease;
                self.status = Status::Owned {
                    agent: speaker.clone(),
                    ends,
                };
                happened.push(Happened::LeaseRenewed {
                    agent: speaker.clone(),
                    ends,
                });
                Ok(happened)
            }
            _ if asked => Ok(happened),
            _ => Err(Refusal {
                error: Error::Unasked,
                happened,
            }),
        }
    }

    pub fn status(&self) -> &Status {
        &self.status
    }

    /// Who holds the thread: offered to them, or they own it.
    pub fn holder(&self) -> Option<&AgentId> {
        match &self.status {
            Status::Offered { agent, .. } | Status::Owned { agent, .. } => Some(agent),
            Status::Escalated | Status::Done => None,
        }
    }

    /// When the standing offer or lease ends.
    pub fn ends(&self) -> Option<DateTime<Utc>> {
        match &self.status {
            Status::Offered { ends, .. } | Status::Owned { ends, .. } => Some(*ends),
            Status::Escalated | Status::Done => None,
        }
    }

    /// Offers made so far, including the standing one.
    pub fn offers_made(&self) -> u32 {
        self.offers
    }

    /// Agents on the ranked line when the thread opened.
    pub fn line_len(&self) -> u32 {
        self.line_len
    }

    pub fn hops(&self) -> u32 {
        self.hops
    }

    pub fn timing(&self) -> Timing {
        self.timing
    }

    fn expire_lapsed(&mut self, now: DateTime<Utc>) -> Vec<Happened> {
        let mut happened = Vec::new();
        match &self.status {
            Status::Offered { agent, offer, ends } if *ends <= now => {
                happened.push(Happened::OfferExpired {
                    agent: agent.clone(),
                    offer: *offer,
                });
                self.advance(now, &mut happened);
            }
            Status::Owned { agent, ends } if *ends <= now => {
                happened.push(Happened::LeaseExpired {
                    agent: agent.clone(),
                });
                self.advance(now, &mut happened);
            }
            _ => {}
        }
        happened
    }

    /// Offer the thread to the next agent in line, or escalate when nobody is left.
    fn advance(&mut self, now: DateTime<Utc>, happened: &mut Vec<Happened>) {
        match self.queue.pop_front() {
            None => {
                self.status = Status::Escalated;
                happened.push(Happened::TurnEscalated);
            }
            Some(agent) => {
                let offer = self.offers;
                self.offers += 1;
                let ends = now + self.timing.offer;
                self.status = Status::Offered {
                    agent: agent.clone(),
                    offer,
                    ends,
                };
                happened.push(Happened::OfferMade { agent, offer, ends });
            }
        }
    }

    fn try_move(
        &mut self,
        agent: &AgentId,
        mv: Move,
        now: DateTime<Utc>,
    ) -> Result<Vec<Happened>, Error> {
        let mut happened = Vec::new();
        match mv {
            Move::Accept(n) => match &self.status {
                Status::Offered { offer, ends, .. } => {
                    if *offer != n || now >= *ends {
                        return Err(Error::StaleOffer);
                    }
                    let ends = now + self.timing.lease;
                    self.status = Status::Owned {
                        agent: agent.clone(),
                        ends,
                    };
                    happened.push(Happened::ClaimGranted {
                        agent: agent.clone(),
                        ends,
                    });
                    Ok(happened)
                }
                _ => Err(Error::WrongState),
            },
            Move::Decline(n) => match &self.status {
                Status::Offered { offer, .. } => {
                    if *offer != n {
                        return Err(Error::StaleOffer);
                    }
                    happened.push(Happened::OfferDeclined {
                        agent: agent.clone(),
                        offer: n,
                    });
                    self.advance(now, &mut happened);
                    Ok(happened)
                }
                _ => Err(Error::WrongState),
            },
            Move::Renew => match &self.status {
                Status::Owned { ends, .. } => {
                    if now >= *ends {
                        return Err(Error::WrongState);
                    }
                    let ends = now + self.timing.lease;
                    self.status = Status::Owned {
                        agent: agent.clone(),
                        ends,
                    };
                    happened.push(Happened::LeaseRenewed {
                        agent: agent.clone(),
                        ends,
                    });
                    Ok(happened)
                }
                _ => Err(Error::WrongState),
            },
            Move::Release => match &self.status {
                Status::Owned { .. } => {
                    happened.push(Happened::ClaimReleased {
                        agent: agent.clone(),
                    });
                    self.advance(now, &mut happened);
                    Ok(happened)
                }
                _ => Err(Error::WrongState),
            },
            Move::Finish => match &self.status {
                Status::Owned { .. } => {
                    self.status = Status::Done;
                    happened.push(Happened::TurnFinished {
                        agent: agent.clone(),
                    });
                    Ok(happened)
                }
                _ => Err(Error::WrongState),
            },
            Move::Nominate(to) => match &self.status {
                Status::Owned { .. } => {
                    if to == *agent {
                        return Err(Error::NominateSelf);
                    }
                    if self.handed_by.as_ref() == Some(&to) {
                        return Err(Error::NominateBack);
                    }
                    if self.hops >= MAX_HOPS {
                        return Err(Error::HopsSpent);
                    }
                    self.hops += 1;
                    self.handed_by = Some(agent.clone());
                    // The nominee gets its turn now, not again from the line. So the holder
                    // is never still queued, and an expired offer never comes back to it.
                    self.queue.retain(|queued| *queued != to);
                    happened.push(Happened::Nominated {
                        from: agent.clone(),
                        to: to.clone(),
                    });
                    let offer = self.offers;
                    self.offers += 1;
                    let ends = now + self.timing.offer;
                    self.status = Status::Offered {
                        agent: to.clone(),
                        offer,
                        ends,
                    };
                    happened.push(Happened::OfferMade {
                        agent: to,
                        offer,
                        ends,
                    });
                    Ok(happened)
                }
                _ => Err(Error::WrongState),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::{HashSet, VecDeque as TestDeque};

    fn t0() -> DateTime<Utc> {
        DateTime::parse_from_rfc3339("2026-01-01T00:00:00Z")
            .unwrap()
            .with_timezone(&Utc)
    }

    fn agents3() -> [AgentId; 3] {
        [AgentId::new(), AgentId::new(), AgentId::new()]
    }

    fn open_line(line: &[AgentId], now: DateTime<Utc>) -> (Thread, Vec<Happened>) {
        Thread::open(&[], |_| true, &line[0], &line[1..], Timing::default(), now)
    }

    fn offer_no(thread: &Thread) -> u32 {
        match thread.status() {
            Status::Offered { offer, .. } => *offer,
            other => panic!("expected an offer, got {other:?}"),
        }
    }

    fn owners(thread: &Thread) -> Vec<AgentId> {
        match thread.status() {
            Status::Owned { agent, .. } => vec![agent.clone()],
            _ => vec![],
        }
    }

    fn assert_inv(thread: &Thread, now: DateTime<Utc>) {
        assert!(owners(thread).len() <= 1);
        match thread.status() {
            Status::Offered { offer, ends, .. } => {
                assert!(*offer < thread.offers_made());
                assert!(now < *ends);
                assert!(*ends <= now + thread.timing().offer());
            }
            Status::Owned { ends, .. } => {
                assert!(now < *ends);
                assert!(*ends <= now + thread.timing().lease());
            }
            Status::Escalated | Status::Done => {}
        }
        assert!(thread.offers_made() <= thread.line_len() + MAX_HOPS);
        assert!(thread.hops() <= MAX_HOPS);
        if matches!(thread.status(), Status::Escalated) {
            assert!(thread.queue.is_empty());
        }
        if let Some(holder) = thread.holder() {
            assert!(!thread.queue.contains(holder));
        }
        let mut queued: Vec<_> = thread.queue.iter().collect();
        queued.sort();
        queued.dedup();
        assert_eq!(queued.len(), thread.queue.len());
    }

    #[test]
    fn timing_new_enforces_the_offer_and_lease_floors() {
        assert_eq!(
            Timing::new(Duration::seconds(59), DEFAULT_LEASE),
            Err(TimingError::OfferTooShort)
        );
        assert_eq!(
            Timing::new(Duration::seconds(90), Duration::seconds(80)),
            Err(TimingError::LeaseShorterThanOffer)
        );
        let ok = Timing::new(OFFER_MIN, OFFER_MIN).unwrap();
        assert_eq!(ok.offer(), OFFER_MIN);
        assert_eq!(ok.lease(), OFFER_MIN);
        let d = Timing::default();
        assert_eq!(d.offer(), DEFAULT_OFFER);
        assert_eq!(d.lease(), DEFAULT_LEASE);
        assert!(d.offer() >= OFFER_MIN);
        assert!(d.offer() <= d.lease());
    }

    #[test]
    fn first_offer_goes_to_the_v1_first_leader() {
        let now = t0();
        let sender = AgentId::new();
        let mentioned = AgentId::new();
        let rest = AgentId::new();
        let principals = [
            Principal::Person(crate::ids::PersonId::new()),
            Principal::Agent(mentioned.clone()),
        ];
        let (thread, happened) = Thread::open(
            &principals,
            |_| true,
            &sender,
            std::slice::from_ref(&rest),
            Timing::default(),
            now,
        );
        match thread.status() {
            Status::Offered { agent, offer, ends } => {
                assert_eq!(agent, &mentioned);
                assert_eq!(*offer, 0);
                assert_eq!(*ends, now + DEFAULT_OFFER);
            }
            other => panic!("expected an offer, got {other:?}"),
        }
        assert_eq!(
            happened,
            vec![Happened::OfferMade {
                agent: mentioned,
                offer: 0,
                ends: now + DEFAULT_OFFER,
            }]
        );

        let (thread, _) = Thread::open(&[], |_| true, &sender, &[], Timing::default(), now);
        assert_eq!(thread.holder(), Some(&sender));
    }

    #[test]
    fn exactly_one_owner() {
        let now = t0();
        let [a, b, _] = agents3();
        let (mut thread, _) = open_line(&[a.clone(), b.clone()], now);
        let n = offer_no(&thread);
        thread.apply(&a, Move::Accept(n), now).unwrap();
        assert_eq!(owners(&thread), vec![a.clone()]);
        let refused = thread.apply(&b, Move::Accept(n), now).unwrap_err();
        assert_eq!(refused.error, Error::StaleOffer);
        assert_eq!(refused.code(), Code::Conflict);
        let refused = thread.apply(&b, Move::Finish, now).unwrap_err();
        assert_eq!(refused.error, Error::NotHolder);
        assert_eq!(refused.code(), Code::Forbidden);
        assert_eq!(owners(&thread), vec![a.clone()]);
        thread.apply(&a, Move::Finish, now).unwrap();
        assert!(owners(&thread).is_empty());
        assert_eq!(thread.status(), &Status::Done);
    }

    #[test]
    fn accept_racing_expiry_expiry_first_refuses_accept_first_keeps_the_sole_owner() {
        let start = t0();
        let [a, b, _] = agents3();

        let (mut late, _) = open_line(&[a.clone(), b.clone()], start);
        let n = offer_no(&late);
        let ends = late.ends().unwrap();
        let refused = late.apply(&a, Move::Accept(n), ends).unwrap_err();
        assert_eq!(refused.error, Error::StaleOffer);
        assert_eq!(refused.code(), Code::Conflict);
        assert!(
            refused
                .happened
                .iter()
                .any(|h| matches!(h, Happened::OfferExpired { .. }))
        );
        assert_eq!(late.holder(), Some(&b));
        assert_ne!(offer_no(&late), n);
        assert!(owners(&late).is_empty());
        assert!(owners(&late).len() <= 1);

        let (mut early, _) = open_line(&[a.clone(), b.clone()], start);
        let n = offer_no(&early);
        let ends = early.ends().unwrap();
        early
            .apply(&a, Move::Accept(n), ends - Duration::seconds(1))
            .unwrap();
        assert_eq!(owners(&early), vec![a.clone()]);
        early.expire(ends);
        assert_eq!(owners(&early), vec![a.clone()]);
        assert_eq!(early.holder(), Some(&a));
    }

    #[test]
    fn implicit_accept_on_send_and_refusal_of_a_late_send() {
        let start = t0();
        let [a, b, _] = agents3();

        let (mut thread, _) = open_line(&[a.clone(), b.clone()], start);
        thread.send(&a, false, start).unwrap();
        assert_eq!(owners(&thread), vec![a.clone()]);
        thread
            .send(&a, false, start + Duration::seconds(1))
            .unwrap();
        assert_eq!(owners(&thread), vec![a.clone()]);

        let (mut late, _) = open_line(&[a.clone(), b.clone()], start);
        let ends = late.ends().unwrap();
        let refused = late.send(&a, false, ends).unwrap_err();
        assert_eq!(refused.error, Error::Unasked);
        assert_eq!(refused.code(), Code::Conflict);
        assert!(
            refused
                .happened
                .iter()
                .any(|h| matches!(h, Happened::OfferExpired { .. }))
        );
        assert_eq!(late.holder(), Some(&b));
        assert!(owners(&late).is_empty());

        late.send(&a, true, ends).unwrap();
        assert_eq!(late.holder(), Some(&b));
        assert!(owners(&late).is_empty());
    }

    #[test]
    fn at_most_n_plus_max_hops_offers() {
        let now = t0();
        let [a, b, c] = agents3();
        // The bound is tight when the nominees are not in the line; a nominee that is
        // leaves it, and the thread makes fewer offers.
        let (mut thread, _) = open_line(std::slice::from_ref(&a), now);
        let n = thread.line_len();
        assert_eq!(n, 1);

        thread.apply(&a, Move::Accept(0), now).unwrap();
        thread.apply(&a, Move::Nominate(b.clone()), now).unwrap();
        thread
            .apply(&b, Move::Accept(offer_no(&thread)), now)
            .unwrap();
        thread.apply(&b, Move::Nominate(c.clone()), now).unwrap();
        thread
            .apply(&c, Move::Accept(offer_no(&thread)), now)
            .unwrap();
        let refused = thread
            .apply(&c, Move::Nominate(a.clone()), now)
            .unwrap_err();
        assert_eq!(refused.error, Error::HopsSpent);
        assert_eq!(refused.code(), Code::Invalid);

        thread.apply(&c, Move::Release, now).unwrap();
        while matches!(thread.status(), Status::Offered { .. }) {
            let holder = thread.holder().unwrap().clone();
            let offer = offer_no(&thread);
            thread.apply(&holder, Move::Decline(offer), now).unwrap();
        }
        assert!(thread.offers_made() <= n + MAX_HOPS);
        assert_eq!(thread.offers_made(), n + MAX_HOPS);
        assert_eq!(thread.status(), &Status::Escalated);
    }

    #[test]
    fn escalation_when_every_agent_declines_or_lets_its_offer_lapse_in_any_mix() {
        let start = t0();
        let line = agents3();
        for mask in 0..8u8 {
            let (mut thread, _) = open_line(&line, start);
            let mut now = start;
            for i in 0..3 {
                assert!(matches!(thread.status(), Status::Offered { .. }));
                let holder = thread.holder().unwrap().clone();
                if mask & (1 << i) != 0 {
                    let offer = offer_no(&thread);
                    thread.apply(&holder, Move::Decline(offer), now).unwrap();
                } else {
                    now = thread.ends().unwrap();
                    thread.expire(now);
                }
            }
            assert_eq!(thread.status(), &Status::Escalated, "mix {mask}");
            assert!(thread.queue.is_empty());
        }
    }

    #[test]
    fn a_crashed_holder_loses_the_thread_once_now_passes_ends() {
        let start = t0();
        let [a, b, _] = agents3();
        let (mut thread, _) = open_line(&[a.clone(), b.clone()], start);
        thread.apply(&a, Move::Accept(0), start).unwrap();
        let ends = thread.ends().unwrap();
        assert_eq!(thread.holder(), Some(&a));
        thread.expire(ends);
        assert_ne!(thread.holder(), Some(&a));
        assert_eq!(thread.holder(), Some(&b));

        let (mut offered, _) = open_line(&[a.clone(), b.clone()], start);
        let ends = offered.ends().unwrap();
        offered.expire(ends);
        assert_ne!(offered.holder(), Some(&a));
        assert_eq!(offered.holder(), Some(&b));
    }

    #[test]
    fn nominate_refusals() {
        let now = t0();
        let [a, b, c] = agents3();
        let (mut thread, _) = open_line(std::slice::from_ref(&a), now);
        thread.apply(&a, Move::Accept(0), now).unwrap();

        let refused = thread
            .apply(&a, Move::Nominate(a.clone()), now)
            .unwrap_err();
        assert_eq!(refused.error, Error::NominateSelf);
        assert_eq!(refused.code(), Code::Invalid);

        thread.apply(&a, Move::Nominate(b.clone()), now).unwrap();
        thread
            .apply(&b, Move::Accept(offer_no(&thread)), now)
            .unwrap();
        let refused = thread
            .apply(&b, Move::Nominate(a.clone()), now)
            .unwrap_err();
        assert_eq!(refused.error, Error::NominateBack);
        assert_eq!(refused.code(), Code::Invalid);

        thread.apply(&b, Move::Nominate(c.clone()), now).unwrap();
        thread
            .apply(&c, Move::Accept(offer_no(&thread)), now)
            .unwrap();
        let refused = thread
            .apply(&c, Move::Nominate(a.clone()), now)
            .unwrap_err();
        assert_eq!(refused.error, Error::HopsSpent);

        let outsider = thread.apply(&a, Move::Renew, now).unwrap_err();
        assert_eq!(outsider.error, Error::NotHolder);

        let (mut offered, _) = open_line(&[a.clone(), b.clone()], now);
        let stale = offered.apply(&a, Move::Accept(9), now).unwrap_err();
        assert_eq!(stale.error, Error::StaleOffer);
        assert_eq!(stale.code(), Code::Conflict);
        let wrong = offered.apply(&a, Move::Renew, now).unwrap_err();
        assert_eq!(wrong.error, Error::WrongState);
        assert_eq!(wrong.code(), Code::Conflict);
    }

    #[test]
    fn an_expired_offer_never_comes_back_to_the_same_agent() {
        let now = t0();
        let [a, b, c] = agents3();
        // Listed twice: only the first place counts.
        let (mut thread, _) = open_line(&[a.clone(), a.clone(), b.clone()], now);
        assert_eq!(thread.line_len(), 2);
        let ends = thread.ends().unwrap();
        thread.expire(ends);
        assert_eq!(thread.holder(), Some(&b));
        assert!(thread.send(&a, false, ends).is_err());

        // Nominated while still in line: it leaves the line.
        let (mut thread, _) = open_line(&[a.clone(), b.clone(), c.clone()], now);
        thread.send(&a, false, now).unwrap();
        thread.apply(&a, Move::Nominate(c.clone()), now).unwrap();
        let ends = thread.ends().unwrap();
        thread.expire(ends);
        assert_eq!(thread.holder(), Some(&b));
        thread
            .apply(&b, Move::Decline(offer_no(&thread)), ends)
            .unwrap();
        assert_eq!(thread.status(), &Status::Escalated);
        assert!(thread.send(&c, false, ends).is_err());
    }

    #[test]
    fn every_short_sequence_keeps_one_owner_live_ends_and_the_offer_bound() {
        let start = t0();
        let agents = agents3();
        let (thread, _) = open_line(&agents, start);
        assert_inv(&thread, start);

        let mut seen = HashSet::new();
        let mut frontier = TestDeque::new();
        seen.insert((thread.clone(), start));
        frontier.push_back((thread, start, 0u8));

        while let Some((thread, now, depth)) = frontier.pop_front() {
            if depth == 6 {
                continue;
            }
            for (next, next_now) in successors(&thread, now, &agents) {
                assert_inv(&next, next_now);
                if seen.insert((next.clone(), next_now)) {
                    frontier.push_back((next, next_now, depth + 1));
                }
            }
        }
        assert!(seen.len() > 6);
    }

    fn successors(
        thread: &Thread,
        now: DateTime<Utc>,
        agents: &[AgentId; 3],
    ) -> Vec<(Thread, DateTime<Utc>)> {
        let mut out = Vec::new();
        let mut push = |mut t: Thread, at: DateTime<Utc>| {
            let _ = t.expire(at);
            out.push((t, at));
        };

        push(thread.clone(), now + Duration::seconds(1));
        if let Some(ends) = thread.ends() {
            push(thread.clone(), ends);
        }

        let standing = match thread.status() {
            Status::Offered { offer, .. } => *offer,
            _ => 0,
        };

        for agent in agents {
            for asked in [false, true] {
                let mut t = thread.clone();
                let _ = t.send(agent, asked, now);
                out.push((t, now));
            }
            let moves = [
                Move::Accept(standing),
                Move::Accept(standing.wrapping_add(1)),
                Move::Decline(standing),
                Move::Renew,
                Move::Release,
                Move::Finish,
                Move::Nominate(agents[0].clone()),
                Move::Nominate(agents[1].clone()),
                Move::Nominate(agents[2].clone()),
            ];
            for mv in moves {
                let mut t = thread.clone();
                let _ = t.apply(agent, mv, now);
                out.push((t, now));
            }
        }
        out
    }

    fn assert_same_thread(left: &Thread, right: &Thread) {
        assert_eq!(left.status(), right.status());
        assert_eq!(left.holder(), right.holder());
        assert_eq!(left.ends(), right.ends());
        assert_eq!(left.offers_made(), right.offers_made());
        assert_eq!(left.hops(), right.hops());
        assert_eq!(left, right);
    }

    #[test]
    fn a_thread_round_trips_through_json_and_keeps_the_same_moves() {
        let start = t0();
        let [a, b, c] = agents3();
        let (mut original, _) = open_line(&[a.clone(), b.clone()], start);
        original.apply(&a, Move::Accept(0), start).unwrap();
        original
            .apply(&a, Move::Nominate(c.clone()), start)
            .unwrap();
        original
            .apply(&c, Move::Accept(offer_no(&original)), start)
            .unwrap();
        original
            .apply(&c, Move::Renew, start + Duration::seconds(1))
            .unwrap();

        let json = serde_json::to_string(&original).unwrap();
        let mut restored: Thread = serde_json::from_str(&json).unwrap();
        assert_same_thread(&original, &restored);

        let later = start + Duration::seconds(2);
        let nominate = original.apply(&c, Move::Nominate(b.clone()), later);
        assert_eq!(
            nominate,
            restored.apply(&c, Move::Nominate(b.clone()), later)
        );
        assert_same_thread(&original, &restored);

        let offer = offer_no(&original);
        let accept = original.apply(&b, Move::Accept(offer), later);
        assert_eq!(accept, restored.apply(&b, Move::Accept(offer), later));
        assert_same_thread(&original, &restored);

        let refused = original.apply(&a, Move::Finish, later);
        assert_eq!(refused, restored.apply(&a, Move::Finish, later));
        assert_same_thread(&original, &restored);

        let release = original.apply(&b, Move::Release, later);
        assert_eq!(release, restored.apply(&b, Move::Release, later));
        assert_same_thread(&original, &restored);
        assert_eq!(original.status(), &Status::Escalated);
    }

    #[test]
    fn timing_json_below_the_floors_fails_to_deserialize() {
        let short_offer = serde_json::json!({ "offer_secs": 59, "lease_secs": 300 });
        assert!(serde_json::from_value::<Timing>(short_offer).is_err());
        let short_lease = serde_json::json!({ "offer_secs": 90, "lease_secs": 80 });
        assert!(serde_json::from_value::<Timing>(short_lease).is_err());

        let ok = Timing::new(Duration::seconds(90), Duration::seconds(90)).unwrap();
        let json = serde_json::to_value(ok).unwrap();
        assert_eq!(
            json,
            serde_json::json!({ "offer_secs": 90, "lease_secs": 90 })
        );
        assert_eq!(serde_json::from_value::<Timing>(json).unwrap(), ok);
    }
}
