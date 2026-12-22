//! Generators of the data of the kinds of the spine: a run, an agent, a session and a placement.

use proptest::prelude::*;

use super::{
    account_ref, agent_role, any_placement_fields, body_ref, budget_bound, dial, event_id, every,
    external_id, id, left_out, name, shape, step_instance,
};
use crate::event::budget::BudgetBound;
use crate::event::{agent, placement, run, session};
use crate::id::{
    AccountId, AgentId, ExternalId, LoopId, PersonId, ProjectId, RunId, SessionId, WorkspaceId,
};
use crate::name::HarnessName;
use crate::placement::{AccountRef, Placement, PlacementFields};
use crate::plan::DefinitionVersion;
use crate::spine::Trigger;

/// The data of any `run.started`, which may name a parent and a ticket that its trigger does not
/// fit. It names the going of a loop exactly when the trigger is a loop, and a step only when the
/// trigger is a run, so that the actor of the envelope decides whether a step fits.
pub fn run_started() -> impl Strategy<Value = run::Started> {
    let who = (
        id(ProjectId::new),
        name(),
        every::<Trigger>(),
        id(PersonId::new),
    );
    let opened = (proptest::option::of(step_instance()), id(LoopId::new));
    let rest = (
        proptest::option::of(id(RunId::new)),
        proptest::option::of(shape()),
        proptest::option::of(external_id()),
    );
    (who, opened, rest).prop_map(
        |((project, name, trigger, owner), (step, going), (parent, shape, ticket))| run::Started {
            project,
            name,
            trigger,
            parent,
            step: step.filter(|_| trigger == Trigger::Run),
            r#loop: (trigger == Trigger::Loop).then_some(going),
            shape,
            ticket,
            owner,
        },
    )
}

/// The data of any `run.ended`.
pub fn run_ended() -> impl Strategy<Value = run::Ended> {
    every().prop_map(|outcome| run::Ended { outcome })
}

/// Any version of a definition file: mostly `sha256:` and 64 lowercase hexadecimal digits, as the
/// registry writes it, and now and then any external id, since a version is opaque.
pub fn definition_version() -> impl Strategy<Value = DefinitionVersion> {
    prop_oneof![
        4 => "sha256:[0-9a-f]{64}".prop_map(|text| ExternalId::try_from(text).unwrap()),
        1 => external_id(),
    ]
    .prop_map(DefinitionVersion::new)
}

/// Any origin of a definition file.
pub fn definition_origin() -> impl Strategy<Value = run::DefinitionOrigin> {
    prop_oneof![
        Just(run::DefinitionOrigin::Shipped {}),
        Just(run::DefinitionOrigin::Installation {}),
        id(ProjectId::new).prop_map(|project| run::DefinitionOrigin::Project { project }),
    ]
}

/// Any definition that stood for a run.
pub fn definition() -> impl Strategy<Value = run::Definition> {
    let file = || (definition_origin(), definition_version());
    prop_oneof![
        file().prop_map(|(origin, version)| run::Definition::Project { origin, version }),
        file().prop_map(|(origin, version)| run::Definition::Router { origin, version }),
        (file(), name()).prop_map(|((origin, version), role)| run::Definition::Role {
            origin,
            role,
            version
        }),
        file().prop_map(|(origin, version)| run::Definition::Prices { origin, version }),
    ]
}

/// The data of any `run.defined`: up to 12 definitions, in their order and each once, none among
/// them now and then.
pub fn run_defined() -> impl Strategy<Value = run::Defined> {
    proptest::collection::vec(definition(), 0..12).prop_map(|mut definitions| {
        definitions.sort();
        definitions.dedup();
        run::Defined { definitions }
    })
}

/// Any worker as a harness names it: a session and the harness's id of the worker.
pub fn worker() -> impl Strategy<Value = agent::Worker> {
    (id(SessionId::new), external_id()).prop_map(|(session, harness_id)| agent::Worker {
        session,
        harness_id,
    })
}

/// The data of any `agent.started`, which may break the rules of an agent. It names at most one of
/// a parent, a step and a template more often than not, so that most of it keeps them.
pub fn agent_started() -> impl Strategy<Value = agent::Started> {
    let starter = prop_oneof![
        Just((None, None, None)),
        id(AgentId::new).prop_map(|parent| (Some(parent), None, None)),
        step_instance().prop_map(|step| (None, Some(step), None)),
        name().prop_map(|template| (None, None, Some(template))),
        (
            proptest::option::of(id(AgentId::new)),
            proptest::option::of(step_instance()),
            proptest::option::of(name()),
        ),
    ];
    let role = proptest::option::of(agent_role());
    let brief = proptest::option::of(body_ref());
    let worker = proptest::option::of(worker());
    (starter, name(), role, every(), brief, worker).prop_map(
        |((parent, step, template), name, role, hosting, brief, worker)| agent::Started {
            parent,
            step,
            template,
            name,
            role,
            hosting,
            brief,
            worker,
        },
    )
}

/// Any placement that keeps its rules. A chosen placement whose source of the account chooses among
/// the person's accounts is given a listed account, and one whose reason names no source of the
/// account is given none, so that every source is drawn often.
pub fn placement() -> impl Strategy<Value = Placement> {
    (any_placement_fields(), id(AccountId::new)).prop_filter_map(
        "a rule of the placement",
        |(mut fields, listed)| {
            if let PlacementFields::Chosen {
                account, reason, ..
            } = &mut fields
            {
                match &reason.account {
                    Some(source)
                        if source.chooses_listed()
                            && !matches!(account, Some(AccountRef::Listed { .. })) =>
                    {
                        *account = Some(AccountRef::Listed { account: listed });
                    }
                    None => *account = None,
                    _ => {}
                }
            }
            Placement::new(fields).ok()
        },
    )
}

/// The data of any `session.started`.
pub fn session_started() -> impl Strategy<Value = session::Started> {
    (
        name::<HarnessName>(),
        id(WorkspaceId::new),
        proptest::option::of(external_id()),
    )
        .prop_map(|(harness, workspace, harness_id)| session::Started {
            harness,
            workspace,
            harness_id,
        })
}

/// The data of any `session.launched`, which may break its rules. A later generation names all
/// three of its facts more often than not, so that later generations are made.
pub fn session_launched() -> impl Strategy<Value = session::Launched> {
    let carry = || (every(), body_ref()).prop_map(|(how, body)| session::Carry { how, body });
    prop_oneof![
        Just((None, None, None)),
        (every(), carry(), id(SessionId::new)).prop_map(|(cause, carry, session)| (
            Some(cause),
            Some(carry),
            Some(session)
        )),
        (
            proptest::option::of(every()),
            proptest::option::of(carry()),
            proptest::option::of(id(SessionId::new)),
        ),
    ]
    .prop_map(|(rotation, carry, continues)| session::Launched {
        rotation,
        carry,
        continues,
    })
}

/// The data of any `session.reported`, whose lineage may name an earlier session twice.
pub fn session_reported() -> impl Strategy<Value = session::Reported> {
    let derivation =
        (every(), external_id()).prop_map(|(how, session)| session::Derivation { how, session });
    let dials = (
        proptest::option::of(dial()),
        proptest::option::of(dial()),
        proptest::option::of(account_ref()),
    );
    (
        event_id(),
        dials,
        proptest::option::of(proptest::collection::vec(derivation, 0..3)),
    )
        .prop_map(
            |(about, (model, effort, account), derived_from)| session::Reported {
                about,
                on: session::ReportOn::Started {
                    model,
                    effort,
                    account,
                    derived_from,
                },
            },
        )
}

/// The limits of any decision: a budget that lowered the tier exactly where it was lowered, and none
/// with a pin, and no account that was chosen among those that were left out.
fn decided_limits(
    chosen: &placement::Chosen,
) -> impl Strategy<Value = placement::DecidedLimits> + use<> {
    let count = if chosen.reason.downgraded_from.is_some() {
        1..=2
    } else {
        0..=0
    };
    let account = chosen.account.clone();
    let all = vec![placement::Unweighed::Account, placement::Unweighed::Runs];
    (
        proptest::collection::vec(budget_bound(), count),
        proptest::collection::vec(left_out(), 0..=2),
        proptest::option::of(budget_bound()),
        every(),
        proptest::sample::subsequence(all, 0..=2),
    )
        .prop_map(move |(lowered, left_out, lost, accounts, unweighed)| {
            let without = |bound: BudgetBound| BudgetBound { pin: None, ..bound };
            let passes = |one: &crate::event::budget::LeftOut| {
                one.account.is_none() || one.account != account
            };
            placement::DecidedLimits {
                lowered: lowered.into_iter().map(without).collect(),
                left_out: left_out.into_iter().filter(passes).collect(),
                lost,
                accounts,
                unweighed,
            }
        })
}

/// The data of any `placement.decided`, which may break the rules of a placement: now and then one
/// with its limits.
pub fn placement_decided() -> impl Strategy<Value = placement::Decided> {
    let chosen = any_placement_fields().prop_filter_map("a chosen placement", |fields| {
        let PlacementFields::Chosen {
            harness,
            node,
            workspace,
            tier,
            model,
            effort,
            account,
            reason,
        } = fields
        else {
            return None;
        };
        Some(placement::Chosen {
            harness,
            node,
            workspace,
            tier,
            model,
            effort,
            account,
            reason,
        })
    });
    (chosen, every(), any::<bool>()).prop_flat_map(|(placement, level, limited)| {
        let limits = if limited {
            decided_limits(&placement).prop_map(Some).boxed()
        } else {
            Just(None).boxed()
        };
        let decided = placement::Decided::by_the_router(placement, level);
        limits.prop_map(move |limits| match limits {
            Some(limits) => decided.clone().within(limits),
            None => decided.clone(),
        })
    })
}
