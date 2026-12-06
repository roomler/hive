//! Generators of findings and proposals.

use proptest::option::of;
use proptest::prelude::*;

use crate::decider::PersonDecider;
use crate::finding::{
    Finding, FindingId, ProposalDecisionFields, ProposalId, ProposedChangeFields, StepRef, Target,
};
use crate::id::{PersonId, ProjectId};

use super::{agent_role, body_ref, every, external_id, id, money, name, timestamp};

/// Any finding.
pub fn finding() -> impl Strategy<Value = Finding> {
    let step = (name(), name()).prop_map(|(workflow, step)| StepRef { workflow, step });
    let head = (
        id(FindingId::new),
        every(),
        of(every()),
        of(step),
        of(agent_role()),
    );
    (head, body_ref(), body_ref()).prop_map(
        |((id, about, class, step, role), statement, evidence)| Finding {
            id,
            about,
            class,
            step,
            role,
            statement,
            evidence,
        },
    )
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
    (head, rest)
        .prop_flat_map(|((id, project, target, findings), rest)| {
            let reverts = prop_oneof![3 => Just(rest.3), 1 => Just(Some(id))];
            (Just((id, project, target, findings, rest)), reverts)
        })
        .prop_map(
            |((id, project, target, findings, (diff, effect, saving_per_day, _)), reverts)| {
                ProposedChangeFields {
                    id,
                    project,
                    target,
                    findings,
                    diff,
                    effect,
                    saving_per_day,
                    reverts,
                }
            },
        )
}

/// The fields of a person's decision on a proposal, which may reject it with a commit.
pub fn any_proposal_decision_fields() -> impl Strategy<Value = ProposalDecisionFields> {
    let by = id(PersonId::new).prop_map(|person| PersonDecider::Person { person });
    (by, timestamp(), every(), of(external_id())).prop_map(|(by, at, verdict, commit)| {
        ProposalDecisionFields {
            by,
            at,
            verdict,
            commit,
        }
    })
}
