//! What the log says of the confirmations of the standing rules: the last one, and which of its
//! rules lapsed since. A part of the projection of the inbox ([`super::super::record`]), whose state
//! depends only on the set of events that it took.

use std::collections::BTreeMap;

use hive_core::body::BodyRef;
use hive_core::event::needs::{RulesConfirmed, RulesLapsed};
use hive_core::event::{Data, Event, EventId, Kind, KindName, ReadEvent, Unread};
use hive_core::id::NodeId;
use hive_core::name::RuleName;
use hive_core::needs::LapseCause;
use hive_core::time::Timestamp;
use uuid::Uuid;

use super::super::record::Key;

/// A confirmation of the standing rules by a person.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Confirmation {
    /// The event that records it.
    pub event: EventId,
    /// When it was given.
    pub at: Timestamp,
    /// The body that spells the rules, by its hash.
    pub rules: BodyRef,
    /// The rules that lapsed since, each with the cause for which it lapsed first.
    pub lapsed: BTreeMap<RuleName, LapseCause>,
}

/// From when on a new confirmation counts on a node.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Counts {
    /// At any time: the log holds nothing that it would come after.
    Always,
    /// Where its time is later than this one.
    After(Timestamp),
    /// At no time. The log holds an event of one of the two kinds that this build does not read and that
    /// does not say when it happened, so it may be later than every confirmation. Only a build of Hive
    /// that reads the event helps: the person updates Hive, and no confirmation of theirs is lost.
    Never,
}

/// The confirmations and the lapses that the log holds.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Confirmations {
    given: BTreeMap<NodeId, BTreeMap<Key, BodyRef>>,
    lapses: BTreeMap<EventId, BTreeMap<Key, RulesLapsed>>,
    /// The node and the time of each event of the two kinds that this build does not read, by its id,
    /// each where the event has one.
    unread: BTreeMap<Uuid, (Option<NodeId>, Option<Timestamp>)>,
}

impl Confirmations {
    /// Whether events of `kind` are what it takes: a confirmation or a lapse.
    pub fn are_of(kind: &KindName) -> bool {
        [RulesConfirmed::NAME, RulesLapsed::NAME].contains(&kind.as_str())
    }

    /// Takes in an event of the two kinds that comes again, in place of what it holds of its id. Each
    /// leans on no other event, so it does not matter where the earlier text stood or what it said: the
    /// event counts at the time and on the node that it names now, and where this build does not read it any
    /// more, it holds back every confirmation before it, as one that came so at first.
    pub fn take_again(&mut self, event: &ReadEvent) {
        let id = event.id();
        let is_another = |(_, held): &Key| Uuid::from_bytes(*held.as_bytes()) != id;
        for given in self.given.values_mut() {
            given.retain(|key, _| is_another(key));
        }
        self.given.retain(|_, given| !given.is_empty());
        for lapses in self.lapses.values_mut() {
            lapses.retain(|key, _| is_another(key));
        }
        self.lapses.retain(|_, lapses| !lapses.is_empty());
        self.unread.remove(&id);
        match event {
            ReadEvent::Read(event) => self.take(event),
            ReadEvent::Unread(unread) => self.take_unread(unread),
        }
    }

    /// Takes in an event of the two kinds. An event of these that another source than Hive says is
    /// none that reads.
    pub fn take(&mut self, event: &Event) {
        let key = (event.at, event.id);
        match &event.data {
            Data::NeedsYouRulesConfirmed(confirmed) => {
                let of = self.given.entry(event.node).or_default();
                of.insert(key, confirmed.rules.clone());
            }
            Data::NeedsYouRulesLapsed(lapsed) => {
                let of = self.lapses.entry(lapsed.confirmation).or_default();
                of.insert(key, lapsed.clone());
            }
            _ => {}
        }
    }

    /// Takes in an event that this build does not read.
    pub fn take_unread(&mut self, unread: &Unread) {
        if unread.kind().is_some_and(Self::are_of) {
            self.unread
                .insert(unread.id(), (unread.node(), unread.at()));
        }
    }

    /// The last confirmation on `node`, or `None` where the person gave none there: what they
    /// confirmed on another node says nothing of the files of this one. Also `None` where an event
    /// that this build does not read, as one of a later build, may say that it stands no longer:
    /// then no rule answers until the person confirms them again, or never by this build where that
    /// event does not say its time ([`Confirmations::counts`]). The log keeps no order of arrival by
    /// which such a one could count as earlier: another build that reads the same events in another
    /// order has to say the same.
    pub fn last(&self, node: NodeId) -> Option<Confirmation> {
        let (&(at, event), rules) = self.given.get(&node)?.last_key_value()?;
        let after = |unread: Option<Timestamp>| unread.is_none_or(|unread| unread >= at);
        if self.unread_on(node).any(after) {
            return None;
        }
        let mut lapsed = BTreeMap::new();
        for lapse in self
            .lapses
            .get(&event)
            .into_iter()
            .flat_map(BTreeMap::values)
        {
            for rule in &lapse.rules {
                let cause = || lapse.because.clone();
                lapsed.entry(rule.clone()).or_insert_with(cause);
            }
        }
        Some(Confirmation {
            event,
            at,
            rules: rules.clone(),
            lapsed,
        })
    }

    /// From when on a new confirmation on `node` is the last one there and counts: later than the last
    /// one, and than each event that this build does not read.
    pub fn counts(&self, node: NodeId) -> Counts {
        let given = self.given.get(&node).and_then(BTreeMap::last_key_value);
        let given = given.map(|(&(at, _), _)| Some(at));
        let mut latest = None;
        for at in self.unread_on(node).chain(given) {
            let Some(at) = at else {
                return Counts::Never;
            };
            latest = latest.max(Some(at));
        }
        latest.map_or(Counts::Always, Counts::After)
    }

    /// The times of the events that this build does not read and that may be of `node`.
    fn unread_on(&self, node: NodeId) -> impl Iterator<Item = Option<Timestamp>> {
        let of_it = move |of: &Option<NodeId>| of.is_none_or(|of| of == node);
        let unread = self.unread.values().filter(move |(of, _)| of_it(of));
        unread.map(|(_, at)| *at)
    }
}
