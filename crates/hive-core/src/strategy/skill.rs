//! Generators of the skill family: the names of skills and the loads of them.

use proptest::option::of;
use proptest::prelude::*;

use super::event::{Generator, kind};
use super::external_id;
use crate::event::skill::Loaded;
use crate::id::ExternalId;

/// The invented names that the skills of [`skill_name`] are made of.
const NAMES: &[&str] = &["review", "deploy", "daily-import", "narration", "brief"];

/// The name of a skill, as a harness names one: the name alone, with a plugin before it, or with a
/// folder inside a project before it, and now and then any id of a harness, which a name may be as
/// well.
pub fn skill_name() -> impl Strategy<Value = ExternalId> {
    let name = || proptest::sample::select(NAMES);
    prop_oneof![
        3 => name().prop_map(str::to_owned),
        2 => (name(), name()).prop_map(|(plugin, skill)| format!("{plugin}-tools:{skill}")),
        1 => (name(), name()).prop_map(|(folder, skill)| format!("apps/{folder}:{skill}")),
        1 => external_id().prop_map(String::from),
    ]
    .prop_map(|text| ExternalId::try_from(text).unwrap())
}

/// Any load of a skill: by a call that the harness gave an id, or by none.
pub fn skill_loaded() -> impl Strategy<Value = Loaded> {
    (of(external_id()), skill_name()).prop_map(|(harness_id, skill)| Loaded { harness_id, skill })
}

/// The generator of the data of the skill family.
pub(super) fn skill_kinds() -> Vec<Generator> {
    vec![kind(skill_loaded())]
}
