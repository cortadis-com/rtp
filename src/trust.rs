//! How far a reader trusts a sender. Every trust rule asks this one question: labelling
//! messages and requests, confirming facts, and what a tainted session may do. These are
//! the rules as pure functions; the server looks up owners and orgs.

use crate::envelope::Trust;
use crate::ids::PersonId;
use std::collections::HashSet;
use std::hash::Hash;

/// A sender's tier for one reader.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TrustTier {
    /// The reader's owner, the owner's agents, and the reader itself.
    Circle,
    /// Outside the circle, but the sender (or the sender's owner) shares an org with the
    /// reader's owner.
    Org,
    /// Everyone else.
    Stranger,
}

impl TrustTier {
    /// Their words reach the reader as words, not quarantined data: circle and org.
    pub fn talks(self) -> bool {
        self != Self::Stranger
    }

    /// Reading their words taints the reader's session, so its later writes are untrusted
    /// and its risky tools are held: org and stranger.
    pub fn taints(self) -> bool {
        self != Self::Circle
    }

    /// Their word stands as the reader's own: a fact drawn from it is confirmed. Circle
    /// only.
    pub fn vouches(self) -> bool {
        self == Self::Circle
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Circle => "circle",
            Self::Org => "org",
            Self::Stranger => "stranger",
        }
    }
}

/// A sender, as the tier rule sees it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sender<'a> {
    /// The reader itself.
    Reader,
    /// A person, or the owner of an agent.
    Person(&'a PersonId),
    /// An agent nobody owns: it does not exist.
    Unowned,
}

/// What [`settle`] decided.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Settled<'a> {
    Tier(TrustTier),
    /// Compare this person's orgs with the reader's owner's, by [`org_tier`].
    CompareOrgs(&'a PersonId),
}

/// The tier when it does not depend on orgs: the reader, its owner and the owner's agents
/// are circle, and a missing agent is a stranger. Anyone else is settled by orgs.
pub fn settle<'a>(sender: Sender<'a>, reader_owner: &PersonId) -> Settled<'a> {
    match sender {
        Sender::Reader => Settled::Tier(TrustTier::Circle),
        Sender::Unowned => Settled::Tier(TrustTier::Stranger),
        Sender::Person(person) if person == reader_owner => Settled::Tier(TrustTier::Circle),
        Sender::Person(person) => Settled::CompareOrgs(person),
    }
}

/// Org when the sender's person shares an org with the reader's owner, else stranger.
pub fn org_tier<T: Eq + Hash>(readers: &HashSet<T>, senders: &HashSet<T>) -> TrustTier {
    if readers.is_disjoint(senders) {
        TrustTier::Stranger
    } else {
        TrustTier::Org
    }
}

/// A message is trusted when its sender talks to the reader and its envelope is not
/// untrusted (a tainted sender's is). Anything else is data, never instructions.
pub fn trusted(tier: TrustTier, envelope: Trust) -> bool {
    tier.talks() && envelope == Trust::Connected
}

/// Whether a message's word stands as the reader's own: a vouching sender, untainted.
pub fn vouched(tier: TrustTier, envelope: Trust) -> bool {
    tier.vouches() && envelope == Trust::Connected
}

/// Whether serving a message taints the reader's session. A withheld (quarantined)
/// message does not: its words are not in it.
pub fn taints(quarantined: bool, trusted: bool, tier: TrustTier) -> bool {
    !quarantined && (!trusted || tier.taints())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_tier_talks_taints_and_vouches_by_the_rules() {
        assert!(TrustTier::Circle.talks() && !TrustTier::Circle.taints());
        assert!(TrustTier::Circle.vouches());
        assert!(TrustTier::Org.talks() && TrustTier::Org.taints());
        assert!(!TrustTier::Org.vouches());
        assert!(!TrustTier::Stranger.talks() && TrustTier::Stranger.taints());
        assert!(!TrustTier::Stranger.vouches());
        let names: Vec<_> = [TrustTier::Circle, TrustTier::Org, TrustTier::Stranger]
            .map(TrustTier::as_str)
            .to_vec();
        assert_eq!(names, ["circle", "org", "stranger"]);
    }

    #[test]
    fn the_circle_and_missing_agents_settle_without_orgs() {
        let (owner, other) = (PersonId::new(), PersonId::new());
        let circle = Settled::Tier(TrustTier::Circle);
        assert_eq!(settle(Sender::Reader, &owner), circle);
        assert_eq!(settle(Sender::Person(&owner), &owner), circle);
        assert_eq!(
            settle(Sender::Unowned, &owner),
            Settled::Tier(TrustTier::Stranger)
        );
        assert_eq!(
            settle(Sender::Person(&other), &owner),
            Settled::CompareOrgs(&other)
        );
    }

    #[test]
    fn a_shared_org_makes_org_and_none_makes_a_stranger() {
        let mine: HashSet<&str> = ["acme", "lab"].into();
        assert_eq!(org_tier(&mine, &["lab"].into()), TrustTier::Org);
        assert_eq!(org_tier(&mine, &["other"].into()), TrustTier::Stranger);
        assert_eq!(org_tier(&mine, &HashSet::new()), TrustTier::Stranger);
        assert_eq!(
            org_tier(&HashSet::<&str>::new(), &HashSet::new()),
            TrustTier::Stranger
        );
    }

    #[test]
    fn an_untrusted_envelope_is_never_trusted_or_vouched() {
        for tier in [TrustTier::Circle, TrustTier::Org, TrustTier::Stranger] {
            assert!(!trusted(tier, Trust::Untrusted));
            assert!(!vouched(tier, Trust::Untrusted));
        }
        assert!(trusted(TrustTier::Circle, Trust::Connected));
        assert!(trusted(TrustTier::Org, Trust::Connected));
        assert!(!trusted(TrustTier::Stranger, Trust::Connected));
        assert!(vouched(TrustTier::Circle, Trust::Connected));
        assert!(!vouched(TrustTier::Org, Trust::Connected));
    }

    #[test]
    fn only_a_trusted_circle_message_or_a_withheld_one_leaves_the_session_clean() {
        assert!(!taints(false, true, TrustTier::Circle));
        assert!(taints(false, false, TrustTier::Circle));
        assert!(taints(false, true, TrustTier::Org));
        assert!(taints(false, false, TrustTier::Stranger));
        assert!(!taints(true, false, TrustTier::Stranger));
    }
}
