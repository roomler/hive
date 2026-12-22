//! Generators of the data of the rule family.

use proptest::option::of;
use proptest::prelude::*;

use super::event::{Generator, duration, kind};
use super::{every, external_id, id, name};
use crate::event::rule::{self, Call};
use crate::event::template::Point;
use crate::id::ProjectId;

/// Any call of a decision: the harness's id of it where it has one, and the tool.
fn call() -> impl Strategy<Value = Call> {
    (external_id(), of(external_id())).prop_map(|(tool, harness_id)| Call { harness_id, tool })
}

/// Any point, in the grammar of a stored name.
fn point() -> impl Strategy<Value = Point> {
    "[a-z][a-z0-9_]{0,12}\\.[a-z][a-z0-9_]{0,12}".prop_map(|point| Point::try_from(point).unwrap())
}

/// The generators of the kinds of the rule family.
pub(super) fn rule_kinds() -> Vec<Generator> {
    // A decision of the daemon, and now and then one of the shim.
    let decided = (
        (
            name(),
            of(id(ProjectId::new)),
            proptest::bool::weighted(0.3),
        ),
        point(),
        of(call()),
        every(),
        every(),
        duration(),
    )
        .prop_map(|((rule, project, shims), point, call, asked, done, took)| {
            let decided =
                rule::Decided::by_the_daemon(rule, project, point, call, asked, done, took);
            if shims {
                decided.made_by_the_shim()
            } else {
                decided
            }
        });
    vec![kind(decided)]
}
