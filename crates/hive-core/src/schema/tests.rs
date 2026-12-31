//! The tests of the exported schema: the file, the rules that hold over every object and every
//! text of it, and the schemas written by hand held to their types both ways.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use proptest::prelude::*;
use proptest::strategy::ValueTree;
use proptest::test_runner::TestRunner;
use regex::Regex;
use serde::de::DeserializeOwned;

use super::*;
use crate::account::Share;
use crate::body::BodyRef;
use crate::cost::{CacheLifetime, Count, Money};
use crate::event::artifact::{ArtifactKindName, WorkspacePath};
use crate::event::import::{Head, Resume};
use crate::event::log::LossMark;
use crate::event::model_request::{Attempt, Status};
use crate::event::schedule::OutputName;
use crate::event::session::TextHash;
use crate::event::steer::HomeMark;
use crate::event::template::Point;
use crate::event::tool::ToolClass;
use crate::event::workspace::Folder;
use crate::finding::{FindingId, MeasureName, ProposalId};
use crate::handle::{Handle, PatternName};
use crate::id::{
    AccountFingerprint, AccountId, ExternalId, LoopId, PersonId, ProfileKey, ProjectId,
    ReportedName, StepId, TimerId, WorkspaceId,
};
use crate::name::{
    AgentName, HarnessName, JobName, LandscapeName, RoleName, RuleName, RunName, ScheduleName,
    SwarmName, TemplateName, TimerKey, WorkflowName, WorkflowStepName,
};
use crate::needs::NeedsYouId;
use crate::placement::{AccountRef, DialSetting};
use crate::plan::{ConnectorName, InputName};
use crate::spine::Generation;
use crate::strategy::{
    account_ref, body_ref, config, dial, event_id, external_id, folder, handle, home_mark, id,
    import_resume, loss_mark, name, profile_key, reported_name, reported_text, runner_of, source,
    text_hash, timestamp, tool_class, transcript_head,
};
use crate::task::{ChecklistItemId, TaskId};
use crate::time::Duration;

/// The file that holds the exported schema.
fn schema_file() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("schema/event.schema.json")
}

/// The text of the exported schema, as the file holds it.
fn schema_text() -> String {
    let mut text = serde_json::to_string_pretty(&event()).unwrap();
    text.push('\n');
    text
}

/// The file of the exported schema is the schema of the types. It is derived, so with
/// `HIVE_GOLDEN=add`, under `cargo test` as every adding runs, the test writes it anew, freely.
#[test]
fn the_exported_schema_is_the_schema_of_the_types() {
    let text = schema_text();
    if crate::event::golden::adding() {
        std::fs::write(schema_file(), &text).unwrap();
    }
    let file = std::fs::read_to_string(schema_file()).unwrap_or_default();
    assert!(
        file == text,
        "crates/hive-core/schema/event.schema.json is not the schema of the types: run {} to write it anew",
        crate::event::golden::ADD
    );
}

/// Every schema under `$defs`, where the types are, with its path.
fn every_defined_schema(root: &Value) -> Vec<(String, &Value)> {
    every_schema(root)
        .into_iter()
        .filter(|(path, _)| path.starts_with("/$defs/"))
        .collect()
}

/// Every type under `$defs` says what it is: its schema has a description, from the doc comment of
/// the type or from its schema written by hand. A reader of the exported schema alone learns from
/// it what a value means. The check names every type without one, not only the first.
#[test]
fn every_defined_type_has_a_description() {
    let root = event().to_value();
    let breaches: Vec<&String> = root["$defs"]
        .as_object()
        .expect("the schema defines its types")
        .iter()
        .filter(|(_, schema)| {
            schema["description"]
                .as_str()
                .is_none_or(|text| text.trim().is_empty())
        })
        .map(|(name, _)| name)
        .collect();
    assert!(
        breaches.is_empty(),
        "types of crates/hive-core/schema/event.schema.json without a description: {breaches:?}. Give each type a doc comment, or, where its schema is written by hand, a description in its JsonSchema impl, as Count has in src/cost/mod.rs"
    );
}

/// Every object of the data of every kind refuses a field it does not know: each schema of an
/// object under `$defs` says `"additionalProperties": false`. The envelope at the root is the one
/// object that admits more, because a reader keeps a field of the envelope that a later build
/// adds. The check names every object that breaks the rule, not only the first.
#[test]
fn every_object_of_the_data_refuses_an_unknown_field() {
    let root = event().to_value();
    let breaches: Vec<String> = every_defined_schema(&root)
        .into_iter()
        .filter(|(_, schema)| {
            (is_of_type(schema, "object") || schema.get("properties").is_some())
                && schema["additionalProperties"] != Value::Bool(false)
        })
        .map(|(path, _)| path)
        .collect();
    assert!(
        breaches.is_empty(),
        "objects that admit an unknown field: {breaches:#?}"
    );
    let objects = every_defined_schema(&root)
        .into_iter()
        .filter(|(_, schema)| is_of_type(schema, "object"))
        .count();
    assert!(objects > 100, "{objects} objects");
}

/// Every text of every kind is bounded: one of a list of values, or held by a pattern and a
/// greatest length. So no field for prose can come in unseen: a new text field without a type
/// that bounds it fails here. The check names every text that breaks the rule, not only the first.
#[test]
fn every_text_is_bounded_by_a_list_or_by_a_pattern_and_a_length() {
    let root = event().to_value();
    let mut texts = 0;
    let breaches: Vec<String> = every_schema(&root)
        .into_iter()
        .filter(|(_, schema)| is_of_type(schema, "string"))
        .inspect(|_| texts += 1)
        .filter(|(_, schema)| {
            let listed = schema.get("const").is_some() || schema.get("enum").is_some();
            let held = schema.get("pattern").is_some() && schema["maxLength"].is_u64();
            !listed && !held
        })
        .map(|(path, _)| path)
        .collect();
    assert!(breaches.is_empty(), "texts without a bound: {breaches:#?}");
    assert!(texts > 100, "{texts} texts");
}

/// Every whole number of every kind is bounded: a constant, or a lowest and a highest value with
/// the highest no more than 2^53 - 1, so that every reader holds it exactly. No number is a
/// fraction. So a new whole number without a type that bounds it fails here, and the reader holds
/// the same bounds by `every_whole_number_of_the_schema_is_bounded_where_the_reader_bounds_it`.
/// The check names every number that breaks the rule, not only the first.
#[test]
fn every_whole_number_is_a_constant_or_bounded_below_and_above() {
    let root = event().to_value();
    let mut numbers = 0;
    let mut breaches: Vec<String> = every_schema(&root)
        .into_iter()
        .filter(|(_, schema)| is_of_type(schema, "integer") || is_of_type(schema, "number"))
        .inspect(|_| numbers += 1)
        .filter(|(_, schema)| {
            let below_zero = schema["minimum"].as_i64().is_some_and(|least| least < 0);
            is_of_type(schema, "number") || below_zero
        })
        .map(|(path, _)| format!("{path}: a fraction or a number below 0"))
        .collect();
    breaches.extend(
        faults(&root)
            .into_iter()
            .filter(|fault| fault.contains(": a whole number ")),
    );
    assert!(
        breaches.is_empty(),
        "numbers without both bounds. Give each field a number type of the crate that states its bounds, or a schema with both bounds: {breaches:#?}"
    );
    assert!(numbers > 20, "{numbers} numbers");
}

/// The exported schema keeps every rule of the schemas of the contract, as [`faults`] names them:
/// its whole numbers, its formats and its patterns.
#[test]
fn the_exported_schema_keeps_the_rules_of_the_contract() {
    let found = faults(&event().to_value());
    assert!(found.is_empty(), "{found:#?}");
}

/// The settings of the contract give the schema of an event that [`event`] gives, and another
/// crate that makes the schema of a type of its own with them gets its widths bounded and no
/// format of a width.
#[test]
fn the_settings_of_the_contract_give_the_schema_of_an_event() {
    let made = settings().into_generator().into_root_schema_for::<Event>();
    assert_eq!(made, event());
    #[derive(JsonSchema)]
    #[expect(dead_code, reason = "a type for its schema alone")]
    struct Other {
        small: u32,
        large: u64,
    }
    let other = settings().into_generator().into_root_schema_for::<Other>();
    let other = other.to_value();
    assert_eq!(other["properties"]["small"]["maximum"], u32::MAX);
    assert!(other["properties"]["small"].get("format").is_none());
    let found = faults(&other);
    assert_eq!(found.len(), 1, "{found:#?}");
    assert!(found[0].starts_with("/properties/large: "), "{found:#?}");
}

/// [`faults`] names every place of a schema that breaks one of its rules, by its JSON pointer,
/// and none that keeps them: a whole number without a highest value or past 2^53 - 1, a format of
/// a width, a class that needs a table of Unicode properties and a character beyond ASCII in a
/// pattern, one of them below a `not`.
#[test]
fn every_fault_of_a_schema_is_named_with_its_place() {
    let schema = json!({
        "type": "object",
        "properties": {
            "open": { "type": "integer", "minimum": 0 },
            "far": { "type": "integer", "minimum": 0, "maximum": crate::cost::MAX_EXACT + 1 },
            "low": { "type": ["integer", "null"], "minimum": -9_007_199_254_740_992_i64, "maximum": 0 },
            "width": { "type": "integer", "format": "uint32", "minimum": 0, "maximum": 1 },
            "digits": { "type": "string", "pattern": "^\\d+$" },
            "wide": { "type": "string", "pattern": "^a$", "not": { "pattern": "^é$" } },
            "fine": { "type": "integer", "minimum": 0, "maximum": crate::cost::MAX_EXACT },
            "constant": { "type": "integer", "const": 3 },
            "slash": { "type": "string", "pattern": "^\\\\d\\u{e9}$", "format": "uuid" },
        },
        "$defs": { "a/b": { "type": "integer" } },
    });
    let found = faults(&schema);
    let places: BTreeSet<&str> = found
        .iter()
        .map(|fault| fault.split_once(": ").expect("a place").0)
        .collect();
    let expected: BTreeSet<&str> = [
        "/properties/open",
        "/properties/far",
        "/properties/low",
        "/properties/width",
        "/properties/digits",
        "/properties/wide/not",
        "/$defs/a~1b",
    ]
    .into_iter()
    .collect();
    assert_eq!(places, expected, "{found:#?}");
    assert_eq!(found.len(), expected.len(), "{found:#?}");
}

/// A schema written by hand, compiled to check a text against it as a reader would.
struct TextSchema {
    pattern: Regex,
    except: Option<Regex>,
    min: usize,
    max: usize,
}

impl TextSchema {
    fn of(schema: &Schema) -> Self {
        let value = schema.as_value();
        assert_eq!(value["type"], "string", "{value}");
        let regex = |text: &Value| Regex::new(text.as_str().expect("a pattern")).unwrap();
        let length = |name: &str| usize::try_from(value[name].as_u64().expect(name)).unwrap();
        Self {
            pattern: regex(&value["pattern"]),
            except: value.get("not").map(|not| regex(&not["pattern"])),
            min: length("minLength"),
            max: length("maxLength"),
        }
    }

    /// Whether the text keeps the schema. Lengths count characters, as JSON Schema does.
    fn takes(&self, text: &str) -> bool {
        let length = text.chars().count();
        self.pattern.is_match(text)
            && !self
                .except
                .as_ref()
                .is_some_and(|except| except.is_match(text))
            && (self.min..=self.max).contains(&length)
    }

    /// The texts that the pattern makes. Every pattern is anchored at both ends, which proptest
    /// does not make, so the anchors are taken off first.
    fn made(&self) -> BoxedStrategy<String> {
        let pattern = self.pattern.as_str();
        let inner = pattern
            .strip_prefix('^')
            .and_then(|rest| rest.strip_suffix('$'))
            .expect("a pattern anchored at both ends");
        proptest::string::string_regex(inner).unwrap().boxed()
    }
}

/// Whether a type reads a text as a value.
fn reads<T: DeserializeOwned>(text: &str) -> bool {
    serde_json::from_value::<T>(Value::from(text)).is_ok()
}

/// Characters that break a rule of some text, to change a text with.
const TRICKY: &[char] = &[
    'a', 'z', 'A', '0', '9', '-', '_', '.', ':', '/', '\\', ' ', '%', '!', '~', '\n', '\t', 'é',
    'я', '\u{85}', '\u{a0}', '\u{200d}', '\u{fe0f}', '\u{e000}', '🦀',
];

/// A text, now and then changed at one place: a character put in, taken out or replaced.
fn changed(texts: BoxedStrategy<String>) -> BoxedStrategy<String> {
    let change = (
        0..4_usize,
        any::<prop::sample::Index>(),
        prop::sample::select(TRICKY),
    );
    (texts, change)
        .prop_map(|(text, (how, at, c))| {
            let mut chars: Vec<char> = text.chars().collect();
            let place = at.index(chars.len() + 1);
            match how {
                1 => chars.insert(place, c),
                2 if place < chars.len() => {
                    chars.remove(place);
                }
                3 if place < chars.len() => chars[place] = c,
                _ => {}
            }
            chars.into_iter().collect()
        })
        .boxed()
}

/// A schema of a text written by hand, the type it is written for, texts of the type's own, and
/// the texts at its edges: the shortest and the longest that it takes, and others beside them
/// where its pattern has a corner, such as a reserved name or the last day of February.
struct Leaf {
    name: String,
    schema: Schema,
    reads: fn(&str) -> bool,
    values: BoxedStrategy<String>,
    edges: Vec<String>,
}

/// The schema that a type gives itself.
fn schema_of<T: JsonSchema>() -> Schema {
    T::json_schema(&mut SchemaSettings::draft2020_12().into_generator())
}

fn leaf<T: JsonSchema + DeserializeOwned>(
    values: impl Strategy<Value = String> + 'static,
    edges: &[&str],
) -> Leaf {
    Leaf {
        name: T::schema_name().into_owned(),
        schema: schema_of::<T>(),
        reads: reads::<T>,
        values: values.boxed(),
        edges: edges.iter().map(|edge| (*edge).to_owned()).collect(),
    }
}

impl Leaf {
    /// The leaf with more texts at its edges, such as those too long to write out.
    fn and(mut self, more: impl IntoIterator<Item = String>) -> Self {
        self.edges.extend(more);
        self
    }
}

/// Any path that a workspace could hold, from characters of every kind.
fn workspace_path() -> impl Strategy<Value = String> {
    let c = prop_oneof![
        any::<char>(),
        prop::sample::select(vec!['a', '.', '-', ' ', 'é', '中']),
    ]
    .prop_filter("a character of a segment", |c| {
        !c.is_control() && !matches!(c, '/' | ':' | '\\')
    });
    let segment = proptest::collection::vec(c, 1..8).prop_map(String::from_iter);
    proptest::collection::vec(segment, 1..5).prop_filter_map("a segment . or ..", |segments| {
        WorkspacePath::try_from(segments.join("/"))
            .ok()
            .map(String::from)
    })
}

/// The edges of every id: the least made id, the greatest, a derived one, and one past each
/// corner of the time, the version and the variant.
const ID_EDGES: &[&str] = &[
    "00000000-0000-7000-8000-000000000000",
    "e677d21f-dbff-7fff-bfff-ffffffffffff",
    "ffffffff-ffff-8fff-bfff-ffffffffffff",
    "e677d21f-dc00-7000-8000-000000000000",
    "00000000-0000-6000-8000-000000000000",
    "00000000-0000-9000-8000-000000000000",
    "00000000-0000-7000-7fff-000000000000",
    "00000000-0000-7000-c000-000000000000",
    "00000000-0000-7000-8000-00000000000",
];

/// Ids with one character too few or too many in one group of one branch of the pattern of an id,
/// each a branch of the time of a made id or the derived id, so that every bound of a repetition
/// in that pattern is pinned by an edge text.
const ID_GROUP_EDGES: &[&str] = &[
    "0000000-0000-7000-8000-000000000000",
    "0000000-0000-8000-8000-000000000000",
    "00000000-000-7000-8000-000000000000",
    "00000000-000-8000-8000-000000000000",
    "00000000-0000-700-8000-000000000000",
    "00000000-0000-7000-800-000000000000",
    "00000000-0000-7000-8000-0000000000000",
    "00000000-0000-7000-80000-000000000000",
    "00000000-0000-70000-8000-000000000000",
    "00000000-0000-800-8000-000000000000",
    "00000000-0000-80000-8000-000000000000",
    "00000000-00000-7000-8000-000000000000",
    "00000000-00000-8000-8000-000000000000",
    "000000000-0000-7000-8000-000000000000",
    "000000000-0000-8000-8000-000000000000",
    "e000000-0000-7000-8000-000000000000",
    "e0000000-000-7000-8000-000000000000",
    "e0000000-00000-7000-8000-000000000000",
    "e00000000-0000-7000-8000-000000000000",
    "e600000-0000-7000-8000-000000000000",
    "e6000000-000-7000-8000-000000000000",
    "e6000000-00000-7000-8000-000000000000",
    "e60000000-0000-7000-8000-000000000000",
    "e670000-0000-7000-8000-000000000000",
    "e6700000-000-7000-8000-000000000000",
    "e6700000-00000-7000-8000-000000000000",
    "e67000000-0000-7000-8000-000000000000",
    "e677000-0000-7000-8000-000000000000",
    "e6770000-000-7000-8000-000000000000",
    "e6770000-00000-7000-8000-000000000000",
    "e67700000-0000-7000-8000-000000000000",
    "e677d00-0000-7000-8000-000000000000",
    "e677d000-000-7000-8000-000000000000",
    "e677d000-00000-7000-8000-000000000000",
    "e677d0000-0000-7000-8000-000000000000",
    "e677d200-000-7000-8000-000000000000",
    "e677d200-00000-7000-8000-000000000000",
    "e677d210-000-7000-8000-000000000000",
    "e677d210-00000-7000-8000-000000000000",
    "e677d21f-000-7000-8000-000000000000",
    "e677d21f-00000-7000-8000-000000000000",
    "e677d21f-d00-7000-8000-000000000000",
    "e677d21f-d0000-7000-8000-000000000000",
];

/// The edges of every name: the shortest, the names that Windows reserves, and names beside them.
const NAME_EDGES: &[&str] = &[
    "a", "z", "0", "9", "-", "_", "con", "prn", "aux", "nul", "com0", "com9", "lpt0", "lpt9",
    "cons", "com", "com10", "lpt", "xcon", "nul-",
];

/// A text of `n` characters, each `c`.
fn times(c: char, n: usize) -> String {
    core::iter::repeat_n(c, n).collect()
}

/// The leaf of an id type, with a generator of made ids of that type.
fn id_leaf<T: JsonSchema + DeserializeOwned + core::fmt::Display + core::fmt::Debug + 'static>(
    make: fn(Timestamp, [u8; crate::id::RANDOM_BYTES]) -> T,
) -> Leaf {
    leaf::<T>(id(make).prop_map(|id| id.to_string()), ID_EDGES).and(id_group_edges())
}

/// The texts of [`ID_GROUP_EDGES`].
fn id_group_edges() -> impl Iterator<Item = String> {
    ID_GROUP_EDGES.iter().map(|text| (*text).to_owned())
}

/// The leaf of a name type.
fn name_leaf<T>() -> Leaf
where
    T: JsonSchema + DeserializeOwned + core::str::FromStr<Err: core::fmt::Debug>,
    T: core::fmt::Debug + Into<String> + 'static,
{
    leaf::<T>(name::<T>().prop_map(Into::into), NAME_EDGES).and([
        times('z', 64),
        times('z', 65),
        format!("a{}", times('-', 63)),
        format!("9{}", times('_', 63)),
    ])
}

/// Every type that writes the schema of its text by hand. Every bounded text of the exported
/// schema is one of them, by the name under which the schema defines it, and a type that is added
/// without its entry fails [`every_bounded_text_and_number_of_the_schema_is_a_listed_leaf`].
fn leaves() -> Vec<Leaf> {
    let segments = |n: usize| {
        format!(
            "{}/{}/{}/{}",
            times('a', 64),
            times('b', 64),
            times('c', 64),
            times('d', n)
        )
    };
    vec![
        leaf::<EventId>(event_id().prop_map(|id| id.to_string()), ID_EDGES).and(id_group_edges()),
        id_leaf(AccountId::new),
        id_leaf(AgentId::new),
        id_leaf(ChecklistItemId::new),
        id_leaf(FindingId::new),
        id_leaf(LoopId::new),
        id_leaf(NeedsYouId::new),
        id_leaf(NodeId::new),
        id_leaf(PersonId::new),
        id_leaf(ProjectId::new),
        id_leaf(ProposalId::new),
        id_leaf(RunId::new),
        id_leaf(SessionId::new),
        id_leaf(StepId::new),
        id_leaf(TaskId::new),
        id_leaf(TimerId::new),
        id_leaf(TurnId::new),
        id_leaf(WorkspaceId::new),
        name_leaf::<AgentName>(),
        name_leaf::<ArtifactKindName>(),
        name_leaf::<ConnectorName>(),
        name_leaf::<HarnessName>(),
        name_leaf::<InputName>(),
        name_leaf::<JobName>(),
        name_leaf::<LandscapeName>(),
        name_leaf::<MeasureName>(),
        name_leaf::<OutputName>(),
        name_leaf::<PatternName>(),
        name_leaf::<RoleName>(),
        name_leaf::<RuleName>(),
        name_leaf::<RunName>(),
        name_leaf::<ScheduleName>(),
        name_leaf::<SwarmName>(),
        name_leaf::<TemplateName>(),
        name_leaf::<TimerKey>(),
        name_leaf::<WorkflowName>(),
        name_leaf::<WorkflowStepName>(),
        leaf::<ExternalId>(
            external_id().prop_map(String::from),
            &["!", "~", " ", "a b", ""],
        )
        .and([times('~', 256), times('!', 256), times('~', 257)]),
        leaf::<ReportedName>(
            prop_oneof![
                reported_name().prop_map(String::from),
                reported_text().prop_filter_map("an empty name", |text| {
                    ReportedName::from_reported(&text).map(String::from)
                }),
            ],
            &["a", "a b", "é", " a", "a ", "a  b", "\u{a0}", "\u{a1}"],
        )
        .and([
            times('a', 128),
            times('🦀', 128),
            format!("{} b", times('a', 125)),
        ]),
        leaf::<AccountFingerprint>(
            account_ref().prop_filter_map("a listed account", |account| match account {
                AccountRef::Fingerprint { fingerprint } => Some(String::from(fingerprint)),
                AccountRef::Listed { .. } => None,
            }),
            &[
                "0000000000000000",
                "0123456789abcdef",
                "00000000",
                "000000000000000",
                "000000000000000g",
                "A000000000000000",
            ],
        )
        .and([
            times('f', 15),
            times('f', 16),
            times('f', 17),
            times('f', 64),
        ]),
        leaf::<ProfileKey>(
            profile_key().prop_map(String::from),
            &[
                "0000000000000000",
                "0123456789abcdef",
                "00000000",
                "000000000000000",
                "000000000000000g",
                "A000000000000000",
            ],
        )
        .and([
            times('f', 15),
            times('f', 16),
            times('f', 17),
            times('f', 64),
        ]),
        leaf::<Head>(
            transcript_head().prop_map(String::from),
            &[
                "0000000000000000",
                "0123456789abcdef",
                "00000000",
                "000000000000000",
                "000000000000000g",
                "A000000000000000",
            ],
        )
        .and([
            times('f', 15),
            times('f', 16),
            times('f', 17),
            times('f', 64),
        ]),
        leaf::<HomeMark>(
            home_mark().prop_map(String::from),
            &[
                "sha256:9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08",
                "sha256:9F86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08",
                "sha256:9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a0",
                "sha256:9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a080",
                "sha256:gf86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08",
                "sha512:9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08",
                "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08",
                "sha256:",
                "",
            ],
        ),
        leaf::<LossMark>(
            loss_mark().prop_map(String::from),
            &[
                "sha256:9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08",
                "sha256:9F86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08",
                "sha256:9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a0",
                "sha256:9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a080",
                "sha512:9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08",
                "sha256:",
                "",
            ],
        ),
        leaf::<TextHash>(
            text_hash().prop_map(String::from),
            &[
                "sha256:9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08",
                "sha256:9F86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08",
                "sha256:9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a0",
                "sha256:9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a080",
                "sha256:gf86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08",
                "sha512:9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08",
                "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08",
                "sha256:",
                "",
            ],
        ),
        leaf::<Resume>(
            import_resume().prop_map(String::from),
            &[
                "a", "Z", "0", "-", "_", ".", ":", "=", ",", "v1:l=1", "", " ", "a b", "/", "\\",
                "~", "é", "a;b",
            ],
        )
        .and([times('v', Resume::MOST), times('v', Resume::MOST + 1)]),
        leaf::<Timestamp>(
            timestamp().prop_map(String::from),
            &[
                "1970-01-01T00:00:00.000Z",
                "9999-12-31T23:59:59.999Z",
                "1969-12-31T23:59:59.999Z",
                "1972-02-29T00:00:00.000Z",
                "1973-02-29T00:00:00.000Z",
                "2000-02-29T00:00:00.000Z",
                "2100-02-29T00:00:00.000Z",
                "2400-02-29T00:00:00.000Z",
                "2026-02-28T00:00:00.000Z",
                "2026-04-30T00:00:00.000Z",
                "2026-04-31T00:00:00.000Z",
                "2026-12-31T23:59:60.000Z",
                "2026-12-31T24:00:00.000Z",
                "2026-12-31T23:59:59.999+00:00",
                "202-12-31T23:59:59.999Z",
                "20260-12-31T23:59:59.999Z",
                "2026-12-31T23:59:59.99Z",
                "2026-12-31T23:59:59.9999Z",
            ],
        ),
        leaf::<BodyRef>(
            body_ref().prop_map(String::from),
            &[
                "a:00000000000000000000000000000000",
                "a:0000000000000000000000000000000",
                "sha256:0000000000000000000000000000000000000000000000000000000000000000",
                "sha256:00000000000000000000000000000000000000000000000000000000000000",
                "sha256:000000000000000000000000000000000000000000000000000000000000000000",
            ],
        )
        .and([
            format!("z{}:{}", times('9', 15), times('f', 128)),
            format!("z{}:{}", times('9', 16), times('f', 32)),
            format!("a:{}", times('0', 30)),
            format!("a:{}", times('0', 33)),
            format!("a:{}", times('0', 130)),
        ]),
        leaf::<Handle>(
            handle().prop_map(String::from),
            &[
                "vault:a",
                "vault:con",
                "vault:a/con",
                "vault:con/a",
                "vault:a/",
                "vault:/a",
                "vault:",
            ],
        )
        .and([
            format!("vault:{}", segments(55)),
            format!("vault:{}", times('z', 65)),
            format!("vault:a/{}", times('z', 64)),
            format!("vault:a/{}", times('z', 65)),
        ]),
        leaf::<DialSetting>(
            prop_oneof![
                dial().prop_map(String::from),
                reported_text().prop_filter_map("an empty setting", |text| {
                    DialSetting::from_reported(&text).ok().map(String::from)
                }),
            ],
            &["!", "~", " ", "a b", ""],
        )
        .and([times('~', 128), times('~', 129)]),
        leaf::<KindName>(
            prop::sample::select(Data::KINDS).prop_map(str::to_owned),
            &["a.b", "z.z9_", "a.", ".a", "a.b.c", "0.a", "a.0"],
        )
        .and([format!("{}.{}", times('a', 31), times('b', 32))]),
        leaf::<Point>(
            prop::sample::select(Data::KINDS).prop_map(str::to_owned),
            &["a.b", "z.z9_", "a.", ".a", "a.b.c", "0.a", "a.0"],
        )
        .and([format!("{}.{}", times('a', 31), times('b', 32))]),
        leaf::<ToolClass>(
            tool_class().prop_map(String::from),
            &[
                "read",
                "write",
                "execute",
                "network",
                "browser",
                "delegate",
                "connector:a",
                "connector:con",
                "connector:",
                "reads",
                "rea",
            ],
        )
        .and([
            format!("connector:{}", times('z', 64)),
            format!("connector:{}", times('z', 65)),
        ]),
        leaf::<WorkspacePath>(
            workspace_path(),
            &[
                "a", ".a", "a.", "a/b", ".", "..", "a/..", "./a", "a//b", "/a", "a/", "c:a",
            ],
        )
        .and([times('a', 1024), times('é', 1024)]),
        leaf::<Folder>(
            folder().prop_map(String::from),
            &[
                "a",
                "/",
                "C:\\",
                " ",
                "\n",
                "\u{1}",
                "\u{10ffff}",
                "",
                "\u{0}",
                "a\u{0}",
            ],
        )
        .and([times('a', Folder::MOST), times('🦀', Folder::MOST)]),
        leaf::<Source>(
            source().prop_map(String::from),
            &["a", "z", "a9_", "0a", "_a"],
        )
        .and([times('z', 64)]),
    ]
}

/// Every schema of a text written by hand says what its type reads, both ways: of the texts that
/// the pattern makes and the texts of the type's own generator, each now and then changed at one
/// place, the schema takes exactly those that the type reads. So every text that the pattern makes
/// within its bounds is read by the type, and every value of the type keeps the pattern and the
/// bounds. The check names every text on which the two differ, not only the first.
#[test]
fn every_schema_written_by_hand_says_what_its_type_reads() {
    let mut breaches = Vec::new();
    for leaf in leaves() {
        let schema = TextSchema::of(&leaf.schema);
        let texts = changed(prop_oneof![leaf.values.clone(), schema.made()].boxed());
        let mut runner = runner_of(&leaf.name);
        let mut read_count = 0;
        for _ in 0..256 {
            let text = texts.new_tree(&mut runner).unwrap().current();
            let (takes, read) = (schema.takes(&text), (leaf.reads)(&text));
            read_count += usize::from(read);
            if takes != read {
                breaches.push(format!(
                    "{}: {text:?} schema {takes}, type {read}. Make the pattern and the bounds of the schema of the type take what its reader takes and no more",
                    leaf.name
                ));
            }
        }
        assert!(read_count > 32, "{}: {read_count} of 256 read", leaf.name);
        let mut runner = runner_of(&leaf.name);
        for _ in 0..128 {
            let text = leaf.values.new_tree(&mut runner).unwrap().current();
            if !schema.takes(&text) {
                breaches.push(format!(
                    "{}: {text:?} of the type, not of the schema. Make the pattern and the bounds of the schema take every value of the type",
                    leaf.name
                ));
            }
        }
    }
    assert!(breaches.is_empty(), "{breaches:#?}");
}

/// The ranges of every class of a pattern, `[...]` and `[^...]`, as the patterns of this crate
/// write them: characters, escaped characters and `\u{...}`, single or as a range.
fn classes(pattern: &str) -> Vec<Vec<(char, char)>> {
    let chars: Vec<char> = pattern.chars().collect();
    let mut classes = Vec::new();
    let mut at = 0;
    // One character of a class at `at`, and the place after it.
    let one = |at: usize| -> (char, usize) {
        if chars[at] != '\\' {
            return (chars[at], at + 1);
        }
        if chars[at + 1] == 'u' && chars.get(at + 2) == Some(&'{') {
            let end = (at + 3..chars.len())
                .find(|&end| chars[end] == '}')
                .expect("a closed \\u{...}");
            let hex: String = chars[at + 3..end].iter().collect();
            let code = u32::from_str_radix(&hex, 16).expect("a code point in hex");
            return (char::from_u32(code).expect("a character"), end + 1);
        }
        (chars[at + 1], at + 2)
    };
    while at < chars.len() {
        match chars[at] {
            '\\' => at += 2,
            '[' => {
                at += 1;
                if chars[at] == '^' {
                    at += 1;
                }
                let mut ranges = Vec::new();
                while chars[at] != ']' {
                    let (low, next) = one(at);
                    at = next;
                    if chars[at] == '-' && chars[at + 1] != ']' {
                        let (high, next) = one(at + 1);
                        ranges.push((low, high));
                        at = next;
                    } else {
                        ranges.push((low, low));
                    }
                }
                classes.push(ranges);
                at += 1;
            }
            _ => at += 1,
        }
    }
    classes
}

/// The character before and after a character, where there is one. Before the first surrogate
/// comes the last character below them, and after the last surrogate the first above them.
fn beside(c: char) -> [Option<char>; 2] {
    let code = u32::from(c);
    let before = match code {
        0 => None,
        0xe000 => Some('\u{d7ff}'),
        _ => char::from_u32(code - 1),
    };
    let after = match code {
        0xd7ff => Some('\u{e000}'),
        _ => char::from_u32(code + 1),
    };
    [before, after]
}

/// The characters at the edges of every class of a schema: the first and the last of each range,
/// and the character before and after each.
fn edge_characters(schema: &Value) -> BTreeSet<char> {
    let mut found = BTreeSet::new();
    let patterns = [&schema["pattern"], &schema["not"]["pattern"]];
    for pattern in patterns.into_iter().filter_map(Value::as_str) {
        for (low, high) in classes(pattern).into_iter().flatten() {
            found.extend([low, high]);
            found.extend(beside(low).into_iter().chain(beside(high)).flatten());
        }
    }
    found
}

/// The places of a text at which a character is put in its place: every place of a short text,
/// and the first three and the last three of a long one.
fn edge_places(length: usize) -> Vec<usize> {
    if length <= 64 {
        (0..length).collect()
    } else {
        (0..3).chain(length - 3..length).collect()
    }
}

/// Every schema of a text written by hand says what its type reads at its edges, with fixed texts
/// beside the random ones. Its edge texts hold the shortest and the longest that both take; one
/// shorter and one longer are made from them; and every character at an edge of every class of
/// its patterns, with the character before and after, is put at every place of each text that both
/// take. The check names every text on which the two differ, not only the first.
#[test]
fn every_schema_written_by_hand_says_what_its_type_reads_at_its_edges() {
    let mut breaches = Vec::new();
    for leaf in leaves() {
        let schema = TextSchema::of(&leaf.schema);
        let taken: Vec<&String> = leaf
            .edges
            .iter()
            .filter(|text| schema.takes(text) && (leaf.reads)(text))
            .collect();
        for length in [schema.min, schema.max] {
            if !taken.iter().any(|text| text.chars().count() == length) {
                breaches.push(format!(
                    "{}: no edge text of {length} characters that both take. Add one to the edge texts of the type in leaves()",
                    leaf.name
                ));
            }
        }
        let mut tried = leaf.edges.clone();
        let edge_characters = edge_characters(leaf.schema.as_value());
        for text in &taken {
            let chars: Vec<char> = text.chars().collect();
            if chars.len() == schema.min {
                tried.push(chars[..chars.len() - 1].iter().collect());
            }
            if chars.len() == schema.max {
                tried.push(chars.iter().chain(chars.last()).collect());
            }
            for place in edge_places(chars.len()) {
                for c in &edge_characters {
                    let mut changed = chars.clone();
                    changed[place] = *c;
                    tried.push(changed.into_iter().collect());
                }
            }
        }
        for text in tried {
            let (takes, read) = (schema.takes(&text), (leaf.reads)(&text));
            if takes != read {
                breaches.push(format!(
                    "{}: {text:?} schema {takes}, type {read}. Make the pattern and the bounds of the schema of the type take what its reader takes and no more",
                    leaf.name
                ));
            }
        }
    }
    assert!(breaches.is_empty(), "{breaches:#?}");
}

/// Every bound of a repetition in a pattern, outside its classes, and the pattern with that bound
/// one looser: a lower bound one less where it is above 0, and an upper bound one more. `+` has the
/// lower bound 1 and `?` the upper bound 1; `*` has none. Each comes with the words that name it.
fn looser_bounds(pattern: &str) -> Vec<(String, String)> {
    let bytes = pattern.as_bytes();
    let mut found = Vec::new();
    let looser = |start: usize, end: usize, with: String| {
        format!("{}{with}{}", &pattern[..start], &pattern[end..])
    };
    let mut at = 0;
    while at < bytes.len() {
        match bytes[at] {
            b'\\' if bytes.get(at + 1) == Some(&b'u') && bytes.get(at + 2) == Some(&b'{') => {
                at += pattern[at..].find('}').expect("a closed \\u{...}") + 1;
            }
            b'\\' => at += 2,
            b'[' => {
                at += 1;
                while bytes[at] != b']' {
                    at += if bytes[at] == b'\\' { 2 } else { 1 };
                }
                at += 1;
            }
            b'{' => {
                let end = at + pattern[at..].find('}').expect("a closed {...}") + 1;
                let inner = &pattern[at + 1..end - 1];
                let number = |text: &str| text.parse::<usize>().expect("a bound of a repetition");
                let (least, most) = match inner.split_once(',') {
                    Some((least, "")) => (number(least), None),
                    Some((least, most)) => (number(least), Some(number(most))),
                    None => (number(inner), Some(number(inner))),
                };
                let most_text = most.map_or(String::new(), |most| most.to_string());
                if least > 0 {
                    found.push((
                        format!("the lower bound of {{{inner}}} at {at}"),
                        looser(at, end, format!("{{{},{most_text}}}", least - 1)),
                    ));
                }
                if let Some(most) = most {
                    found.push((
                        format!("the upper bound of {{{inner}}} at {at}"),
                        looser(at, end, format!("{{{least},{}}}", most + 1)),
                    ));
                }
                at = end;
            }
            b'+' => {
                found.push((
                    format!("the lower bound of + at {at}"),
                    looser(at, at + 1, "*".to_owned()),
                ));
                at += 1;
            }
            b'?' if at > 0 && bytes[at - 1] != b'(' => {
                found.push((
                    format!("the upper bound of ? at {at}"),
                    looser(at, at + 1, "{0,2}".to_owned()),
                ));
                at += 1;
            }
            _ => at += 1,
        }
    }
    found
}

/// Every bound of a repetition in the pattern of every listed leaf is pinned by a fixed edge text:
/// the pattern with that bound one looser takes an edge text of the leaf that the pattern itself
/// refuses and the type refuses. So a bound widened by one fails the edge test and not only the
/// random texts. The pattern of what a leaf refuses beside it is not tried, since a bound of it made
/// looser refuses more. The check names every bound that no edge text pins.
#[test]
fn every_bound_of_the_pattern_of_a_leaf_is_pinned_by_an_edge_text() {
    let mut breaches = Vec::new();
    let mut bounds = 0;
    for leaf in leaves() {
        let pattern = leaf.schema.as_value()["pattern"]
            .as_str()
            .expect("a pattern");
        let itself = Regex::new(pattern).unwrap();
        for (bound, looser) in looser_bounds(pattern) {
            bounds += 1;
            let looser = Regex::new(&looser).unwrap();
            let pinned = leaf
                .edges
                .iter()
                .any(|text| looser.is_match(text) && !itself.is_match(text) && !(leaf.reads)(text));
            if !pinned {
                breaches.push(format!(
                    "{}: {bound} of its pattern is pinned by no edge text. Add an edge text that the pattern with that bound one looser takes and the type refuses",
                    leaf.name
                ));
            }
        }
    }
    assert!(breaches.is_empty(), "{breaches:#?}");
    assert!(bounds > 100, "{bounds} bounds");
}

/// A schema of a whole number written by hand, and the type it is written for.
struct Number {
    name: String,
    schema: Schema,
    reads: fn(&Value) -> bool,
}

fn number<T: JsonSchema + DeserializeOwned>() -> Number {
    Number {
        name: T::schema_name().into_owned(),
        schema: schema_of::<T>(),
        reads: |n| serde_json::from_value::<T>(n.clone()).is_ok(),
    }
}

/// Every type that writes the schema of its whole number by hand. Every whole number of the
/// exported schema with bounds of its own is one of them, by the name under which the schema
/// defines it.
fn numbers() -> Vec<Number> {
    vec![
        number::<Duration>(),
        number::<Version>(),
        number::<Share>(),
        number::<Money>(),
        number::<Count>(),
        number::<Count<1>>(),
        number::<CacheLifetime>(),
        number::<Attempt>(),
        number::<Status>(),
        number::<Generation>(),
    ]
}

/// Every schema of a whole number written by hand says what its type reads: its lowest and its
/// highest value and numbers between them are read, and one beyond each and others beyond them
/// are not. The check names every number on which the two differ, not only the first.
#[test]
fn every_number_written_by_hand_says_what_its_type_reads() {
    let mut breaches = Vec::new();
    for number in numbers() {
        let value = number.schema.as_value();
        assert_eq!(value["type"], "integer", "{}", number.name);
        let (min, max) = (
            value["minimum"].as_u64().unwrap(),
            value["maximum"].as_u64().unwrap(),
        );
        let mut runner = TestRunner::new(config());
        let mut tried: Vec<Value> = vec![
            min.into(),
            max.into(),
            min.checked_sub(1).map_or(Value::from(-1), Value::from),
            max.saturating_add(1).into(),
        ];
        for _ in 0..256 {
            tried.push((min..=max).new_tree(&mut runner).unwrap().current().into());
            tried.push(any::<u64>().new_tree(&mut runner).unwrap().current().into());
        }
        for n in tried {
            let takes = n.as_u64().is_some_and(|n| (min..=max).contains(&n));
            let read = (number.reads)(&n);
            if takes != read {
                breaches.push(format!("{}: {n} schema {takes}, type {read}", number.name));
            }
        }
    }
    assert!(breaches.is_empty(), "{breaches:#?}");
}

/// A schema without the words that only describe it.
fn bare(schema: &Value) -> Value {
    let mut bare = schema.clone();
    if let Value::Object(fields) = &mut bare {
        fields.remove("description");
        fields.remove("title");
    }
    bare
}

/// Whether a whole number of the schema has the bounds of its width alone: it is not the schema of
/// a type of its own under `$defs`, and it runs from 0, or from 1 for a number that is never 0, up
/// to the greatest number of 8, 16 or 32 bits, as the derive and [`super::event`] give a field of
/// such a type.
fn bounded_by_width(path: &str, schema: &Value) -> bool {
    let own_type = path
        .strip_prefix("/$defs/")
        .is_some_and(|name| !name.contains('/'));
    let least = schema.get("minimum").and_then(Value::as_u64);
    let most = schema.get("maximum").and_then(Value::as_u64);
    !own_type
        && matches!(least, Some(0 | 1))
        && most
            .is_some_and(|most| [u8::MAX.into(), u16::MAX.into(), u32::MAX.into()].contains(&most))
}

/// Every text of the exported schema that has a pattern or a bound on its length, and every whole
/// number with bounds of its own, is a listed leaf: it is defined under the name of a type of
/// [`leaves`] or [`numbers`], with the schema of that type. So a type that writes its schema by
/// hand and is added without its entry fails here, and a test tries it both ways once it has one.
/// The check names every place that breaks the rule, not only the first.
#[test]
fn every_bounded_text_and_number_of_the_schema_is_a_listed_leaf() {
    let root = event().to_value();
    let texts: BTreeMap<String, Value> = leaves()
        .into_iter()
        .map(|leaf| (leaf.name, bare(leaf.schema.as_value())))
        .collect();
    let numbers: BTreeMap<String, Value> = numbers()
        .into_iter()
        .map(|number| (number.name, bare(number.schema.as_value())))
        .collect();
    let mut breaches = Vec::new();
    let mut held = 0;
    for (path, schema) in every_schema(&root) {
        let bounded_text = is_of_type(schema, "string")
            && ["pattern", "minLength", "maxLength"]
                .iter()
                .any(|keyword| schema.get(keyword).is_some());
        let own_number = is_of_type(schema, "integer")
            && !bounded_by_width(&path, schema)
            && schema.get("const").is_none();
        let listed = match (bounded_text, own_number) {
            (true, _) => &texts,
            (_, true) => &numbers,
            _ => continue,
        };
        match path
            .strip_prefix("/$defs/")
            .and_then(|name| listed.get(name))
        {
            Some(own) if *own == bare(schema) => held += 1,
            Some(_) => breaches.push(format!("{path}: not the schema of its listed type")),
            None if own_number => breaches.push(format!(
                "{path}: a whole number with a bound of its own, and no listed leaf. Give the field a number type of the crate that states its bounds, or a schema with both bounds that is listed in numbers()"
            )),
            None => breaches.push(format!(
                "{path}: a text with a bound of its own, and no listed leaf. List its type in leaves()"
            )),
        }
    }
    assert!(breaches.is_empty(), "{breaches:#?}");
    assert!(held > 40, "{held} held");
}
