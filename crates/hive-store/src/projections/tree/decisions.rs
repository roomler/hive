//! Every placement that Hive decided for a session, whatever its level: what the list of the
//! placements gives (`placements.list`).
//!
//! The tree takes a decision at the level `enforce` alone, which sets the placement that a session
//! runs with (the module doc of the tree, The placement of a session), and that only where it is
//! for the agent of the session and not for a worker hosted in it. A decision at the level `shadow`
//! or
//! `advise` sets nothing, and it is a decision that the person reads all the same. So this
//! projection keeps each `placement.decided` that names a session, as the event says it: its time,
//! the session, the agent and the run of its envelope, and the decision, the choice with its reason
//! and its level, as its data holds it. A text of the kind that this build cannot read, or that
//! names no session, decides nothing that it can give.
//!
//! It keeps each decision by the id of its event, so it depends on the set of events and never on
//! the order in which they came. An event that comes again takes the place of the earlier text of
//! its id: a decision in place of a decision, and a text that is no decision that this build reads
//! takes the decision out.

use std::collections::{BTreeMap, BTreeSet};

use hive_core::event::placement::Decided;
use hive_core::event::{Data, Kind, ReadEvent, placement};
use hive_core::id::{AgentId, RunId, SessionId};
use hive_core::time::Timestamp;
use uuid::Uuid;

use crate::contract::{Projection, Reads, Stored};

/// The one kind that the projection reads.
const KINDS: &[&str] = &[placement::Decided::NAME];

/// One `placement.decided`, as its event says it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Decision {
    /// The id of the event.
    pub id: Uuid,
    /// When Hive decided.
    pub at: Timestamp,
    /// The session the decision is for.
    pub session: SessionId,
    /// The agent of the envelope.
    pub agent: Option<AgentId>,
    /// The run of the envelope.
    pub run: Option<RunId>,
    /// The choice, with its reason, and its level.
    pub decided: Decided,
}

/// The projection of every decision of a placement.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Decisions {
    /// Each decision, by the id of its event.
    by_id: BTreeMap<Uuid, Decision>,
}

impl Decisions {
    /// Every decision, newest first: by its time, and then by the id of its event, both
    /// descending.
    pub fn newest_first(&self) -> Vec<&Decision> {
        let mut decisions: Vec<&Decision> = self.by_id.values().collect();
        decisions.sort_by_key(|decision| core::cmp::Reverse((decision.at, decision.id)));
        decisions
    }

    /// The decision of an event, where the event is one.
    pub fn get(&self, id: Uuid) -> Option<&Decision> {
        self.by_id.get(&id)
    }

    /// How many decisions it holds.
    pub fn held(&self) -> usize {
        self.by_id.len()
    }

    /// Forgets every decision for a session of a group that folds (`super::fold`).
    pub(super) fn forget_sessions(&mut self, sessions: &BTreeSet<SessionId>) {
        self.by_id
            .retain(|_, decision| !sessions.contains(&decision.session));
    }

    /// Takes the event of a stored text, where it is a decision that names a session.
    fn take(&mut self, stored: &Stored) {
        let ReadEvent::Read(event) = &stored.event else {
            return;
        };
        let (Data::PlacementDecided(decided), Some(session)) = (&event.data, event.session) else {
            return;
        };
        let id = stored.event.id();
        self.by_id.insert(
            id,
            Decision {
                id,
                at: event.at,
                session,
                agent: event.agent,
                run: event.run,
                decided: decided.clone(),
            },
        );
    }
}

impl Projection for Decisions {
    fn name(&self) -> &'static str {
        "decisions"
    }

    fn version(&self) -> u32 {
        1
    }

    fn reads(&self) -> Reads {
        Reads::Kinds(KINDS)
    }

    fn apply(&mut self, stored: &Stored) {
        self.take(stored);
    }

    /// The text that comes again stands for its id, whatever its kind: the earlier decision goes,
    /// and the new text is taken where it is a decision.
    fn replace(&mut self, stored: &Stored) -> bool {
        self.by_id.remove(&stored.event.id());
        self.take(stored);
        true
    }

    fn reset(&mut self) {
        self.by_id.clear();
    }
}

#[cfg(test)]
mod tests {
    use hive_core::clock::Draw;
    use hive_core::event::placement::{Chosen, Level};
    use hive_core::event::{Event, EventFields, EventId, Source};
    use hive_core::id::{NodeId, RANDOM_BYTES, WorkspaceId};
    use hive_core::placement::{DialSetting, Reason, Tier, TierSource};
    use hive_core::time::Duration;

    use super::*;
    use crate::contract::suite::check_order_of_arrival;
    use crate::contract::{MemoryStore, Store, StoreId, Writer, rebuild};

    /// Where the decisions are kept.
    const KEPT: &str = "Decisions in crates/hive-store/src/projections/tree/decisions.rs";

    fn time(second: u64) -> Timestamp {
        let start = Timestamp::from_unix_millis(1_893_484_800_000).expect("a time");
        let since = Duration::from_millis(second * 1000).expect("a duration");
        start.checked_add(since).expect("a time")
    }

    fn random(of: u8, number: u8) -> [u8; RANDOM_BYTES] {
        let mut random = [0; RANDOM_BYTES];
        random[0] = of;
        random[1] = number;
        random
    }

    fn store() -> MemoryStore {
        MemoryStore::new(StoreId::new(Draw::given(time(0), [7; RANDOM_BYTES])))
    }

    fn session_id(number: u8) -> SessionId {
        SessionId::new(time(0), random(3, number))
    }

    /// The id of the event of decision `number`.
    fn event_id(number: u8) -> EventId {
        EventId::new(time(0), random(7, number))
    }

    /// A choice of the tier `tier` on a model of the tests.
    fn chosen(tier: Tier) -> Chosen {
        Chosen {
            harness: "claude-code".parse().expect("a name"),
            node: NodeId::new(time(0), random(5, 1)),
            workspace: WorkspaceId::new(time(0), random(8, 1)),
            tier,
            model: DialSetting::from_reported("model-of-the-tests").expect("a model"),
            effort: None,
            account: None,
            reason: Reason {
                harness: None,
                tier: TierSource::Rule {
                    rule: "reviewers".parse().expect("a name"),
                    project: None,
                },
                downgraded_from: None,
                account: None,
                node: None,
                workspace: None,
            },
        }
    }

    /// The text of the decision of the event `number` at `second`, for the session `session`, at
    /// the level `level`.
    fn decided(number: u8, second: u64, session: u8, level: Level, tier: Tier) -> String {
        let event = Event::new(EventFields {
            id: event_id(number),
            at: time(second),
            node: NodeId::new(time(0), random(5, 1)),
            source: Source::Hive,
            run: Some(RunId::new(time(0), random(1, session))),
            agent: Some(AgentId::new(time(0), random(2, session))),
            session: Some(session_id(session)),
            turn: None,
            actor: None,
            data: Data::PlacementDecided(Decided {
                placement: chosen(tier),
                level,
            }),
        })
        .expect("the decision keeps the rules of its kind");
        serde_json::to_string(&event).expect("an event is written as JSON")
    }

    /// The decisions of a store that holds `texts`, each given alone.
    fn decisions_of(texts: &[String]) -> Decisions {
        let mut store = store();
        for text in texts {
            store
                .append(vec![text.clone()])
                .expect("the store takes the text");
        }
        let mut decisions = Decisions::default();
        rebuild(&mut decisions, &store.reader()).expect("the store reads");
        decisions
    }

    /// The events and the levels of the decisions, newest first.
    fn listed(decisions: &Decisions) -> Vec<(EventId, Level)> {
        decisions
            .newest_first()
            .iter()
            .map(|decision| {
                let id = EventId::try_from(decision.id.to_string()).expect("the id of an event");
                (id, decision.decided.level)
            })
            .collect()
    }

    /// A decision is kept at every level, `shadow` and `advise` as `enforce`, each with its session,
    /// its agent, its run and its choice as the event says them, newest first, whatever the order in
    /// which the events came.
    #[test]
    fn every_decision_is_kept_whatever_its_level() {
        let texts = [
            decided(1, 10, 1, Level::Shadow, Tier::Standard),
            decided(2, 30, 2, Level::Enforce, Tier::Deep),
            decided(3, 20, 1, Level::Advise, Tier::Fast),
            decided(4, 30, 3, Level::Shadow, Tier::Deep),
        ];
        check_order_of_arrival(store, Decisions::default, Decisions::clone, &texts);
        let decisions = decisions_of(&texts);
        assert_eq!(
            listed(&decisions),
            [
                (event_id(4), Level::Shadow),
                (event_id(2), Level::Enforce),
                (event_id(3), Level::Advise),
                (event_id(1), Level::Shadow),
            ],
            "every level, newest first, the later id first at one time: {KEPT}"
        );
        let id = Uuid::parse_str(&event_id(3).to_string()).expect("a uuid");
        let advised = decisions.get(id).expect("the decision of the event 3");
        assert_eq!(
            (advised.at, advised.session, advised.agent, advised.run),
            (
                time(20),
                session_id(1),
                Some(AgentId::new(time(0), random(2, 1))),
                Some(RunId::new(time(0), random(1, 1))),
            ),
            "the envelope of the decision: {KEPT}"
        );
        assert_eq!(
            advised.decided,
            Decided {
                placement: chosen(Tier::Fast),
                level: Level::Advise,
            },
            "the decision as its data says it: {KEPT}"
        );
    }

    /// The text that an id holds is its decision: of two decisions of one id, the one that comes
    /// first by the rule of the store, the earlier, and a text of another kind that comes first
    /// takes the decision out, whatever the order in which they came.
    #[test]
    fn the_text_that_an_id_holds_is_its_decision() {
        let earlier = decided(1, 10, 1, Level::Shadow, Tier::Standard);
        let later = decided(1, 20, 1, Level::Enforce, Tier::Deep);
        for texts in [
            [earlier.clone(), later.clone()],
            [later.clone(), earlier.clone()],
        ] {
            check_order_of_arrival(store, Decisions::default, Decisions::clone, &texts);
            assert_eq!(
                listed(&decisions_of(&texts)),
                [(event_id(1), Level::Shadow)],
                "the earlier text of the id holds it: {KEPT}"
            );
        }
        // A later version of its kind comes first, so a text of a kind that no build knows, in
        // version 2, holds the id over the decision, which this build then cannot give.
        let unknown = format!(
            r#"{{"id":"{}","at":"2030-01-01T08:00:10.000Z","node":"{}","source":"hive","run":null,"agent":null,"session":null,"turn":null,"actor":null,"kind":"later.mark","version":2,"data":{{}}}}"#,
            event_id(1),
            NodeId::new(time(0), random(5, 1)),
        );
        for texts in [
            [earlier.clone(), unknown.clone()],
            [unknown.clone(), earlier.clone()],
        ] {
            check_order_of_arrival(store, Decisions::default, Decisions::clone, &texts);
            assert_eq!(
                listed(&decisions_of(&texts)),
                [],
                "a text of another kind takes the decision out: {KEPT}"
            );
        }
    }
}
