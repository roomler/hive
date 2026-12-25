//! Generators of findings and proposals.

use std::collections::BTreeSet;

use proptest::option::of;
use proptest::prelude::*;

use crate::account::Share;
use crate::cost::{Count, MAX_EXACT};
use crate::decider::PersonDecider;
use crate::finding::{
    Finder, Finding, FindingId, Measure, MeasureName, Number, ProposalDecisionFields, ProposalId,
    ProposedChangeFields, StepRef, Target,
};
use crate::id::{AgentId, PersonId, ProjectId, RunId, WorkspaceId};

use super::{
    agent_role, any_count, body_ref, duration, event_id, every, external_id, id, money, name,
    timestamp,
};

/// Any measure of a finding, of each unit: money, a span of time, tokens, a count, or a share from
/// none to the whole.
pub fn measure() -> impl Strategy<Value = Measure> {
    let share = (0..=1_000_000_u32).prop_map(|parts| Share::per_million(parts).unwrap());
    prop_oneof![
        money().prop_map(|money| Measure::Money { money }),
        duration().prop_map(|duration| Measure::Duration { duration }),
        any_count().prop_map(|tokens| Measure::Tokens { tokens }),
        any_count().prop_map(|count| Measure::Count { count }),
        share.prop_map(|share| Measure::Share { share }),
    ]
}

/// Any numbers of a finding: none to three, each measure named once, in the order drawn.
fn numbers() -> impl Strategy<Value = Vec<Number>> {
    proptest::collection::vec((name::<MeasureName>(), measure()), 0..4).prop_map(|drawn| {
        let mut seen = BTreeSet::new();
        drawn
            .into_iter()
            .filter(|(name, _)| seen.insert(name.clone()))
            .map(|(name, value)| Number { name, value })
            .collect()
    })
}

/// Any finding whose evidence keeps its rules ([`Finding::evidence`]), with its runs ascending and
/// each once: none, one, or two or three. One run keeps the rules only for the diagnosis in a run
/// of its own, so the event's check keeps a draw of one run only in such an envelope. It holds none
/// to three numbers; its events, ascending and each once, none to three or 32 of them; a count of
/// the events it rests on, those it names where they are fewer than 32, and otherwise 32, a few
/// more or the greatest count; and a statement now and then, and always where it holds no number.
pub fn finding() -> impl Strategy<Value = Finding> {
    let step = (name(), name()).prop_map(|(workflow, step)| StepRef { workflow, step });
    let head = (
        id(FindingId::new),
        every(),
        of(every()),
        of(step),
        of(agent_role()),
    );
    let runs = prop_oneof![
        Just(Vec::new()),
        id(RunId::new).prop_map(|run| vec![run]),
        proptest::collection::btree_set(id(RunId::new), 2..4)
            .prop_map(|runs| runs.into_iter().collect()),
    ];
    let events = prop_oneof![
        3 => proptest::collection::btree_set(event_id(), 0..4),
        1 => proptest::collection::btree_set(event_id(), Finding::EVENTS_MOST),
    ];
    let beyond = prop_oneof![Just(0_u64), 1..1000_u64, Just(MAX_EXACT)];
    let evidence = (numbers(), events, beyond, of(external_id()));
    let bodies = (body_ref(), any::<bool>(), of(body_ref()));
    (head, (of(id(AgentId::new)), runs), evidence, bodies).prop_map(
        |(
            (id, about, class, step, role),
            (agent, runs),
            (numbers, events, beyond, subject),
            (statement, says, evidence),
        )| {
            let named = u64::try_from(events.len()).unwrap();
            let counted = if events.len() < Finding::EVENTS_MOST {
                named
            } else {
                named.saturating_add(beyond).min(MAX_EXACT)
            };
            let rests_on = Count::new(counted).unwrap();
            let statement = (says || numbers.is_empty()).then_some(statement);
            Finding {
                id,
                about,
                class,
                step,
                role,
                agent,
                runs,
                numbers,
                events: events.into_iter().collect(),
                rests_on,
                subject,
                statement,
                evidence,
            }
        },
    )
}

/// Any finding, whose evidence now and then breaks a rule of [`Finding::evidence`]: no number and
/// no statement, a measure named twice, more than 32 numbers, its events out of order or one
/// twice, a count of the events it rests on below those it names, or one event fewer than it
/// counts. One more counted breaks the rule only below 32. A break that the finding has no room
/// for, such as an order of one event, leaves it as it was.
pub fn any_finding() -> impl Strategy<Value = Finding> {
    (finding(), 0..10_u8).prop_map(|(mut found, broken)| {
        match broken {
            0 => {
                found.numbers.clear();
                found.statement = None;
            }
            1 => {
                if let Some(first) = found.numbers.first().cloned() {
                    found.numbers.push(first);
                }
            }
            2 => found.events.reverse(),
            3 => {
                if let Some(first) = found.events.first().copied() {
                    found.events.push(first);
                }
            }
            4 => found.rests_on = Count::ZERO,
            5 => {
                found.events.pop();
            }
            6 => {
                let more = found.rests_on.get().saturating_add(1).min(MAX_EXACT);
                found.rests_on = Count::new(more).unwrap();
            }
            7 => {
                let value = Measure::Count { count: Count::ZERO };
                for at in found.numbers.len()..=Finding::NUMBERS_MOST {
                    let name = format!("past_{at}").parse().unwrap();
                    found.numbers.push(Number { name, value });
                }
            }
            _ => {}
        }
        found
    })
}

/// Anyone who finds or proposes: a detector of a project or of the installation's own, or the
/// diagnosis.
pub fn finder() -> impl Strategy<Value = Finder> {
    prop_oneof![
        super::declared_by().prop_map(|project| Finder::Detector { project }),
        Just(Finder::Diagnosis),
    ]
}

/// Anything a proposal may change.
pub fn target() -> impl Strategy<Value = Target> {
    prop_oneof![
        (name(), name()).prop_map(|(workflow, step)| Target::Step { workflow, step }),
        name().prop_map(|workflow| Target::Workflow { workflow }),
        name().prop_map(|swarm| Target::Swarm { swarm }),
        Just(Target::Beyond {}),
        Just(Target::Carried {}),
    ]
}

/// The fields of a proposed change, which may break its rules: findings out of order or none, and
/// a revert of itself.
pub fn any_proposed_change_fields() -> impl Strategy<Value = ProposedChangeFields> {
    let ids = proptest::collection::vec(id(FindingId::new), 0..3);
    let findings = (ids, proptest::bool::weighted(0.75)).prop_map(|(mut ids, sort)| {
        if sort {
            ids.sort();
        }
        ids
    });
    let head = (
        id(ProposalId::new),
        of(id(ProjectId::new)),
        target(),
        findings,
    );
    let rest = (body_ref(), body_ref(), of(money()), of(id(ProposalId::new)));
    let rest = (rest, of(external_id()));
    (head, rest)
        .prop_flat_map(|((id, project, target, findings), rest)| {
            let reverts = prop_oneof![3 => Just(rest.0.3), 1 => Just(Some(id))];
            (Just((id, project, target, findings, rest)), reverts)
        })
        .prop_map(
            |((id, project, target, findings, (rest, repository)), reverts)| {
                let (diff, effect, saving_per_day, _) = rest;
                ProposedChangeFields {
                    id,
                    project,
                    target,
                    findings,
                    diff,
                    effect,
                    saving_per_day,
                    reverts,
                    repository,
                }
            },
        )
}

/// The fields of a person's decision on a proposal, which may reject it with a commit, or name a
/// workspace without one.
pub fn any_proposal_decision_fields() -> impl Strategy<Value = ProposalDecisionFields> {
    let by = id(PersonId::new).prop_map(|person| PersonDecider::Person { person });
    (
        by,
        timestamp(),
        every(),
        of(external_id()),
        of(id(WorkspaceId::new)),
    )
        .prop_map(
            |(by, at, verdict, commit, workspace)| ProposalDecisionFields {
                by,
                at,
                verdict,
                commit,
                workspace,
            },
        )
}
