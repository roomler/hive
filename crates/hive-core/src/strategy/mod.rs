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
    AccountFingerprint, AccountId, AgentId, ExternalId, NodeId, PersonId, ProjectId, RANDOM_BYTES,
    ReportedName, RunId, SessionId, WorkspaceId,
};
use crate::placement::{
    AccountRef, AccountSource, DialSetting, Placement, PlacementFields, Reason, TierSource,
};
use crate::spine::{
    AgentEnd, AgentFields, AgentRole, Generation, ProjectFields, RunEnd, RunFields, SessionEnd,
    SessionFields, Shape,
};
use crate::time::Timestamp;

mod account;
mod body;
mod cost;
mod decider;
mod finding;
mod needs;
mod plan;
mod task;

pub use account::*;
pub use body::*;
pub use cost::*;
pub use decider::*;
pub use finding::*;
pub use needs::*;
pub use plan::*;
pub use task::*;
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

/// Any actor.
pub fn actor() -> impl Strategy<Value = Actor> {
    prop_oneof![
        id(PersonId::new).prop_map(|person| Actor::Person { person }),
        id(AgentId::new).prop_map(|agent| Actor::Agent { agent }),
        name().prop_map(|schedule| Actor::Schedule { schedule }),
        name().prop_map(|rule| Actor::Rule { rule }),
    ]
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
    const UNKNOWN: &str = "\u{0}";
    let as_text = T::deserialize(StrDeserializer::<Probe>::new(UNKNOWN));
    let as_kind = || {
        T::deserialize(MapDeserializer::<_, Probe>::new(
            [("kind", UNKNOWN)].into_iter(),
        ))
    };
    match (as_text, as_kind()) {
        (Err(Probe(Some(names))), _) | (_, Err(Probe(Some(names)))) => {
            names.iter().copied().collect()
        }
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

/// The fields of a run, which may break its rules.
pub fn any_run_fields() -> impl Strategy<Value = RunFields> {
    let end = (timestamp(), every()).prop_map(|(at, outcome)| RunEnd { at, outcome });
    let start = (
        id_and_parent(RunId::new),
        id(ProjectId::new),
        name(),
        every(),
        actor(),
    );
    let rest = (shape(), proptest::option::of(external_id()), timestamp());
    (start, rest, proptest::option::of(end)).prop_map(
        |(((id, parent), project, name, trigger, started_by), (shape, ticket, started_at), end)| {
            RunFields {
                id,
                project,
                name,
                trigger,
                parent,
                started_by,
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
    let step = proptest::option::of(name());
    let role = proptest::option::of(agent_role());
    let end = (timestamp(), every()).prop_map(|(at, outcome)| AgentEnd { at, outcome });
    let rest = (step, role, every(), proptest::option::of(end));
    (who, rest).prop_map(
        |(((id, parent), run, name), (step, role, hosting, end))| AgentFields {
            id,
            run,
            parent,
            step,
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
        "[0-9a-f]{8,64}".prop_map(|text| AccountRef::Fingerprint {
            fingerprint: AccountFingerprint::try_from(text).unwrap(),
        }),
    ]
}

/// Any source of a tier.
pub fn tier_source() -> impl Strategy<Value = TierSource> {
    prop_oneof![
        name().prop_map(|rule| TierSource::Rule { rule }),
        name().prop_map(|role| TierSource::Role { role }),
        name().prop_map(|template| TierSource::Template { template }),
        (name(), name()).prop_map(|(workflow, step)| TierSource::Workflow { workflow, step }),
        Just(TierSource::Default {}),
        name().prop_map(|rule| TierSource::Escalation { rule }),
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

/// The fields of a placement of either kind, which may break the rules of a chosen one.
pub fn any_placement_fields() -> impl Strategy<Value = PlacementFields> {
    let place = || (name(), id(NodeId::new), id(WorkspaceId::new));
    let account = || proptest::option::of(account_ref());
    let model_and_effort = (dial(), proptest::option::of(dial()));
    let reason = (
        tier_source(),
        proptest::option::of(every()),
        account_source(),
    );
    let chosen = (place(), every(), model_and_effort, account(), reason).prop_map(
        |((harness, node, workspace), tier, (model, effort), account, reason)| {
            let (tier_source, downgraded_from, account_source) = reason;
            PlacementFields::Chosen {
                harness,
                node,
                workspace,
                tier,
                model,
                effort,
                account,
                reason: Reason {
                    tier: tier_source,
                    downgraded_from,
                    account: account_source,
                },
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
    let placement = any_placement_fields().prop_filter_map("a placement breaks a rule", |fields| {
        Placement::new(fields).ok()
    });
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
