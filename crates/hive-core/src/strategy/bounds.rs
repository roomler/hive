//! Generators of the bounds of a run and of what they do to its workers.

use core::num::NonZeroU32;

use proptest::collection::btree_map;
use proptest::option::of;
use proptest::prelude::*;

use super::event::{Generator, kind};
use super::{agent_role, every, external_id, id, name, timestamp};
use crate::event::bounds::{
    Bounded, MessageBounds, Paused, Resumed, ReviewFinished, ReviewStarted, RoleBound, Stopping,
    SwarmVersion, Verify, WorkerAllowed, WorkerBound, WorkerMessaged, WorkerRefused,
};
use crate::id::AgentId;
use crate::name::{HarnessName, RoleName};
use crate::plan::DefinitionVersion;
use crate::spine::{AgentRole, Hosting};

/// A bound that is a number, now and then the most that its type holds.
fn number() -> impl Strategy<Value = NonZeroU32> {
    prop_oneof![9 => 1..=200_u32, 1 => Just(u32::MAX)]
        .prop_map(|number| NonZeroU32::new(number).expect("a number from 1"))
}

/// The bounds of a run: each role once, a worktree only for a role with sessions of its own, and
/// checks of such roles alone, each by another role and once.
fn bounded() -> impl Strategy<Value = Bounded> {
    let checks = btree_map(name(), of(name::<HarnessName>()), 0..3);
    let role = (number(), every(), any::<bool>(), checks);
    let roles = btree_map(name::<RoleName>(), role, 1..4);
    let roles = roles.prop_map(|roles| {
        let mut verify = Vec::new();
        let roles = roles
            .into_iter()
            .map(|(role, (most, hosting, worktree, by))| {
                let own = hosting == Hosting::OwnSession;
                for (by, harness) in by.into_iter().filter(|(by, _)| own && *by != role) {
                    verify.push(Verify {
                        on: role.clone(),
                        by,
                        harness,
                    });
                }
                RoleBound {
                    role,
                    most,
                    hosting,
                    worktree: worktree && own,
                }
            });
        let roles: Vec<_> = roles.collect();
        (roles, verify)
    });
    let swarm = (name(), of(external_id())).prop_map(|(swarm, version)| SwarmVersion {
        swarm,
        version: version.map(DefinitionVersion::new),
    });
    let messages =
        (number(), number(), number()).prop_map(|(waiting, exchanged, ceiling)| MessageBounds {
            waiting,
            exchanged,
            ceiling,
        });
    let numbers = (number(), number(), number());
    (swarm, numbers, timestamp(), roles, messages).prop_map(
        |(swarm, (depth, concurrent, workers), until, (roles, verify), messages)| Bounded {
            swarm,
            depth,
            concurrent,
            workers,
            until,
            roles,
            verify,
            messages,
        },
    )
}

/// A refusal, with its numbers where its bound is one, and a worker that was to go on where the bound
/// may hold one.
fn refused() -> impl Strategy<Value = WorkerRefused> {
    let numbers = (number(), any::<u32>(), any::<u32>(), any::<u32>());
    let asked = (of(external_id()), of(agent_role()), name());
    let worker = of(id(AgentId::new));
    (asked, worker, every::<WorkerBound>(), numbers).prop_map(
        |((harness_id, role, named), worker, bound, (most, now, unknown, for_person))| {
            let by_role = matches!(bound, WorkerBound::Role | WorkerBound::Hosting);
            let given = bound.is_a_number();
            WorkerRefused {
                harness_id,
                role: if by_role {
                    Some(AgentRole::Role { role: named })
                } else {
                    role
                },
                worker: worker.filter(|_| !bound.is_for_new_workers()),
                bound,
                most: given.then_some(most),
                now: given.then_some(now.max(unknown)),
                unknown: given.then_some(now.min(unknown)),
                for_person: given.then_some(if bound.is_freed_by_the_person() {
                    for_person.min(now.max(unknown))
                } else {
                    0
                }),
            }
        },
    )
}

/// The generators of the data of the bounds of a run and of what they do to its workers.
pub(super) fn bounds_kinds() -> Vec<Generator> {
    let agent = || id(AgentId::new);
    vec![
        kind(bounded()),
        kind(Just(Paused {})),
        kind(Just(Resumed {})),
        kind(Just(Stopping {})),
        kind(
            (external_id(), name())
                .prop_map(|(harness_id, role)| WorkerAllowed { harness_id, role }),
        ),
        kind(refused()),
        kind(
            (external_id(), agent())
                .prop_map(|(harness_id, worker)| WorkerMessaged { harness_id, worker }),
        ),
        kind((agent(), name()).prop_map(|(reviewer, role)| ReviewStarted { reviewer, role })),
        kind(
            (agent(), any::<bool>())
                .prop_map(|(reviewer, findings)| ReviewFinished { reviewer, findings }),
        ),
    ]
}
