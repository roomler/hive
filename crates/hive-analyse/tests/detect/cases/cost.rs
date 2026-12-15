//! The cases of the detectors of cost (`detectors/cost.rs`), the norms among them.
//!
//! `shadow-tier` has no row. What a session would have cost at the tier of its shadow decision
//! comes through the seam to the router, which no log fills, so the detector fires on no log; its
//! test gives the seam a double. The near miss of the module is the case `cost-near-miss`.

use std::collections::BTreeMap;

use hive_analyse::detectors::cost::{CostAboveNorm, ShadowTier, Spent};
use hive_analyse::detectors::facts::{Predicted, Shadow};
use hive_analyse::detectors::index::Index;
use hive_analyse::detectors::{Detector, Facts, all};
use hive_analyse::findings::{Found, Measure};
use hive_analyse::norms::{Measured, Norms};
use hive_core::cost::Money;
use hive_core::event::placement::Level;
use hive_core::id::{AgentId, SessionId};
use hive_core::spine::Run;
use hive_store::projections::cost::Cost;
use hive_store::projections::cost::amounts::Amounts;
use hive_store::projections::cost::measures::coordinator_share;
use hive_store::projections::cost::spine::Spine;
use hive_store::projections::tree::decisions::Decisions;
use hive_testkit::golden::samples::Sample;

use super::Cases;
use crate::world::{Folded, Log, every_log, facts, folded_log};

/// One row for each detector of the module.
pub const CASES: &[Cases] = &[
    Cases {
        detector: "coordinator-share",
        fires: [Log::Sample(Sample::Ep7), Log::Case("cost-heavy")],
        silent: Log::Case("cost-near-miss"),
    },
    Cases {
        detector: "opening-block",
        fires: [Log::Sample(Sample::Ep7), Log::Case("cost-heavy")],
        silent: Log::Case("cost-near-miss"),
    },
    Cases {
        detector: "cost-above-norm",
        fires: [Log::Case("cost-norm-a"), Log::Case("cost-norm-b")],
        silent: Log::Case("cost-near-miss"),
    },
    Cases {
        detector: "cold-start",
        fires: [Log::Sample(Sample::Cache), Log::Case("cost-heavy")],
        silent: Log::Case("cost-near-miss"),
    },
    Cases {
        detector: "unpriced",
        fires: [Log::Case("cost-heavy"), Log::Case("cost-unpriced")],
        silent: Log::Case("cost-near-miss"),
    },
];

/// The norms of a run of a folded log: of the runs of its project in the log that ended before the
/// time of its facts.
fn norms_of(folded: &Folded, run: &Run, index: &Index) -> Norms {
    Norms::for_run(
        &Spine::of(&folded.tree),
        &folded.cost,
        &folded.time,
        run,
        hive_analyse::detectors::facts::at(run, index),
        &mut Measured::default(),
    )
}

/// What a detector finds in each run of a folded log, with the norms of each run, the runs oldest
/// first.
fn found_in(detector: &dyn Detector, folded: &Folded) -> Vec<Found> {
    folded
        .runs()
        .iter()
        .flat_map(|run| {
            let index = folded.index(run);
            let norms = norms_of(folded, run, &index);
            detector.detect(&facts(folded, run, &norms, &index))
        })
        .collect()
}

/// Each row of the table holds: its detector fires on its two logs, each finding keeping the
/// rules of a finding, and stays silent on the third. The replay of every table holds the same
/// with the pass; this test holds the rows of cost as their detectors are built.
#[test]
fn the_detectors_of_cost_fire_on_their_cases_and_not_on_their_near_miss() {
    let mut folded: BTreeMap<&str, Folded> = BTreeMap::new();
    for row in CASES {
        let detector = all()
            .into_iter()
            .find(|detector| detector.name() == row.detector)
            .unwrap_or_else(|| panic!("{} is a detector", row.detector));
        for log in row.fires.iter().chain([&row.silent]) {
            let world = folded
                .entry(log.name())
                .or_insert_with(|| folded_log(&log.log()));
            let found = found_in(detector, world);
            for finding in &found {
                finding
                    .check()
                    .unwrap_or_else(|why| panic!("{} on {}: {why:?}", row.detector, log.name()));
            }
            if *log == row.silent {
                assert_eq!(found, [], "{} is silent on {}", row.detector, log.name());
            } else {
                assert!(
                    !found.is_empty(),
                    "{} fires on {}",
                    row.detector,
                    log.name()
                );
            }
        }
    }
}

/// A double of the seam to the router: each session with a shadow decision at the model of that
/// decision, each of its requests priced by the one function of the price table, as the router's
/// shadow mode prices it.
struct Router<'a> {
    cost: &'a Cost,
    decisions: &'a Decisions,
}

impl Shadow for Router<'_> {
    fn predicted(&self, session: SessionId) -> Option<Predicted> {
        let decision = self.decisions.newest_first().into_iter().find(|decision| {
            decision.session == session && decision.decided.level == Level::Shadow
        })?;
        let model = &decision.decided.placement.model;
        let chain = self.cost.chain(session)?;
        let (mut compared, mut measured, mut predicted, mut left_out) = (0, 0, 0, 0);
        for ((at, _), request) in &chain.requests {
            let at_decided = self
                .cost
                .prices()
                .cost(model, *at, &request.tokens, &request.billing);
            match (&request.cost, at_decided) {
                (Ok(was), Ok(would)) => {
                    compared += 1;
                    measured += was.micros();
                    predicted += would.micros();
                }
                _ => left_out += 1,
            }
        }
        Some(Predicted {
            compared,
            measured: Money::from_micros(measured).ok()?,
            predicted: Money::from_micros(predicted).ok()?,
            left_out,
        })
    }
}

/// A double of the seam that predicts more than every session spent.
struct Dearer;

impl Shadow for Dearer {
    fn predicted(&self, _: SessionId) -> Option<Predicted> {
        Some(Predicted {
            compared: 1,
            measured: Money::from_micros(1_000_000).expect("an amount"),
            predicted: Money::from_micros(5_000_000).expect("an amount"),
            left_out: 0,
        })
    }
}

fn dollars(micros: u64) -> Measure {
    Measure::Money(Money::from_micros(micros).expect("an amount"))
}

#[test]
fn shadow_tier_finds_the_saving_that_its_seam_gives_and_nothing_without_one() {
    let folded = folded_log(&Log::Case("cost-heavy").log());
    let runs = folded.runs();
    let heavy = &runs[0];
    let index = folded.index(heavy);
    let norms = Norms::none();
    assert_eq!(
        ShadowTier.detect(&facts(&folded, heavy, &norms, &index)),
        [],
        "silent while the seam is empty"
    );

    let router = Router {
        cost: &folded.cost,
        decisions: &folded.decisions,
    };
    let found = ShadowTier.detect(&Facts {
        shadow: Some(&router),
        ..facts(&folded, heavy, &norms, &index)
    });
    assert_eq!(found.len(), 1, "{found:?}");
    let found = &found[0];
    found.check().expect("the finding keeps the rules");
    // The coordinator's 26 requests cost $2.54125 at opus-5.5, and a fifth of it at haiku-5.5,
    // whose every price is a fifth of opus-5.5's.
    assert_eq!(found.number("saving"), Some(dollars(2_033_000)));
    assert_eq!(found.number("measured"), Some(dollars(2_541_250)));
    assert_eq!(found.number("predicted"), Some(dollars(508_250)));
    assert_eq!(found.number("sessions"), Some(Measure::Count(1)));
    assert_eq!(found.number("left_out"), Some(Measure::Count(0)));
    let decision = folded
        .decisions
        .newest_first()
        .into_iter()
        .find(|decision| decision.decided.level == Level::Shadow)
        .expect("the log holds a shadow decision");
    assert_eq!(found.events, [(decision.at, decision.id)], "the decision");

    assert_eq!(
        ShadowTier.detect(&Facts {
            shadow: Some(&Dearer),
            ..facts(&folded, heavy, &norms, &index)
        }),
        [],
        "a tier that would have cost more saves nothing"
    );
}

/// The finding of `cost-above-norm` in the last run of a case, with the norms of that run.
fn above_norm(case: &'static str) -> Vec<Found> {
    let folded = folded_log(&Log::Case(case).log());
    let runs = folded.runs();
    let last = runs.last().expect("the case has runs");
    let index = folded.index(last);
    let norms = norms_of(&folded, last, &index);
    CostAboveNorm.detect(&facts(&folded, last, &norms, &index))
}

#[test]
fn the_norm_of_a_place_stands_on_the_five_runs_of_the_project_before() {
    // The worker of the last run of cost-norm-a, against the workers of the five runs before.
    let found = above_norm("cost-norm-a");
    assert_eq!(found.len(), 1, "{found:?}");
    let found = &found[0];
    assert_eq!(found.number("cost_per_session"), Some(dollars(400_000)));
    assert_eq!(found.number("norm_median"), Some(dollars(120_000)));
    assert_eq!(found.number("norm_ninth_decile"), Some(dollars(140_000)));
    assert_eq!(found.number("norm_runs"), Some(Measure::Count(5)));
    assert_eq!(found.number("sessions"), Some(Measure::Count(1)));
    assert_eq!(found.number("unpriced"), Some(Measure::Count(0)));
    assert_eq!(found.events.len(), 1, "the start of its session");
    assert!(found.agent.is_some());

    // The coordinator of the last run of cost-norm-b, a run that has not ended, in two sessions.
    let found = above_norm("cost-norm-b");
    assert_eq!(found.len(), 1, "{found:?}");
    let found = &found[0];
    assert_eq!(found.number("cost_per_session"), Some(dollars(600_000)));
    assert_eq!(found.number("norm_median"), Some(dollars(200_000)));
    assert_eq!(found.number("norm_ninth_decile"), Some(dollars(220_000)));
    assert_eq!(found.number("sessions"), Some(Measure::Count(2)));
    assert_eq!(found.events.len(), 2, "the starts of its two sessions");
    assert_eq!(found.rests_on, 2);

    // The coordinator of the last run of cost-near-miss: 1.875 times the median, short of two.
    assert_eq!(above_norm("cost-near-miss"), []);
}

/// What a run spent ([`Spent`]) is read from the chains of its sessions alone, and is what its lines
/// of cost hold, which the cards sum: on every log, each agent of each run spent the sum of its
/// lines, and the share of the coordinator is the measure of the cards.
#[test]
fn what_a_run_spent_is_the_sum_of_its_lines_on_every_log() {
    let mut agents = 0;
    for log in every_log() {
        let folded = folded_log(&log.log());
        let spine = Spine::of(&folded.tree);
        let lines = folded.cost.lines(&spine, &[]).lines;
        for run in folded.runs() {
            let spent = Spent::of(&spine, &folded.cost, run.id);
            let mut by_agent: BTreeMap<AgentId, Amounts> = BTreeMap::new();
            for line in lines.iter().filter(|line| line.run == run.id) {
                by_agent.entry(line.agent).or_default().add(&line.amounts);
            }
            assert_eq!(spent.by_agent, by_agent, "{}: {}", log.name(), run.id);
            assert_eq!(
                spent.coordinator_share(),
                coordinator_share(&lines, &spine, run.id),
                "{}: {}",
                log.name(),
                run.id
            );
            agents += by_agent.len();
        }
    }
    assert!(agents >= 40, "the logs hold agents that spent: {agents}");
}
