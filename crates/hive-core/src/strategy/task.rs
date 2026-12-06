//! Generators of tasks, checklists and checks.

use core::num::NonZeroU32;

use proptest::option::of;
use proptest::prelude::*;

use crate::task::{CheckFields, Checker, Evidence, ExitStatus};

use super::{actor, body_ref, external_id, name, timestamp};

/// Anyone who may check an item.
pub fn checker() -> impl Strategy<Value = Checker> {
    prop_oneof![
        Just(Checker::Agent {}),
        body_ref().prop_map(|command| Checker::Script { command }),
        name().prop_map(|role| Checker::Verifier { role }),
        Just(Checker::Person {}),
    ]
}

/// Any end of a process, the exit code 0 most of the time.
pub fn exit_status() -> impl Strategy<Value = ExitStatus> {
    prop_oneof![
        3 => Just(ExitStatus::Code { code: 0 }),
        1 => any::<u32>().prop_map(|code| ExitStatus::Code { code }),
        1 => (1..=64_u32).prop_map(|n| ExitStatus::Signal {
            signal: NonZeroU32::new(n).unwrap()
        }),
    ]
}

/// Any evidence, a script's that passed most of the time.
pub fn evidence() -> impl Strategy<Value = Evidence> {
    prop_oneof![
        of(external_id()).prop_map(|commit| Evidence::Agent { commit }),
        (exit_status(), of(body_ref()))
            .prop_map(|(exit, output)| Evidence::Script { exit, output }),
        body_ref().prop_map(|review| Evidence::Verifier { review }),
        Just(Evidence::Person {}),
    ]
}

/// The fields of a check, whose actor may not fit its evidence.
pub fn any_check_fields() -> impl Strategy<Value = CheckFields> {
    (timestamp(), of(actor()), evidence()).prop_map(|(at, by, evidence)| CheckFields {
        at,
        by,
        evidence,
    })
}
