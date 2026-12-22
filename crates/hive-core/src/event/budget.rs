//! The budget family: the person set a budget, a budget took no more work, and work was refused
//! for it (`docs/concepts/cost.md`, `docs/concepts/router.md`, constraints the rules cannot
//! override).
//!
//! A budget is a cap that the person sets on what a place may spend: a run over its whole life, a
//! project on each day, or an account on each day. A budget of a run stands in the envelope of
//! that run, and a budget of a day in none, at the installation, so the place names a project or an
//! account and never a run.
//!
//! That a budget was reached and that work was refused for it are two facts. The first is written
//! once, for a run or for a budget and its day, until the cap changes, and a needs-you item of the
//! kind `budget` names it. The second is written for each piece of work that was refused, where
//! that work stands, and names the first. Work that was refused only because its model has no price
//! names none, since a missing price reaches no budget. That a refusal names a budget on record, and
//! that a budget is reached once, span several events and are the findings of a projection. Only Hive
//! writes these kinds, and none of them has a key.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::{Depth, EventError, EventFields, EventId, Keying, Kind, Version, Who};
use crate::cost::{Count, Money};
use crate::decider::PersonDecider;
use crate::id::{ProjectId, RunId};
use crate::name::RuleName;
use crate::placement::{AccountRef, Tier};
use crate::time::Timestamp;

/// Where a budget stands. A leaf type.
///
/// Serialised with its kind: `{"kind":"run"}`, `{"kind":"project","project":"<id>"}` or
/// `{"kind":"account","account":{"kind":"listed","account":"<id>"}}`. A kind without fields is an
/// empty struct variant, so that it refuses an unknown field as the others do.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum BudgetPlace {
    /// The run of the envelope with every run started inside it, over its whole life.
    Run {},
    /// A project and every project below it, on each day. A day is a calendar day in the zone of
    /// the installation, as a day of cost is.
    Project {
        /// The project.
        project: ProjectId,
    },
    /// An API account, on each day.
    Account {
        /// The account.
        account: AccountRef,
    },
}

impl BudgetPlace {
    /// Whether the budget is one of a run, which has no day.
    pub const fn is_run(&self) -> bool {
        matches!(self, Self::Run {})
    }

    /// The rule of the place and the envelope: a budget of a run stands in that run, and a budget
    /// of a day in no run.
    fn stands_in(&self, event: &EventFields) -> Result<(), EventError> {
        if self.is_run() == event.run.is_some() {
            Ok(())
        } else {
            Err(EventError::Budget)
        }
    }
}

/// What a budget counts.
///
/// Serialised as `"money"`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum BudgetUnit {
    /// API-equivalent money at list prices, in micro-dollars, as a cost of the record is.
    Money,
}

/// `budget.set`: the person set a budget, changed its cap, or took the budget away.
///
/// It replaces the budget that its place had before. The actor is a person: neither an agent, a
/// schedule nor a rule sets a budget, since work that could raise the cap that holds it would be
/// held by none. Serialised as
/// `{"budget":{"kind":"run"},"cap":250000000,"unit":"money"}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Set {
    /// The place of the budget.
    pub budget: BudgetPlace,
    /// The most that the place may spend, over the run or on each day, or `None` where the budget
    /// is taken away.
    pub cap: Option<Money>,
    /// What the cap counts.
    pub unit: BudgetUnit,
}

impl Kind for Set {
    const NAME: &'static str = "budget.set";
    const VERSION: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = (Depth::Installation, Depth::Run);
    const WHO: Who = Who::Needed;
    const KEYING: Keying = Keying::Unkeyed;

    /// A person sets it, and a budget of a run stands in that run and any other in none.
    fn check(&self, event: &EventFields) -> Result<(), EventError> {
        let actor = event.actor.clone().ok_or(EventError::NoActor)?;
        PersonDecider::try_from(actor).map_err(|_| EventError::Actor)?;
        self.budget.stands_in(event)
    }
}

/// `budget.reached`: a budget took no more work.
///
/// What was left of the budget placed no tier that the work could take, so it is reached where its
/// place spent the whole cap, and also where less is left than the least tier costs: `spent` may be
/// below `cap`. Hive writes it once for a run, or for a budget and a day, until the cap changes, and
/// a needs-you item of the kind `budget` names it by its id. A session that runs is not stopped by
/// it: a worker in the middle of a step finishes the step. It names no actor, since nobody caused
/// it.
///
/// `spent` is the money of the requests whose cost is known. Where `unpriced` is not 0 it is the
/// least that was spent, and whoever shows it says "at least": an unknown cost is never counted as
/// nothing. Serialised as `{"budget":{"kind":"project","project":"<id>"},
/// "day":{"from":"2026-12-21T23:00:00.000Z","until":"2026-12-22T23:00:00.000Z"},
/// "cap":80000000,"unit":"money","spent":79100000,"unpriced":0}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Reached {
    /// The place of the budget.
    pub budget: BudgetPlace,
    /// The day on which it was reached, or `None` for a budget of a run, which has no day.
    pub day: Option<BudgetDay>,
    /// The cap that it had then.
    pub cap: Money,
    /// What the cap and the spend count.
    pub unit: BudgetUnit,
    /// What its place had spent then, over the run or on the day, by the requests whose cost is
    /// known.
    pub spent: Money,
    /// The requests of its place, over the run or on the day, whose cost was not known then: 0
    /// where each had a price.
    pub unpriced: Count,
}

impl Kind for Reached {
    const NAME: &'static str = "budget.reached";
    const VERSION: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = (Depth::Installation, Depth::Run);
    const WHO: Who = Who::Absent;
    const KEYING: Keying = Keying::Unkeyed;

    /// A budget of a run stands in that run and names no day, and any other stands in no run and
    /// names its day, which starts before it ends.
    fn check(&self, event: &EventFields) -> Result<(), EventError> {
        self.budget.stands_in(event)?;
        let day_fits = match &self.day {
            Some(day) => !self.budget.is_run() && day.from < day.until,
            None => self.budget.is_run(),
        };
        if day_fits {
            Ok(())
        } else {
            Err(EventError::Budget)
        }
    }
}

/// The span of a day of a budget: a calendar day in the zone of the installation, as a day of cost
/// is, so it lasts 23, 24 or 25 hours where the zone moves its clock. Serialised as
/// `{"from":"2026-12-21T23:00:00.000Z","until":"2026-12-22T23:00:00.000Z"}`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BudgetDay {
    /// Its first moment.
    pub from: Timestamp,
    /// The first moment of the day after it.
    pub until: Timestamp,
}

/// `budget.refused`: a budget refused a piece of work.
///
/// The envelope says whose work it was, as far as it is known: the run, and the agent and the
/// session that asked for a worker. The budget stands beside it with what was spent at the refusal,
/// which may be more than when it was reached. Work that waits only for money that is held for
/// other work is asked for again and is not refused, so no cure of a refusal is `wait`. It names no
/// actor. Serialised as `{"reached":"<id>","work":"worker","tier":"deep","bound":{"place":
/// {"kind":"run","run":"<id>"},"day":null,"cap":80000000,"unit":"money","spent":79100000,
/// "unpriced":0,"held":0,"pin":null,"cure":"cap"},"left_out":[]}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Refused {
    /// The budget that refused it: the id of the event `budget.reached`. It is named wherever the
    /// budget is reached, whatever the cure, and `None` where the cure is `price` and the money is
    /// not spent, since a missing price alone is no reached budget.
    pub reached: Option<EventId>,
    /// What was refused.
    pub work: BudgetWork,
    /// The tier that the rules gave the work.
    pub tier: Tier,
    /// The budget as it stood, and what would have let the work through.
    pub bound: BudgetBound,
    /// The accounts that were left out before the work was refused, in the order in which they
    /// were. Where the budget is an account's, that account is one of them.
    pub left_out: Vec<LeftOut>,
}

impl Kind for Refused {
    const NAME: &'static str = "budget.refused";
    const VERSION: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = (Depth::Installation, Depth::Turn);
    const WHO: Who = Who::Absent;
    const KEYING: Keying = Keying::Unkeyed;

    /// It names a reached budget where a higher cap would let the work through, and where only a price
    /// would, exactly if the cap is spent. Work that only waits is not refused. Each budget has a day
    /// exactly where its place has one.
    fn check(&self, _event: &EventFields) -> Result<(), EventError> {
        let named = match self.bound.cure {
            BudgetCure::Cap => self.reached.is_some(),
            BudgetCure::Price => self.reached.is_some() == self.bound.is_spent(),
            BudgetCure::Wait => false,
        };
        if !named {
            return Err(EventError::Budget);
        }
        let of_accounts = self.left_out.iter().filter_map(LeftOut::bound);
        core::iter::once(&self.bound)
            .chain(of_accounts)
            .try_for_each(BudgetBound::check)
    }
}

/// A budget as it stood when it bound a piece of work: it refused the work, lowered its tier, or
/// left an account out. A leaf type.
///
/// Serialised as `{"place":{"kind":"project","project":"<id>"},"day":{"from":"...","until":"..."},
/// "cap":80000000,"unit":"money","spent":60000000,"unpriced":0,"held":15000000,"pin":null,
/// "cure":"wait"}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BudgetBound {
    /// The place of the budget.
    pub place: BoundPlace,
    /// The day that it counted, or `None` for a budget of a run, which has no day.
    pub day: Option<BudgetDay>,
    /// The cap that it had then.
    pub cap: Money,
    /// What the cap and the spend count.
    pub unit: BudgetUnit,
    /// What its place had spent then, by the requests whose cost is known.
    pub spent: Money,
    /// The requests of its place whose cost was not known then.
    pub unpriced: Count,
    /// What it held then for work that was placed and had not spent yet.
    pub held: Money,
    /// The pin that gave the tier, where a lower tier would have fitted, or `None`. A budget never
    /// lowers a pin, so the person changes one of the two.
    pub pin: Option<BudgetPin>,
    /// What would have let the work through.
    pub cure: BudgetCure,
}

impl BudgetBound {
    /// Whether the money known to be spent is the whole cap or more.
    fn is_spent(&self) -> bool {
        self.spent >= self.cap
    }

    /// A budget has a day exactly where its place is no run, and the day starts before it ends.
    pub(crate) fn check(&self) -> Result<(), EventError> {
        let fits = match (&self.place, &self.day) {
            (BoundPlace::Run { .. }, day) => day.is_none(),
            (_, Some(day)) => day.from < day.until,
            (_, None) => false,
        };
        if fits {
            Ok(())
        } else {
            Err(EventError::Budget)
        }
    }
}

/// Where a budget stands that bound a piece of work. A leaf type.
///
/// It names its run, where a [`BudgetPlace`] does not: the budget may be the one of a run above the
/// run of the envelope. Serialised with its kind: `{"kind":"run","run":"<id>"}`,
/// `{"kind":"project","project":"<id>"}` or
/// `{"kind":"account","account":{"kind":"listed","account":"<id>"}}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum BoundPlace {
    /// A run with every run started inside it, over its whole life.
    Run {
        /// The run.
        run: RunId,
    },
    /// A project and every project below it, on a day.
    Project {
        /// The project.
        project: ProjectId,
    },
    /// An API account, on a day.
    Account {
        /// The account.
        account: AccountRef,
    },
}

/// What would have let the work through that a budget bound.
///
/// Serialised as `"cap"`, `"price"` or `"wait"`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum BudgetCure {
    /// A higher cap, or the next day of a budget of a day.
    Cap,
    /// A price: the price table has none for the model of the tier, and no cap lets that through.
    Price,
    /// Time: the budget held the money for other work, which spends it or ends.
    Wait,
}

/// An account that a placement passed over. A leaf type.
///
/// Serialised as `{"account":{"kind":"listed","account":"<id>"},"why":{"kind":"not_allowed"}}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LeftOut {
    /// The account, or `None` for the one of a session before a rotation that is not known.
    pub account: Option<AccountRef>,
    /// Why it was passed over.
    pub why: LeftOutWhy,
}

impl LeftOut {
    /// The budget that left it out, where one did.
    pub fn bound(&self) -> Option<&BudgetBound> {
        match &self.why {
            LeftOutWhy::NotAllowed {} | LeftOutWhy::UsedUp { .. } => None,
            LeftOutWhy::Budget { bound } => Some(bound),
        }
    }
}

/// Why an account was passed over.
///
/// Serialised with its kind: `{"kind":"not_allowed"}`, `{"kind":"used_up","resets":"..."}` or
/// `{"kind":"budget","bound":{...}}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum LeftOutWhy {
    /// A list or a seal of the project, or of one above it, does not let the account through, or
    /// nobody knows whether it does, since the account is not known.
    NotAllowed {},
    /// It had no headroom left.
    UsedUp {
        /// When its window resets, or `None` where no source has said so.
        resets: Option<Timestamp>,
    },
    /// A budget did not take the work on it.
    Budget {
        /// The budget as it stood.
        bound: BudgetBound,
    },
}

/// The work that a budget refuses.
///
/// Serialised as `"launch"` or `"worker"`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum BudgetWork {
    /// A session that Hive was to launch.
    Launch,
    /// A worker that a session was to start inside itself.
    Worker,
}

/// The pin that a budget did not lower: a rule of a router's file, by its name in the project whose
/// file declares it. Serialised as `{"rule":"net-and-media","project":"<id>"}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BudgetPin {
    /// The rule.
    pub rule: RuleName,
    /// The project whose router's file declares it, or `None` for a rule of the installation's own.
    /// It scopes the rule's name.
    pub project: Option<ProjectId>,
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;
    use crate::event::tests::{EVENT, OTHER, PERSON, read, round_trip, text};
    use crate::strategy::{
        assert_covers, bound_place, budget_place, kinds_without_fields, left_out_why,
    };

    const RUN: &str = r#"{"kind":"run"}"#;
    const PROJECT: &str = r#"{"kind":"project","project":"019af463-8f9b-7001-8203-040506070809"}"#;
    const ACCOUNT: &str = r#"{"kind":"account","account":{"kind":"listed","account":"019af463-8f9b-7002-8203-040506070809"}}"#;
    const DAY: &str = r#"{"from":"2026-12-21T23:00:00.000Z","until":"2026-12-22T23:00:00.000Z"}"#;

    fn set(budget: &str, cap: &str) -> String {
        format!(r#"{{"budget":{budget},"cap":{cap},"unit":"money"}}"#)
    }

    fn reached(budget: &str, day: &str) -> String {
        format!(
            r#"{{"budget":{budget},"day":{day},"cap":250000000,"unit":"money","spent":229000000,"unpriced":0}}"#
        )
    }

    #[test]
    fn the_places_of_a_budget_are_a_closed_list() {
        assert_eq!(
            kinds_without_fields::<BudgetPlace>(),
            BTreeSet::from(["run"])
        );
        assert_covers(budget_place());
        assert_eq!(kinds_without_fields::<BoundPlace>(), BTreeSet::new());
        assert_covers(bound_place());
        assert_covers(left_out_why());
    }

    #[test]
    fn a_budget_of_a_run_is_set_in_its_run_and_any_other_in_none() {
        for (budget, depth, other) in [
            (RUN, Depth::Run, Depth::Installation),
            (PROJECT, Depth::Installation, Depth::Run),
            (ACCOUNT, Depth::Installation, Depth::Run),
        ] {
            for cap in ["250000000", "0", "null"] {
                round_trip(&text(EVENT, "budget.set", &set(budget, cap), PERSON, depth));
            }
            let elsewhere = read(&text(EVENT, "budget.set", &set(budget, "1"), PERSON, other));
            assert_eq!(elsewhere.unwrap_err(), EventError::Budget, "{budget}");
        }
    }

    #[test]
    fn a_person_alone_sets_a_budget() {
        let data = set(PROJECT, "80000000");
        let nobody = read(&text(
            EVENT,
            "budget.set",
            &data,
            "null",
            Depth::Installation,
        ));
        assert_eq!(nobody.unwrap_err(), EventError::NoActor);
        for actor in [
            r#"{"kind":"agent","agent":"019af463-8f9b-7003-8203-040506070809"}"#,
            r#"{"kind":"schedule","schedule":"nightly","project":null}"#,
            r#"{"kind":"rule","rule":"until-green","project":null}"#,
        ] {
            let refused = read(&text(
                EVENT,
                "budget.set",
                &data,
                actor,
                Depth::Installation,
            ));
            assert_eq!(refused.unwrap_err(), EventError::Actor, "{actor}");
        }
    }

    #[test]
    fn a_reached_budget_names_its_day_exactly_where_it_has_one() {
        let run = |day: &str| {
            let data = reached(RUN, day);
            text(EVENT, "budget.reached", &data, "null", Depth::Run)
        };
        let per_day = |budget: &str, day: &str| {
            let data = reached(budget, day);
            text(EVENT, "budget.reached", &data, "null", Depth::Installation)
        };
        round_trip(&run("null"));
        round_trip(&per_day(PROJECT, DAY));
        round_trip(&per_day(ACCOUNT, DAY));
        assert_eq!(read(&run(DAY)).unwrap_err(), EventError::Budget);
        for budget in [PROJECT, ACCOUNT] {
            let dayless = read(&per_day(budget, "null"));
            assert_eq!(dayless.unwrap_err(), EventError::Budget, "{budget}");
        }
        for (from, until) in [
            ("2026-12-22T23:00:00.000Z", "2026-12-21T23:00:00.000Z"),
            ("2026-12-21T23:00:00.000Z", "2026-12-21T23:00:00.000Z"),
        ] {
            let day = format!(r#"{{"from":"{from}","until":"{until}"}}"#);
            let turned = read(&per_day(PROJECT, &day));
            assert_eq!(
                turned.unwrap_err(),
                EventError::Budget,
                "a day from {from} until {until}"
            );
        }
        let in_a_run = text(
            EVENT,
            "budget.reached",
            &reached(PROJECT, DAY),
            "null",
            Depth::Run,
        );
        assert_eq!(read(&in_a_run).unwrap_err(), EventError::Budget);
        let by_person = text(
            EVENT,
            "budget.reached",
            &reached(RUN, "null"),
            PERSON,
            Depth::Run,
        );
        assert_eq!(read(&by_person).unwrap_err(), EventError::Actor);
    }

    #[test]
    fn a_reached_budget_always_says_how_many_requests_have_no_known_cost() {
        let whole = reached(RUN, "null");
        let at_least = whole.replace(r#""unpriced":0"#, r#""unpriced":4000"#);
        assert_ne!(at_least, whole);
        round_trip(&text(
            EVENT,
            "budget.reached",
            &at_least,
            "null",
            Depth::Run,
        ));
        let unsaid = whole.replace(r#","unpriced":0"#, "");
        assert_ne!(unsaid, whole);
        read(&text(EVENT, "budget.reached", &unsaid, "null", Depth::Run))
            .expect_err("a sum that does not say whether it is whole");
    }

    const OF_RUN: &str = r#"{"kind":"run","run":"019af463-8f9b-7001-8203-040506070809"}"#;

    /// A budget as it stood, by its place, its day, its pin and its cure.
    fn bound(place: &str, day: &str, pin: &str, cure: &str) -> String {
        format!(
            r#"{{"place":{place},"day":{day},"cap":80000000,"unit":"money","spent":79100000,"unpriced":0,"held":500000,"pin":{pin},"cure":"{cure}"}}"#
        )
    }

    fn refused(reached: &str, work: &str, bound: &str, left_out: &str) -> String {
        format!(
            r#"{{"reached":{reached},"work":"{work}","tier":"deep","bound":{bound},"left_out":[{left_out}]}}"#
        )
    }

    fn refusal(data: &str, actor: &str, depth: Depth) -> String {
        text(EVENT, "budget.refused", data, actor, depth)
    }

    #[test]
    fn refused_work_names_the_reached_budget_and_the_pin_that_held_its_tier() {
        let reached = format!(r#""{OTHER}""#);
        for depth in [
            Depth::Installation,
            Depth::Run,
            Depth::Agent,
            Depth::Session,
            Depth::Turn,
        ] {
            for work in ["launch", "worker"] {
                for pin in [
                    "null",
                    r#"{"rule":"net-and-media","project":null}"#,
                    r#"{"rule":"net-and-media","project":"019af463-8f9b-7001-8203-040506070809"}"#,
                ] {
                    let bound = bound(OF_RUN, "null", pin, "cap");
                    round_trip(&refusal(
                        &refused(&reached, work, &bound, ""),
                        "null",
                        depth,
                    ));
                }
            }
        }
        let bound = bound(OF_RUN, "null", "null", "cap");
        let unknown = refused(&reached, "turn", &bound, "");
        assert!(read(&refusal(&unknown, "null", Depth::Run)).is_err());
        let launch = refused(&reached, "launch", &bound, "");
        let by_person = read(&refusal(&launch, PERSON, Depth::Run));
        assert_eq!(by_person.unwrap_err(), EventError::Actor);
    }

    #[test]
    fn refused_work_names_a_reached_budget_exactly_where_one_is_reached() {
        let reached = format!(r#""{OTHER}""#);
        // The cap is 80 dollars.
        for (named, cure, spent, reads) in [
            (reached.as_str(), "cap", 79_100_000, true),
            (reached.as_str(), "cap", 80_000_000, true),
            ("null", "cap", 79_100_000, false),
            ("null", "cap", 80_000_000, false),
            // A missing price reaches no budget, and hides none that is reached.
            ("null", "price", 79_999_999, true),
            (reached.as_str(), "price", 79_999_999, false),
            (reached.as_str(), "price", 80_000_000, true),
            (reached.as_str(), "price", 80_000_001, true),
            ("null", "price", 80_000_000, false),
            // Work that waits is asked for again and is not refused.
            (reached.as_str(), "wait", 79_100_000, false),
            ("null", "wait", 79_100_000, false),
            (reached.as_str(), "wait", 80_000_000, false),
        ] {
            let bound = bound(OF_RUN, "null", "null", cure)
                .replace(r#""spent":79100000"#, &format!(r#""spent":{spent}"#));
            let event = refusal(&refused(named, "worker", &bound, ""), "null", Depth::Run);
            if reads {
                round_trip(&event);
            } else {
                assert_eq!(
                    read(&event).unwrap_err(),
                    EventError::Budget,
                    "{named} {cure} {spent}"
                );
            }
        }
    }

    #[test]
    fn a_budget_that_bound_work_has_a_day_exactly_where_its_place_has_one() {
        let turned = r#"{"from":"2026-12-22T23:00:00.000Z","until":"2026-12-21T23:00:00.000Z"}"#;
        let reached = format!(r#""{OTHER}""#);
        let left_out = |bound: &str| {
            format!(
                r#"{{"account":{{"kind":"listed","account":"019af463-8f9b-7002-8203-040506070809"}},"why":{{"kind":"budget","bound":{bound}}}}}"#
            )
        };
        let whole = bound(OF_RUN, "null", "null", "cap");
        for (place, day, reads) in [
            (OF_RUN, "null", true),
            (OF_RUN, DAY, false),
            (PROJECT, DAY, true),
            (PROJECT, "null", false),
            (PROJECT, turned, false),
            (ACCOUNT, DAY, true),
            (ACCOUNT, "null", false),
        ] {
            let one = bound(place, day, "null", "cap");
            // It holds for the budget that refused the work, and for that of an account left out.
            for data in [
                refused(&reached, "launch", &one, ""),
                refused(&reached, "launch", &whole, &left_out(&one)),
            ] {
                let event = refusal(&data, "null", Depth::Run);
                if reads {
                    round_trip(&event);
                } else {
                    assert_eq!(read(&event).unwrap_err(), EventError::Budget, "{data}");
                }
            }
        }
    }

    #[test]
    fn the_accounts_left_out_are_said_each_with_why() {
        let reached = format!(r#""{OTHER}""#);
        let of_run = bound(OF_RUN, "null", "null", "cap");
        let of_account = bound(ACCOUNT, DAY, "null", "price");
        let left_out = [
            r#"{"account":null,"why":{"kind":"not_allowed"}}"#.to_owned(),
            r#"{"account":{"kind":"fingerprint","fingerprint":"3f9a0c12b7e4d561"},"why":{"kind":"not_allowed"}}"#.to_owned(),
            r#"{"account":{"kind":"listed","account":"019af463-8f9b-7003-8203-040506070809"},"why":{"kind":"used_up","resets":"2026-12-22T14:00:00.000Z"}}"#.to_owned(),
            r#"{"account":{"kind":"listed","account":"019af463-8f9b-7004-8203-040506070809"},"why":{"kind":"used_up","resets":null}}"#.to_owned(),
            format!(
                r#"{{"account":{{"kind":"listed","account":"019af463-8f9b-7002-8203-040506070809"}},"why":{{"kind":"budget","bound":{of_account}}}}}"#
            ),
        ]
        .join(",");
        let data = refused(&reached, "launch", &of_run, &left_out);
        round_trip(&refusal(&data, "null", Depth::Run));
        // Whether any was left out is always said.
        let unsaid = data.replace(&format!(r#","left_out":[{left_out}]"#), "");
        assert_ne!(unsaid, data);
        read(&refusal(&unsaid, "null", Depth::Run))
            .expect_err("the accounts left out are not said");
    }

    #[test]
    fn a_unit_other_than_money_is_not_read_yet() {
        let data = set(RUN, "1").replace("money", "limit_share");
        assert!(read(&text(EVENT, "budget.set", &data, PERSON, Depth::Run)).is_err());
    }
}
