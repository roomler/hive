//! The reader of a scenario file.
//!
//! The types of a scenario read through serde, so the reader is one call of `serde-saphyr`. It
//! reads the version first, from the first key of the file, and reads the rest only where the
//! build reads that version: so a file of a later version is refused for its version, and never
//! for a key that its version added. A file of an earlier version that writes a key of a later one
//! is refused with the line of the entry that writes it.
//!
//! The reader holds a file to the form of its types: every key is one that its struct has, and
//! a key that none has is refused with its line. A part is held to the form of a list of plays
//! where it is written, each slot standing for a value of the type that the play needs there, so
//! a part that no session uses is held to it as well, and a play of a part that does not read is
//! refused with its line. The reader keeps the line of each drive, which a refusal of the plan
//! names. The names that a file uses, a session that a step names or a part that a session uses,
//! are held by [`super::expand::expand`], which resolves them.

use std::collections::BTreeMap;
use std::fmt;
use std::path::{Path, PathBuf};

use serde::Deserialize;
use serde::de::value::{MapDeserializer, SeqDeserializer};
use serde::de::{
    self, DeserializeSeed, Deserializer, EnumAccess, IgnoredAny, IntoDeserializer, MapAccess,
    Unexpected, VariantAccess, Visitor,
};
use serde_json::Value;
use serde_saphyr::{SnippetMode, Spanned};

use super::{HiveSays, Play, Scenario, VERSION};

/// Why a scenario file did not read.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct NotRead {
    /// The file.
    pub file: PathBuf,
    /// What is wrong, with the line where the reader gives one.
    pub what: String,
}

impl fmt::Display for NotRead {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}: {}. The format of a scenario is in scenario/mod.rs of the test kit",
            self.file.display(),
            self.what
        )
    }
}

impl std::error::Error for NotRead {}

/// The folder of the scenarios, in the source of this crate.
pub fn scenarios() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("scenarios")
}

/// The versions that this build reads, as a reader of a refusal wants them.
fn versions_read() -> String {
    if VERSION == 1 {
        "this build reads version 1".to_owned()
    } else {
        format!("this build reads the versions 1 to {VERSION}")
    }
}

/// The first key of a file and its value, read before anything else of the file.
struct Head(Option<(String, serde_json::Value)>);

impl<'de> Deserialize<'de> for Head {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_map(First)
    }
}

/// The visitor that keeps the first key of a map and passes over the rest.
struct First;

impl<'de> Visitor<'de> for First {
    type Value = Head;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a map whose first key is `scenario`")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Head, A::Error> {
        let Some(key) = map.next_key::<String>()? else {
            return Ok(Head(None));
        };
        let value = map.next_value::<serde_json::Value>()?;
        while map.next_entry::<IgnoredAny, IgnoredAny>()?.is_some() {}
        Ok(Head(Some((key, value))))
    }

    fn visit_unit<E: serde::de::Error>(self) -> Result<Head, E> {
        Ok(Head(None))
    }
}

/// What the YAML reader says, on one line, with the line of the file where it gives one.
fn said(why: &serde_saphyr::Error) -> String {
    let message = why.render_with_options(serde_saphyr::render_options! {
        snippets: SnippetMode::Off,
    });
    let message = message.lines().collect::<Vec<_>>().join(" ");
    match why.location() {
        Some(at) if !message.contains(&format!("line {}", at.line())) => {
            format!("line {}: {message}", at.line())
        }
        _ => message,
    }
}

/// The version that a file states, or why it states none that this build reads.
fn version(text: &str) -> Result<u32, String> {
    let head = serde_saphyr::from_str::<Head>(text).map_err(|why| said(&why))?;
    let Head(Some((key, value))) = head else {
        return Err(format!(
            "the file is empty, where a scenario starts with `scenario: {VERSION}`, and {}",
            versions_read()
        ));
    };
    if key != "scenario" {
        return Err(format!(
            "the file states no version: its first key is `{key}`, where a scenario starts with \
             `scenario: {VERSION}`, and {}",
            versions_read()
        ));
    }
    let version = value
        .as_u64()
        .and_then(|version| u32::try_from(version).ok())
        .filter(|version| *version >= 1)
        .ok_or_else(|| {
            let written = value
                .as_str()
                .map_or_else(|| value.to_string(), str::to_owned);
            format!(
                "`scenario: {written}` names no version of the format, and {}",
                versions_read()
            )
        })?;
    if version > VERSION {
        return Err(format!(
            "the file is of version {version}, and {}",
            versions_read()
        ));
    }
    Ok(version)
}

/// Reads the text of a scenario file. It reads the version first, and refuses a file without one
/// and a file of a later version than [`super::VERSION`].
pub fn read(file: &Path, text: &str) -> Result<Scenario, NotRead> {
    let refuse = |what: String| NotRead {
        file: file.to_owned(),
        what,
    };
    // Version 2 only adds keys to version 1, so a file of either reads into the same types, and a
    // file of version 1 that writes a key of version 2 is refused. A later version that changes
    // what a key says gets a type of its own and a function that brings an earlier file up to it,
    // chosen here.
    let version = version(text).map_err(refuse)?;
    let mut scenario =
        serde_saphyr::from_str::<Scenario>(text).map_err(|why| refuse(said(&why)))?;
    let lines = serde_saphyr::from_str::<Lines>(text).map_err(|why| refuse(said(&why)))?;
    if version < 2 {
        for read in &lines.hive {
            if let Some(key) = HiveSays::SINCE_2
                .iter()
                .find(|key| read.value.contains_key(**key))
            {
                return Err(refuse(format!(
                    "line {}: an entry of `hive` writes `{key}`, which version 2 of the format added, and the file is of version {version}: it starts with `scenario: 2` to write it",
                    read.referenced.line()
                )));
            }
        }
    }
    for (name, plays) in &lines.parts {
        for play in plays {
            Play::deserialize(Written(&play.value)).map_err(|why| {
                refuse(format!(
                    "line {}: a play of the part {name} does not read: {why}",
                    play.referenced.line()
                ))
            })?;
        }
    }
    for (drive, read) in scenario.drive.iter_mut().zip(&lines.drive) {
        drive.line = Some(read.referenced.line());
    }
    Ok(scenario)
}

/// What the reader reads of a file beside its scenario: each play of each part with its line, the
/// line of each drive, and each entry of `hive` with its line and the keys it writes, so that a key
/// of version 2 is found where it is written at all, `~` included. The scenario keeps a part as
/// it is written until a session uses it.
#[derive(Deserialize)]
struct Lines {
    #[serde(default)]
    parts: BTreeMap<String, Vec<Spanned<Value>>>,
    #[serde(default)]
    drive: Vec<Spanned<IgnoredAny>>,
    #[serde(default)]
    hive: Vec<Spanned<BTreeMap<String, IgnoredAny>>>,
}

/// A play of a part as the file writes it, read where each slot stands for a value of the type
/// that the play needs there: a zero, a no, an empty list, `0s` for a text, and the first of the
/// names of a choice. So the form of a part is held where it is written, before a use gives its
/// slots their values.
#[derive(Clone, Copy)]
struct Written<'de>(&'de Value);

/// What a slot stands for where a play needs a text: a text that reads as a span as well.
const SLOT_TEXT: &str = "0s";

impl Written<'_> {
    /// Whether the value is one slot, as `"${requests}"`.
    fn slot(self) -> bool {
        matches!(self.0, Value::String(text) if super::expand::slot(text).is_some())
    }
}

/// What a value is, for a refusal.
fn unexpected(value: &Value) -> Unexpected<'_> {
    match value {
        Value::Null => Unexpected::Unit,
        Value::Bool(yes) => Unexpected::Bool(*yes),
        Value::Number(_) => Unexpected::Other("a number"),
        Value::String(text) => Unexpected::Str(text),
        Value::Array(_) => Unexpected::Seq,
        Value::Object(_) => Unexpected::Map,
    }
}

impl<'de> IntoDeserializer<'de, serde_json::Error> for Written<'de> {
    type Deserializer = Self;

    fn into_deserializer(self) -> Self {
        self
    }
}

impl<'de> Written<'de> {
    /// The items of a list, each read as written.
    fn seq<V: Visitor<'de>>(
        items: &'de [Value],
        visitor: V,
    ) -> Result<V::Value, serde_json::Error> {
        let mut items = SeqDeserializer::new(items.iter().map(Written));
        let value = visitor.visit_seq(&mut items)?;
        items.end()?;
        Ok(value)
    }

    /// The entries of a map, each value read as written.
    fn map<V: Visitor<'de>>(
        entries: &'de serde_json::Map<String, Value>,
        visitor: V,
    ) -> Result<V::Value, serde_json::Error> {
        let mut entries = MapDeserializer::new(
            entries
                .iter()
                .map(|(key, value)| (key.as_str(), Written(value))),
        );
        let value = visitor.visit_map(&mut entries)?;
        entries.end()?;
        Ok(value)
    }
}

/// A value that a slot stands for, or the value as it is written.
macro_rules! stands_for {
    ($($method:ident => $visit:ident($stand_in:expr)),* $(,)?) => {
        $(
            fn $method<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Self::Error> {
                if self.slot() {
                    visitor.$visit($stand_in)
                } else {
                    self.0.$method(visitor)
                }
            }
        )*
    };
}

impl<'de> Deserializer<'de> for Written<'de> {
    type Error = serde_json::Error;

    stands_for! {
        deserialize_bool => visit_bool(false),
        deserialize_i8 => visit_u64(0),
        deserialize_i16 => visit_u64(0),
        deserialize_i32 => visit_u64(0),
        deserialize_i64 => visit_u64(0),
        deserialize_i128 => visit_u64(0),
        deserialize_u8 => visit_u64(0),
        deserialize_u16 => visit_u64(0),
        deserialize_u32 => visit_u64(0),
        deserialize_u64 => visit_u64(0),
        deserialize_u128 => visit_u64(0),
        deserialize_f32 => visit_f64(0.0),
        deserialize_f64 => visit_f64(0.0),
        deserialize_char => visit_char('0'),
        deserialize_str => visit_str(SLOT_TEXT),
        deserialize_string => visit_str(SLOT_TEXT),
        deserialize_bytes => visit_bytes(&[]),
        deserialize_byte_buf => visit_bytes(&[]),
        deserialize_identifier => visit_str(SLOT_TEXT),
    }

    fn deserialize_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Self::Error> {
        match self.0 {
            Value::Array(items) => Self::seq(items, visitor),
            Value::Object(entries) => Self::map(entries, visitor),
            other => other.deserialize_any(visitor),
        }
    }

    fn deserialize_option<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Self::Error> {
        match self.0 {
            Value::Null => visitor.visit_none(),
            _ => visitor.visit_some(self),
        }
    }

    fn deserialize_unit<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Self::Error> {
        if self.slot() {
            visitor.visit_unit()
        } else {
            self.0.deserialize_unit(visitor)
        }
    }

    fn deserialize_unit_struct<V: Visitor<'de>>(
        self,
        _name: &'static str,
        visitor: V,
    ) -> Result<V::Value, Self::Error> {
        self.deserialize_unit(visitor)
    }

    fn deserialize_newtype_struct<V: Visitor<'de>>(
        self,
        _name: &'static str,
        visitor: V,
    ) -> Result<V::Value, Self::Error> {
        visitor.visit_newtype_struct(self)
    }

    fn deserialize_seq<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Self::Error> {
        match self.0 {
            _ if self.slot() => Self::seq(&[], visitor),
            Value::Array(items) => Self::seq(items, visitor),
            other => other.deserialize_seq(visitor),
        }
    }

    fn deserialize_tuple<V: Visitor<'de>>(
        self,
        _len: usize,
        visitor: V,
    ) -> Result<V::Value, Self::Error> {
        self.deserialize_seq(visitor)
    }

    fn deserialize_tuple_struct<V: Visitor<'de>>(
        self,
        _name: &'static str,
        _len: usize,
        visitor: V,
    ) -> Result<V::Value, Self::Error> {
        self.deserialize_seq(visitor)
    }

    fn deserialize_map<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Self::Error> {
        match self.0 {
            _ if self.slot() => visitor
                .visit_map(MapDeserializer::new(
                    std::iter::empty::<(&str, Written<'de>)>(),
                )),
            Value::Object(entries) => Self::map(entries, visitor),
            other => other.deserialize_map(visitor),
        }
    }

    fn deserialize_struct<V: Visitor<'de>>(
        self,
        name: &'static str,
        fields: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, Self::Error> {
        match self.0 {
            // A slot that stands for a whole struct stands for each of its fields.
            _ if self.slot() => {
                let mut entries = MapDeserializer::new(fields.iter().map(|field| (*field, self)));
                let value = visitor.visit_map(&mut entries)?;
                entries.end()?;
                Ok(value)
            }
            Value::Object(entries) => Self::map(entries, visitor),
            Value::Array(items) => Self::seq(items, visitor),
            other => other.deserialize_struct(name, fields, visitor),
        }
    }

    fn deserialize_enum<V: Visitor<'de>>(
        self,
        _name: &'static str,
        variants: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, Self::Error> {
        match self.0 {
            _ if self.slot() => visitor.visit_enum(Choice {
                name: variants.first().copied().unwrap_or_default(),
                value: Some(self),
            }),
            Value::String(name) => visitor.visit_enum(Choice { name, value: None }),
            Value::Object(entries) if entries.len() == 1 => {
                let (name, value) = entries.iter().next().expect("a map of one entry has one");
                visitor.visit_enum(Choice {
                    name,
                    value: Some(Written(value)),
                })
            }
            other => Err(de::Error::invalid_type(
                unexpected(other),
                &"a name, or a map of one name to its value",
            )),
        }
    }

    fn deserialize_ignored_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Self::Error> {
        visitor.visit_unit()
    }
}

/// One of the choices of an enum, by its name, with its value where it has one.
struct Choice<'de> {
    name: &'de str,
    value: Option<Written<'de>>,
}

impl<'de> EnumAccess<'de> for Choice<'de> {
    type Error = serde_json::Error;
    type Variant = Self;

    fn variant_seed<S: DeserializeSeed<'de>>(
        self,
        seed: S,
    ) -> Result<(S::Value, Self), Self::Error> {
        let name: de::value::StrDeserializer<'_, Self::Error> = self.name.into_deserializer();
        Ok((seed.deserialize(name)?, self))
    }
}

impl<'de> VariantAccess<'de> for Choice<'de> {
    type Error = serde_json::Error;

    fn unit_variant(self) -> Result<(), Self::Error> {
        match self.value {
            Some(value) if !value.slot() && !value.0.is_null() => Err(de::Error::invalid_type(
                unexpected(value.0),
                &"nothing, for a name without a value",
            )),
            _ => Ok(()),
        }
    }

    fn newtype_variant_seed<S: DeserializeSeed<'de>>(
        self,
        seed: S,
    ) -> Result<S::Value, Self::Error> {
        match self.value {
            Some(value) => seed.deserialize(value),
            None => Err(de::Error::invalid_type(
                Unexpected::UnitVariant,
                &"a name with its value",
            )),
        }
    }

    fn tuple_variant<V: Visitor<'de>>(
        self,
        _len: usize,
        visitor: V,
    ) -> Result<V::Value, Self::Error> {
        match self.value {
            Some(value) => value.deserialize_seq(visitor),
            None => Err(de::Error::invalid_type(
                Unexpected::UnitVariant,
                &"a name with its list",
            )),
        }
    }

    fn struct_variant<V: Visitor<'de>>(
        self,
        fields: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, Self::Error> {
        match self.value {
            Some(value) => value.deserialize_struct("", fields, visitor),
            None => Err(de::Error::invalid_type(
                Unexpected::UnitVariant,
                &"a name with its fields",
            )),
        }
    }
}

/// Reads a scenario file of the kit, by its name in [`scenarios`].
pub fn read_file(name: &str) -> Result<Scenario, NotRead> {
    let file = scenarios().join(name);
    let text = std::fs::read_to_string(&file).map_err(|why| NotRead {
        file: file.clone(),
        what: format!("the file does not read: {why}"),
    })?;
    read(&file, &text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scenario::{ActorOf, HiveSays};

    fn refused(text: &str) -> String {
        match read(Path::new("test.yaml"), text) {
            Ok(scenario) => panic!("the file reads: {scenario:?}"),
            Err(refusal) => refusal.what,
        }
    }

    const REST: &str = "name: one session\nclock: simulated\nstart: 2030-01-07T08:00:00Z\n\
                        sessions:\n  - id: one\n    plays:\n      - stop\n";

    #[test]
    fn a_file_of_version_1_reads() {
        let scenario = read(Path::new("test.yaml"), &format!("scenario: 1\n{REST}"))
            .unwrap_or_else(|why| panic!("{why}"));
        assert_eq!(scenario.scenario, 1);
        assert_eq!(scenario.sessions[0].id, "one");
    }

    #[test]
    fn a_file_without_its_version_is_refused() {
        let without = refused(REST);
        assert!(
            without.contains("states no version") && without.contains("first key is `name`"),
            "{without}"
        );
        let later = refused(&format!("{REST}scenario: 1\n"));
        assert!(later.contains("first key is `name`"), "{later}");
        let empty = refused("");
        assert!(empty.contains("empty"), "{empty}");
        for what in [without, later, empty] {
            assert!(
                what.contains("this build reads the versions 1 to 2"),
                "{what}"
            );
        }
        for version in ["0", "one", "1.5", "-1"] {
            let what = refused(&format!("scenario: {version}\n{REST}"));
            assert!(
                what.contains("names no version")
                    && what.contains("this build reads the versions 1 to 2"),
                "{version}: {what}"
            );
        }
    }

    #[test]
    fn a_file_of_a_later_version_is_refused_with_the_versions_read() {
        // A later version may have keys that this build does not know: the version is read
        // first, so the refusal names the versions and not a key.
        let what = refused(&format!("scenario: 3\n{REST}actors: []\n"));
        assert_eq!(
            what,
            "the file is of version 3, and this build reads the versions 1 to 2"
        );
    }

    /// An entry of `hive` of a file of version 1, as every scenario of the kit wrote it before
    /// version 2.
    const SAYS: &str = "hive:\n  - when: \"+1m\"\n    kind: note.made\n    data: { text: one }\n";

    #[test]
    fn a_file_of_version_1_reads_as_before_and_without_the_keys_of_version_2() {
        let scenario = read(
            Path::new("test.yaml"),
            &format!("scenario: 1\n{REST}{SAYS}"),
        )
        .unwrap_or_else(|why| panic!("{why}"));
        assert_eq!(
            scenario.hive,
            [HiveSays {
                when: "+1m".to_owned(),
                kind: "note.made".to_owned(),
                session: None,
                run: None,
                data: serde_json::json!({ "text": "one" }),
                actor: None,
                version: None,
            }],
            "an entry of version 1 names no actor and no version of its kind"
        );
        // A key of version 2 in a file of version 1 is refused with the line of its entry, which
        // is line 10, whether it holds a value or `~`.
        for (key, written) in [
            ("actor", "    actor: { rule: cost-share }\n"),
            ("version", "    version: 2\n"),
            ("actor", "    actor: ~\n"),
            ("version", "    version: ~\n"),
        ] {
            let text = format!("scenario: 1\n{REST}{SAYS}{written}");
            let what = refused(&text);
            assert!(
                what.starts_with("line 10: an entry of `hive` writes")
                    && what.contains(&format!("`{key}`"))
                    && what.contains("the file is of version 1"),
                "{what}"
            );
            read(
                Path::new("test.yaml"),
                &text.replacen("scenario: 1", "scenario: 2", 1),
            )
            .unwrap_or_else(|why| panic!("a file of version 2 writes `{key}`: {why}"));
        }
    }

    #[test]
    fn a_file_of_version_2_names_the_actor_and_the_version_of_an_entry() {
        let text = format!(
            "scenario: 2\n{REST}{SAYS}    actor: {{ rule: cost-share, project: shop }}\n    version: 2\n  - when: \"+2m\"\n    kind: note.made\n    actor: {{ rule: idle }}\n"
        );
        let scenario = read(Path::new("test.yaml"), &text).unwrap_or_else(|why| panic!("{why}"));
        let named: Vec<(Option<ActorOf>, Option<u32>)> = scenario
            .hive
            .iter()
            .map(|says| (says.actor.clone(), says.version))
            .collect();
        assert_eq!(
            named,
            [
                (
                    Some(ActorOf {
                        rule: "cost-share".to_owned(),
                        project: Some("shop".to_owned()),
                    }),
                    Some(2)
                ),
                (
                    Some(ActorOf {
                        rule: "idle".to_owned(),
                        project: None,
                    }),
                    None
                ),
            ],
            "a rule with its project, and a rule of the installation's own"
        );
        let unknown = refused(&text.replace("rule: idle", "rule: idle, colour: red"));
        assert!(unknown.contains("colour"), "{unknown}");
    }

    #[test]
    fn an_unknown_key_is_refused_with_its_line() {
        let text = format!("scenario: 1\n{REST}")
            .replace("      - stop\n", "      - stop\n    colour: red\n");
        assert_eq!(text.lines().nth(8), Some("    colour: red"));
        let what = refused(&text);
        assert!(what.contains("line 9"), "{what}");
        assert!(what.contains("colour"), "{what}");
        let what = refused(
            &format!("scenario: 1\n{REST}")
                .replace("      - stop\n", "      - stop: { after: two }\n"),
        );
        assert!(what.contains("line 8"), "{what}");
    }

    /// A part is held to the form of a play where the file writes it, each slot standing for a
    /// value of the type that the play needs there, a part that no session uses as well: a key
    /// that no play has, and a play that no session plays, are refused with their line.
    #[test]
    fn a_play_of_a_part_is_held_where_it_is_written() {
        let parts = "parts:\n  review:\n    - prompt: \"${ask}\"\n    - tool: { name: Bash, input: \"${command}\", takes: \"${span}\", fails: \"${fails}\" }\n    - work: { requests: \"${requests}\", tools: 2, usage: { input: \"${tokens}\" }, over: 1m }\n    - permission: { tool: Bash, input: \"${push}\", decided: \"${verdict}\" }\n    - wait: \"${what}\"\n";
        let text = format!("scenario: 1\n{REST}{parts}");
        assert!(
            text.lines()
                .nth(12)
                .is_some_and(|line| line.starts_with("    - work:")),
            "the work of the part is on line 13:\n{text}"
        );
        let scenario = read(Path::new("test.yaml"), &text)
            .unwrap_or_else(|why| panic!("a part that no session uses reads: {why}"));
        assert!(
            scenario.parts.contains_key("review"),
            "the scenario keeps the part"
        );
        let unknown = refused(&text.replace("over: 1m }", "over: 1m, colour: red }"));
        assert!(
            unknown.contains("line 13: a play of the part review does not read")
                && unknown.contains("colour"),
            "{unknown}"
        );
        let unplayed = refused(&text.replace("    - wait:", "    - sleep:"));
        assert!(
            unplayed.contains("line 15: a play of the part review does not read")
                && unplayed.contains("sleep"),
            "{unplayed}"
        );
        let mistyped = refused(&text.replace("tools: 2", "tools: many"));
        assert!(
            mistyped.contains("line 13: a play of the part review does not read"),
            "{mistyped}"
        );
    }
}
