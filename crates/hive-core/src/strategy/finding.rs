//! Generators of findings and proposals.

use proptest::option::of;
use proptest::prelude::*;

use crate::decider::PersonDecider;
use crate::finding::{
    Finder, Finding, FindingId, ProposalDecisionFields, ProposalId, ProposedChangeFields, StepRef,
    Target,
};
use crate::id::{AgentId, PersonId, ProjectId, RunId, WorkspaceId};

use super::{agent_role, body_ref, every, external_id, id, money, name, timestamp};

/// Any finding with its runs ascending and each once: none, one, or two or three. One run keeps
/// the rules only for the diagnosis in a run of its own, so the event's check keeps a draw of one
/// run only in such an envelope.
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
    (head, (of(id(AgentId::new)), runs), body_ref(), body_ref()).prop_map(
        |((id, about, class, step, role), (agent, runs), statement, evidence)| Finding {
            id,
            about,
            class,
            step,
            role,
            agent,
            runs,
            statement,
            evidence,
        },
    )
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
