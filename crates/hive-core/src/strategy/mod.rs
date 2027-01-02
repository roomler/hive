//! Generators for the property tests, and the one configuration they run with.
//!
//! Every property test runs from a fixed seed and keeps no file of failures, so a failure in CI is
//! the same failure on every machine. The steps that follow add their generators here.
//!
//! The tests of `hive-core` reach this module as `crate::strategy`, and the tests of every other
//! crate as `hive_core::strategy`, through the feature `testing`, which a crate turns on under its
//! `[dev-dependencies]` alone, so that the binary is built without it. A test of another crate
//! makes every runner from [`config`], by `proptest_config` in the `proptest!` macro, by
//! `TestRunner::new`, or by [`runner_of`], and draws its events from [`event_of`] over [`data`]
//! or over one of [`generators`], so that its properties hold over events of every kind.
//!
//! A generator makes values that keep their rules: a value that the type's own constructor or
//! reader takes. The exceptions are named `any_..._fields`: they make the fields of a value that
//! keeps rules of its own, and break those rules often, so that a test can hold reading against
//! the rules. A generator of the data of a kind keeps the rules of the types it is built from, and
//! where its doc comment says so it may break a rule of the kind, which [`event_of`] then drops.
//! [`unread_text`] makes the texts of events that a reader keeps unread.
//!
//! A generator of an enum without fields is [`every`], which takes its variants from serde. A
//! generator of an enum with fields is held against the variants that serde reads for that enum,
//! by [`assert_covers`]. Either way a variant added to the enum cannot be left out unseen.

use core::fmt::{self, Debug, Display};
use core::str::FromStr;
use std::collections::BTreeSet;

use proptest::prelude::*;
use proptest::strategy::ValueTree;
use proptest::test_runner::{Config, RngAlgorithm, RngSeed, TestRunner};
use serde::Serialize;
use serde::de::value::{MapDeserializer, StrDeserializer};
use serde::de::{self, DeserializeOwned};
use serde_json::{Value, json};

use crate::actor::Actor;
use crate::id::{
    AccountFingerprint, AccountId, AgentId, ExternalId, LoopId, NodeId, PersonId, ProjectId,
    RANDOM_BYTES, ReportedName, RunId, SessionId, WorkspaceId,
};
use crate::placement::{
    AccountRef, AccountSource, DialSetting, HarnessSource, NodeSource, PlacementFields, Reason,
    TierSource, WorkspaceSource,
};
use crate::spine::{
    AgentEnd, AgentFields, AgentRole, Generation, ProjectFields, RunEnd, RunFields, SessionEnd,
    SessionFields, Shape, StepInstance, Trigger,
};
use crate::time::Timestamp;

mod account;
mod body;
mod bounds;
mod budget;
mod cost;
mod decider;
mod finding;
mod import;
mod log;
mod needs;
mod plan;
mod rule;
mod secret;
mod skill;
mod spine;
mod status;
mod steer;
mod task;
mod timer;
mod workspace;

pub use account::*;
pub use body::*;
pub use budget::{bound_place, budget_bound, budget_place, left_out, left_out_why};
pub use cost::*;
pub use decider::*;
pub use finding::*;
pub use import::*;
pub use log::*;
pub use needs::*;
pub use plan::*;
pub use secret::*;
pub use skill::*;
pub use spine::*;
pub use status::*;
pub use steer::*;
pub use task::*;
pub use timer::*;
pub use workspace::*;
mod event;
pub use event::*;

/// The configuration of every property test: a fixed seed, no file of failures, and every setting
/// pinned to proptest's own default.
///
/// The `proptest!` macro applies every variable of the environment whose name starts with
/// `PROPTEST_` over the configuration that it is given, and proptest's own default reads them too,
/// so a pinned setting alone does not keep the environment out. Every runner of the tests is made
/// from this configuration: the macro by `proptest_config`, the runner of a kind by
/// [`runner_of`], and every other by `TestRunner::new`. So this refuses to run where such a
/// variable is set, and no variable of the environment changes a case.
pub fn config() -> Config {
    let set = proptest_settings(std::env::vars_os().map(|(name, _)| name));
    assert!(
        set.is_empty(),
        "{} set in the environment: the property tests run from a fixed seed with the settings of strategy::config(), and a variable of proptest would change their cases. Unset it",
        set.join(", ")
    );
    Config {
        cases: 256,
        rng_seed: RngSeed::Fixed(0x4849_5645_4233),
        rng_algorithm: RngAlgorithm::ChaCha,
        failure_persistence: None,
        max_local_rejects: 65_536,
        max_global_rejects: 1024,
        max_flat_map_regens: 1_000_000,
        max_default_size_range: 100,
        max_shrink_time: 0,
        max_shrink_iters: u32::MAX,
        ..Config::default()
    }
}

/// The names of the variables of the environment that proptest reads, in order: each whose name
/// starts with `PROPTEST_`, in any case, since Windows reads the names of the environment so.
fn proptest_settings(names: impl IntoIterator<Item = std::ffi::OsString>) -> Vec<String> {
    names
        .into_iter()
        .map(|name| name.to_string_lossy().into_owned())
        .filter(|name| name.to_ascii_uppercase().starts_with("PROPTEST_"))
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect()
}

/// Any timestamp in the range.
pub fn timestamp() -> impl Strategy<Value = Timestamp> {
    (0..=Timestamp::MAX.unix_millis())
        .prop_map(|millis| Timestamp::from_unix_millis(millis).unwrap())
}

/// Any random bytes of an id.
pub fn random_bytes() -> impl Strategy<Value = [u8; RANDOM_BYTES]> {
    any::<[u8; RANDOM_BYTES]>()
}

/// Any text that a harness or a tracker could report: any characters, with spaces, other white
/// space, percent signs and hidden characters often among them, and at times long.
pub fn reported_text() -> impl Strategy<Value = String> {
    let often = proptest::sample::select(vec![
        ' ', ' ', '%', '\t', '\n', '\u{a0}', '\u{3000}', '\u{200d}', '\u{fe0f}', 'a', 'é',
    ]);
    proptest::collection::vec(prop_oneof![any::<char>(), often], 0..200)
        .prop_map(|chars| chars.into_iter().collect())
}

/// Any id of one type, given its constructor.
pub fn id<T: Debug>(make: fn(Timestamp, [u8; RANDOM_BYTES]) -> T) -> impl Strategy<Value = T> {
    (timestamp(), random_bytes()).prop_map(move |(at, random)| make(at, random))
}

/// The text of any valid name.
pub fn name_text() -> impl Strategy<Value = String> {
    "[a-z0-9][a-z0-9_-]{0,63}"
        .prop_filter("a reserved name", |text| crate::name::check(text).is_ok())
}

/// Any valid name of one type.
pub fn name<T: FromStr<Err: Debug> + Debug>() -> impl Strategy<Value = T> {
    name_text().prop_map(|text| text.parse().unwrap())
}

/// Any actor: a schedule and a rule of a project or of the installation's own.
pub fn actor() -> impl Strategy<Value = Actor> {
    prop_oneof![
        id(PersonId::new).prop_map(|person| Actor::Person { person }),
        id(AgentId::new).prop_map(|agent| Actor::Agent { agent }),
        (name(), declared_by())
            .prop_map(|(schedule, project)| Actor::Schedule { schedule, project }),
        (name(), declared_by()).prop_map(|(rule, project)| Actor::Rule { rule, project }),
    ]
}

/// The project whose files declare a rule, a schedule or a pattern, or none for one of the
/// installation's own.
pub fn declared_by() -> impl Strategy<Value = Option<ProjectId>> {
    proptest::option::of(id(ProjectId::new))
}

/// The error of a probe that asks serde which variants an enum reads.
#[derive(Debug)]
struct Probe(Option<&'static [&'static str]>);

impl Display for Probe {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("probe")
    }
}

impl std::error::Error for Probe {}

impl de::Error for Probe {
    fn custom<T: Display>(_: T) -> Self {
        Self(None)
    }

    fn unknown_variant(_: &str, expected: &'static [&'static str]) -> Self {
        Self(Some(expected))
    }
}

/// The names of every variant of an enum, as serde reads them: a unit enum by its text, an enum
/// with a `kind` field by that field.
pub fn variants<T: DeserializeOwned>() -> BTreeSet<&'static str> {
    variant_order::<T>().into_iter().collect()
}

/// The names of every variant of an enum as [`variants`] reads them, in the order of the
/// declaration of the enum, which is the order in which serde lists them.
pub fn variant_order<T: DeserializeOwned>() -> Vec<&'static str> {
    const UNKNOWN: &str = "\u{0}";
    let as_text = T::deserialize(StrDeserializer::<Probe>::new(UNKNOWN));
    let as_kind = || {
        T::deserialize(MapDeserializer::<_, Probe>::new(
            [("kind", UNKNOWN)].into_iter(),
        ))
    };
    match (as_text, as_kind()) {
        (Err(Probe(Some(names))), _) | (_, Err(Probe(Some(names)))) => names.to_vec(),
        _ => panic!("{} reads no variant by name", core::any::type_name::<T>()),
    }
}

/// The kinds of an enum that read with no field beside the kind. Asserts that each of them refuses
/// an unknown field, as every kind with fields does.
pub fn kinds_without_fields<T: DeserializeOwned>() -> BTreeSet<&'static str> {
    let reads = |value: Value| serde_json::from_value::<T>(value).is_ok();
    let bare: BTreeSet<_> = variants::<T>()
        .into_iter()
        .filter(|kind| reads(json!({ "kind": kind })))
        .collect();
    for kind in &bare {
        let extra = json!({ "kind": kind, "note": "x" });
        assert!(!reads(extra), "{} {kind}", core::any::type_name::<T>());
    }
    bare
}

/// Asserts that a generator makes every variant of its enum, from a fixed seed.
pub fn assert_covers<T: Serialize + DeserializeOwned + Debug>(strategy: impl Strategy<Value = T>) {
    let mut runner = TestRunner::new(config());
    let made: BTreeSet<String> = (0..256)
        .map(|_| {
            let value = strategy.new_tree(&mut runner).unwrap().current();
            match serde_json::to_value(&value).unwrap() {
                Value::String(name) => name,
                Value::Object(fields) => fields["kind"].as_str().unwrap().to_owned(),
                other => panic!("{other} names no variant"),
            }
        })
        .collect();
    let all: BTreeSet<String> = variants::<T>().into_iter().map(str::to_owned).collect();
    assert_eq!(made, all, "{}", core::any::type_name::<T>());
}

/// An id, and a parent that is none, the id itself or another, each a third of the time.
fn id_and_parent<T: Copy + Debug>(
    make: fn(Timestamp, [u8; RANDOM_BYTES]) -> T,
) -> impl Strategy<Value = (T, Option<T>)> {
    (id(make), id(make), 0..3_usize)
        .prop_map(|(id, other, pick)| (id, [None, Some(id), Some(other)][pick]))
}

/// The fields of a project, which may break its rules.
pub fn any_project_fields() -> impl Strategy<Value = ProjectFields> {
    (id_and_parent(ProjectId::new), name(), any::<bool>()).prop_map(
        |((id, parent), name, sealed)| ProjectFields {
            id,
            name,
            parent,
            sealed,
        },
    )
}

/// Any variant of an enum whose variants have no fields, from the variants that serde reads for
/// it: a unit enum by its text, a kind enum by its kind.
pub fn every<T: DeserializeOwned + Clone + Debug + 'static>() -> impl Strategy<Value = T> {
    let all: Vec<T> = variants::<T>()
        .into_iter()
        .map(|name| {
            serde_json::from_value(Value::from(name))
                .or_else(|_| serde_json::from_value(json!({ "kind": name })))
                .unwrap()
        })
        .collect();
    proptest::sample::select(all)
}

/// Any external id, short most of the time and up to the longest, 256 characters, now and then.
pub fn external_id() -> impl Strategy<Value = ExternalId> {
    prop_oneof![
        4 => "[!-~]{1,32}",
        1 => "[!-~]{240,256}",
    ]
    .prop_map(|text| ExternalId::try_from(text).unwrap())
}

/// Any shape of a run.
pub fn shape() -> impl Strategy<Value = Shape> {
    prop_oneof![
        Just(Shape::OneAgent {}),
        name().prop_map(|swarm| Shape::Swarm { swarm }),
        name().prop_map(|workflow| Shape::Workflow { workflow }),
    ]
}

/// Which visit of a step it is: the first most of the time.
pub fn visit() -> impl Strategy<Value = core::num::NonZeroU32> {
    prop_oneof![3 => Just(1_u32), 1 => 2..9_u32].prop_map(|visit| visit.try_into().unwrap())
}

/// The place of an item of a `foreach` at each level, outside any of them, inside one, or two.
pub fn item() -> impl Strategy<Value = Vec<u32>> {
    proptest::collection::vec(0..64_u32, 0..3)
}

/// Any instance of a step of a workflow: its name, its visit and its item.
pub fn step_instance() -> impl Strategy<Value = StepInstance> {
    (name(), visit(), item()).prop_map(|(step, visit, item)| StepInstance { step, visit, item })
}

/// The fields of a run, which may break its rules. Half of them name the step that opened the run
/// and the going of a loop exactly where the trigger and the actor call for them, so that the
/// other rules are drawn often among runs that keep these two.
pub fn any_run_fields() -> impl Strategy<Value = RunFields> {
    let end = (timestamp(), every()).prop_map(|(at, outcome)| RunEnd { at, outcome });
    let start = (
        id_and_parent(RunId::new),
        id(ProjectId::new),
        name(),
        every(),
        actor(),
        id(PersonId::new),
    );
    let opened = (
        step_instance(),
        id(LoopId::new),
        any::<(bool, bool, bool)>(),
    );
    let rest = (
        proptest::option::of(shape()),
        proptest::option::of(external_id()),
        timestamp(),
    );
    (start, opened, rest, proptest::option::of(end)).prop_map(
        |(
            ((id, parent), project, name, trigger, started_by, owner),
            (step, going, (fit, with_step, with_loop)),
            (shape, ticket, started_at),
            end,
        )| {
            let (with_step, with_loop) = if fit {
                let by_a_step = trigger == Trigger::Run && matches!(started_by, Actor::Rule { .. });
                (by_a_step, trigger == Trigger::Loop)
            } else {
                (with_step, with_loop)
            };
            RunFields {
                id,
                project,
                name,
                trigger,
                parent,
                step: with_step.then_some(step),
                r#loop: with_loop.then_some(going),
                started_by,
                owner,
                shape,
                ticket,
                started_at,
                end,
            }
        },
    )
}

/// Any name a harness reports: one to four words, one space between two. A word holds printable
/// ASCII, Cyrillic, Greek, Arabic and Hiragana letters, the combining acute accent U+0301, and
/// emoji that need no selector.
pub fn reported_name() -> impl Strategy<Value = ReportedName> {
    const WORD: &str =
        "[!-~а-яё\u{3b1}-\u{3c9}\u{627}-\u{63a}\u{3041}-\u{3096}\u{301}🔍👍🦀]{1,16}";
    proptest::string::string_regex(&format!("{WORD}( {WORD}){{0,3}}"))
        .unwrap()
        .prop_map(|text| ReportedName::try_from(text).unwrap())
}

/// Any role of an agent.
pub fn agent_role() -> impl Strategy<Value = AgentRole> {
    prop_oneof![
        name().prop_map(|role| AgentRole::Role { role }),
        reported_name().prop_map(|name| AgentRole::Reported { name }),
    ]
}

/// The fields of an agent, which may break its rules.
pub fn any_agent_fields() -> impl Strategy<Value = AgentFields> {
    let who = (id_and_parent(AgentId::new), id(RunId::new), name());
    let starters = (
        proptest::option::of(step_instance()),
        proptest::option::of(name()),
    );
    let role = proptest::option::of(agent_role());
    let end = (timestamp(), every()).prop_map(|(at, outcome)| AgentEnd { at, outcome });
    let rest = (starters, role, every(), proptest::option::of(end));
    (who, rest).prop_map(
        |(((id, parent), run, name), ((step, template), role, hosting, end))| AgentFields {
            id,
            run,
            parent,
            step,
            template,
            name,
            role,
            hosting,
            end,
        },
    )
}

/// Any setting of a dial, the model or the effort.
pub fn dial() -> impl Strategy<Value = DialSetting> {
    "[!-~]{1,32}".prop_map(|text| DialSetting::try_from(text).unwrap())
}

/// Any account of a placement: one the person listed, or only its fingerprint.
pub fn account_ref() -> impl Strategy<Value = AccountRef> {
    prop_oneof![
        id(AccountId::new).prop_map(|account| AccountRef::Listed { account }),
        "[0-9a-f]{16}".prop_map(|text| AccountRef::Fingerprint {
            fingerprint: AccountFingerprint::try_from(text).unwrap(),
        }),
    ]
}

/// Any source of a tier.
pub fn tier_source() -> impl Strategy<Value = TierSource> {
    prop_oneof![
        (name(), declared_by()).prop_map(|(rule, project)| TierSource::Rule { rule, project }),
        name().prop_map(|role| TierSource::Role { role }),
        name().prop_map(|template| TierSource::Template { template }),
        (name(), name()).prop_map(|(workflow, step)| TierSource::Workflow { workflow, step }),
        Just(TierSource::Default {}),
        (name(), declared_by())
            .prop_map(|(rule, project)| TierSource::Escalation { rule, project }),
        id(PersonId::new).prop_map(|person| TierSource::Person { person }),
    ]
}

/// Any source of an account.
pub fn account_source() -> impl Strategy<Value = AccountSource> {
    prop_oneof![
        Just(AccountSource::Priority {}),
        Just(AccountSource::MostHeadroom {}),
        Just(AccountSource::Kept {}),
        Just(AccountSource::Parent {}),
        id(PersonId::new).prop_map(|person| AccountSource::Person { person }),
    ]
}

/// Any source of a harness.
pub fn harness_source() -> impl Strategy<Value = HarnessSource> {
    prop_oneof![
        (name(), declared_by()).prop_map(|(rule, project)| HarnessSource::Rule { rule, project }),
        name().prop_map(|template| HarnessSource::Template { template }),
        (name(), name()).prop_map(|(workflow, step)| HarnessSource::Workflow { workflow, step }),
        name().prop_map(|swarm| HarnessSource::Swarm { swarm }),
        Just(HarnessSource::Default {}),
        Just(HarnessSource::Fit {}),
        Just(HarnessSource::Parent {}),
        Just(HarnessSource::Kept {}),
    ]
}

/// Any source of a node.
pub fn node_source() -> impl Strategy<Value = NodeSource> {
    prop_oneof![
        (name(), name()).prop_map(|(workflow, step)| NodeSource::Workflow { workflow, step }),
        Just(NodeSource::Fit {}),
        Just(NodeSource::Parent {}),
        Just(NodeSource::Kept {}),
        id(PersonId::new).prop_map(|person| NodeSource::Person { person }),
    ]
}

/// Any source of a workspace.
pub fn workspace_source() -> impl Strategy<Value = WorkspaceSource> {
    every()
}

/// Any reason of a chosen placement, whose sources other than the tier's may be `null`. A source
/// is named four times in five, so that each of its many values is drawn often.
pub fn reason() -> impl Strategy<Value = Reason> {
    fn named<T: Debug>(strategy: impl Strategy<Value = T>) -> impl Strategy<Value = Option<T>> {
        proptest::option::weighted(0.8, strategy)
    }
    (
        named(harness_source()),
        tier_source(),
        proptest::option::of(every()),
        named(account_source()),
        named(node_source()),
        named(workspace_source()),
    )
        .prop_map(
            |(harness, tier, downgraded_from, account, node, workspace)| Reason {
                harness,
                tier,
                downgraded_from,
                account,
                node,
                workspace,
            },
        )
}

/// The fields of a placement of either kind, which may break the rules of a chosen one.
pub fn any_placement_fields() -> impl Strategy<Value = PlacementFields> {
    let place = || (name(), id(NodeId::new), id(WorkspaceId::new));
    let account = || proptest::option::of(account_ref());
    let model_and_effort = (dial(), proptest::option::of(dial()));
    let chosen = (place(), every(), model_and_effort, account(), reason()).prop_map(
        |((harness, node, workspace), tier, (model, effort), account, reason)| {
            PlacementFields::Chosen {
                harness,
                node,
                workspace,
                tier,
                model,
                effort,
                account,
                reason,
            }
        },
    );
    let dials = (proptest::option::of(dial()), proptest::option::of(dial()));
    let observed = (place(), dials, account()).prop_map(
        |((harness, node, workspace), (model, effort), account)| PlacementFields::Observed {
            harness,
            node,
            workspace,
            model,
            effort,
            account,
        },
    );
    prop_oneof![chosen, observed]
}

/// The fields of a session, which may break its rules. Its placement keeps its own.
pub fn any_session_fields() -> impl Strategy<Value = SessionFields> {
    let placement = placement();
    let end = (timestamp(), every()).prop_map(|(at, cause)| SessionEnd { at, cause });
    let who = (id(SessionId::new), id(AgentId::new), 1..4_u32);
    let rest = (proptest::option::of(external_id()), timestamp());
    (
        who,
        proptest::option::of(every()),
        placement,
        rest,
        proptest::option::of(end),
    )
        .prop_map(
            |((id, agent, ordinal), rotation, placement, (harness_id, started_at), end)| {
                SessionFields {
                    id,
                    agent,
                    generation: Generation::new(ordinal).unwrap(),
                    rotation,
                    placement,
                    harness_id,
                    started_at,
                    end,
                }
            },
        )
}

/// The property tests refuse a setting of proptest from the environment, by its name in any case,
/// and take every other variable as it is.
#[test]
fn a_setting_of_proptest_in_the_environment_is_refused() {
    let names = |names: &[&str]| -> Vec<std::ffi::OsString> {
        names.iter().map(std::ffi::OsString::from).collect()
    };
    let none = names(&["PATH", "HIVE_GOLDEN", "PROPTEST", "NOT_PROPTEST_CASES"]);
    assert_eq!(proptest_settings(none), Vec::<String>::new());
    let some = names(&["PROPTEST_MAX_GLOBAL_REJECTS", "PATH", "proptest_cases"]);
    assert_eq!(
        proptest_settings(some),
        ["PROPTEST_MAX_GLOBAL_REJECTS", "proptest_cases"]
    );
}
