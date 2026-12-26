//! The three formats of decision D4: each read into a kind's fields with serde, with the places
//! of its values, and written back.
//!
//! - **TOML** (`.toml`), for configuration: TOML 1.1, which the crate `toml` 1.2 reads and which
//!   takes every file of TOML 1.0, typed by `toml::from_str`, its places from the spans of
//!   `toml::de::DeTable::parse`. A key written twice is the crate's syntax error.
//!   A date of TOML is read where a kind asks for a day (`crate::value::Day`), and is no text.
//! - **YAML** (`.yaml`), for swarms and workflows: YAML 1.2, typed by
//!   `serde_saphyr::from_str_with_options` with the options of [`yaml_options`], its places from the
//!   events of the parser that `serde-saphyr` re-exports (`serde_saphyr::granit_parser`). The
//!   options refuse a key written twice, a merge key `<<`, a tag that the reader does not know, and
//!   a boolean other than `true` and `false`, and keep the budget and the limits of aliases of
//!   `serde-saphyr`, so that a small file cannot grow large. Two of them are lower: what the aliases of
//!   a file repeat is at most [`MOST_ENTRIES`] events of its reader, of which an entry may take several,
//!   and its texts, those that an alias repeats among them, are at most [`MOST_TEXT`] bytes.
//! - **Markdown with front matter** (`.md`), for roles: the file starts with a line `---`, the
//!   front matter ends at the next line `---` and is read as YAML, with its lines counted from the
//!   second line of the file, and the rest is the body, from the line after the closing `---`, as
//!   it is written. A file without that front matter is refused at line 1.
//!
//! A file ending in `.yml` is not read: one spelling per format. Every reader takes the text as
//! `crate::file::text_of` gives it, without a byte order mark and with LF alone.
//!
//! A reader first walks the text for its places, where a break of the grammar stops it, and then
//! types it. A text that does not read gives one problem, the first that its reader finds, at its
//! place: `syntax` for the grammar, `front_matter` for a Markdown file without one, `too_large` at the
//! start of the file for more entries than a definition may hold (`crate::place`), and for a
//! value that does not fit the kind's fields `unknown_key`, `missing_key` or `wrong_value`, which
//! [`read`] tells apart by the words that serde writes for each (`unknown field`, `missing field`,
//! and `invalid type`, `invalid value`, `invalid length` and `unknown variant`, each at the start
//! of the message). No message repeats a key or a tag of the file (decision D20): a key that is not
//! known is [`UNKNOWN_KEY`], to which a kind adds the keys that it knows at that place, and a tag
//! that the reader does not know, or a key written twice, is said in words of Hive's own. Another error of the typing is `wrong_value` where a type refused a value in
//! its own words, as a name that keeps no rule of a name, and `syntax` where the YAML reader
//! refused the text, as a key written twice or a budget of `serde-saphyr` spent. Of a value that
//! does not fit, serde writes what it found and what was expected (`invalid type:
//! string "...", expected a boolean`, `unknown variant ..., expected ...`): the reader keeps
//! `expected ...` alone, since the value found may be a secret (the module doc of
//! `crate::problem`). The YAML reader takes the message of `serde_saphyr::DefaultMessageFormatter`
//! from the error without its snippet, and the TOML reader `toml::de::Error::message`: the display
//! of either quotes the line of the file. A unit test holds those words for each format, so that a
//! new version of a reader that changes them fails it.
//!
//! [`write()`] writes a JSON value back in a format: TOML as one line `"key" = <inline value>` for
//! each key of the top table, YAML and the front matter as JSON, which YAML 1.2 reads. It writes
//! what reads back to the same fields, and not the person's layout: it is for the property test of
//! each kind, which loads, writes back and loads again. A reader never panics, whatever the text:
//! [`read`] and [`syntax`] are what the nightly fuzzing lane of B23 runs.

mod markdown_text;
mod toml_text;
mod write;
mod yaml_text;

use serde::de::DeserializeOwned;

use crate::place::{MOST_ENTRIES, Place, Places};
use crate::problem::Code;

/// The most bytes that the texts of a YAML file take, with what its aliases repeat: four times what a file may
/// be long.
pub const MOST_TEXT: usize = 1_048_576;

/// The format of a definition file.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Format {
    /// TOML, `.toml`.
    Toml,
    /// YAML, `.yaml`.
    Yaml,
    /// Markdown with YAML front matter, `.md`.
    Markdown,
}

impl Format {
    /// The format of a file by its ending, or `None` for an ending that no format has.
    pub fn of_path(path: &str) -> Option<Self> {
        let ending = path.rsplit_once('.').map(|(_, ending)| ending)?;
        match ending {
            "toml" => Some(Self::Toml),
            "yaml" => Some(Self::Yaml),
            "md" => Some(Self::Markdown),
            _ => None,
        }
    }

    /// The ending of its files, without the dot.
    pub fn ending(self) -> &'static str {
        match self {
            Self::Toml => "toml",
            Self::Yaml => "yaml",
            Self::Markdown => "md",
        }
    }
}

/// A text read in its format.
#[derive(Clone, PartialEq, Debug)]
pub struct Read<T> {
    /// The fields of the kind.
    pub fields: T,
    /// The places of its values.
    pub places: Places,
    /// The body of a Markdown file, from the line after the closing `---`, as written.
    pub body: Option<String>,
}

/// Why a text does not read: the first problem its reader found, and where.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Unread {
    /// Where the reader stopped.
    pub at: Place,
    /// `syntax`, `front_matter`, `too_large`, `unknown_key`, `missing_key` or `wrong_value`.
    pub code: Code,
    /// What it expected there, in the words of the reader.
    pub message: String,
    /// How many entries the reader met before it stopped (`crate::place`). A text of TOML whose grammar
    /// breaks tells none, and counts as many as its length can hold.
    pub entries: usize,
}

/// Reads a text in a format into the fields of a kind, with the places of its values.
pub fn read<T: DeserializeOwned>(format: Format, text: &str) -> Result<Read<T>, Unread> {
    match format {
        Format::Toml => toml_text::read(text),
        Format::Yaml => yaml_text::read(text, 0),
        Format::Markdown => markdown_text::read(text),
    }
}

/// Whether a text keeps the grammar of its format, without reading it into a kind: for the
/// sketches of a kind that is not built yet, and for the fuzzing lane.
pub fn syntax(format: Format, text: &str) -> Result<Places, Unread> {
    match format {
        Format::Toml => toml_text::places(text),
        Format::Yaml => yaml_text::places(text, 0),
        Format::Markdown => markdown_text::places(text),
    }
}

/// Writes a JSON value back in a format, with the body of a Markdown file, as the module doc says.
/// The value is an object, as serde writes the fields of every kind.
pub fn write(format: Format, value: &serde_json::Value, body: Option<&str>) -> String {
    match format {
        Format::Toml => write::toml(value),
        Format::Yaml => write::yaml(value),
        Format::Markdown => write::markdown(value, body.unwrap_or("")),
    }
}

/// The options of the YAML reader, as the module doc says.
pub fn yaml_options() -> serde_saphyr::Options {
    let mut options = serde_saphyr::Options::default();
    options.strict_booleans = true;
    options.duplicate_keys = serde_saphyr::DuplicateKeyPolicy::Error;
    options.merge_keys = serde_saphyr::MergeKeyPolicy::Error;
    options.reject_unsupported_tags = true;
    options.alias_limits.max_total_replayed_events = MOST_ENTRIES;
    if let Some(budget) = &mut options.budget {
        budget.max_total_scalar_bytes = MOST_TEXT;
    }
    options
}

/// The problem of a text that holds more than a definition may, in the words of `crate::place`: it is about
/// the file as a whole.
fn too_large((entries, message): (usize, String)) -> Unread {
    Unread {
        at: Place::START,
        code: Code::TooLarge,
        message,
        entries,
    }
}

/// The message of a key that is not known, before a kind names the keys that it knows there.
pub const UNKNOWN_KEY: &str = "a key that is not known here";

/// The code and the message of an error of the typing, by the words that serde writes at the
/// start of its message, or `otherwise` with the message as it is. Of a value that does not fit,
/// the message keeps `expected ...` alone, and drops what serde found.
fn typed(message: &str, otherwise: Code) -> (Code, String) {
    const VALUES: [&str; 4] = [
        "invalid type",
        "invalid value",
        "invalid length",
        "unknown variant",
    ];
    if message.starts_with("unknown field") {
        // The key found is the file's own, and is not repeated (decision D20): a kind names the
        // keys that it knows there (`crate::kind`).
        (Code::UnknownKey, UNKNOWN_KEY.to_owned())
    } else if message.starts_with("missing field") {
        (Code::MissingKey, message.to_owned())
    } else if VALUES.iter().any(|words| message.starts_with(words)) {
        // What was expected comes last, after what was found: the last `, expected ` is the one
        // that serde wrote, whatever the value found holds.
        let expected = message.rfind(", expected ").map_or_else(
            || "expected another value".to_owned(),
            |at| message[at + 2..].to_owned(),
        );
        (Code::WrongValue, expected)
    } else {
        (otherwise, message.to_owned())
    }
}

#[cfg(test)]
mod tests {
    use serde::Deserialize;

    use super::*;
    use crate::place::{MOST_PATHS, steps};

    #[derive(Debug, Deserialize)]
    #[serde(deny_unknown_fields)]
    #[expect(dead_code, reason = "a test reads the fields through serde alone")]
    struct Sample {
        name: String,
        on: Option<bool>,
        hosting: Option<Hosting>,
        tier: Option<String>,
        #[serde(default)]
        rule: Vec<Rule>,
    }

    #[derive(Debug, Deserialize)]
    #[serde(deny_unknown_fields)]
    #[expect(dead_code, reason = "a test reads the fields through serde alone")]
    struct Rule {
        name: String,
        #[serde(rename = "match")]
        matching: Option<Match>,
    }

    #[derive(Debug, Deserialize)]
    #[serde(deny_unknown_fields)]
    #[expect(dead_code, reason = "a test reads the fields through serde alone")]
    struct Match {
        paths: Vec<String>,
    }

    #[derive(Debug, Deserialize)]
    #[serde(rename_all = "kebab-case")]
    enum Hosting {
        InSession,
        OwnSession,
    }

    /// The code, the place and the message of a text that does not read.
    fn unread(format: Format, text: &str) -> (Code, Place, String) {
        match read::<Sample>(format, text) {
            Ok(read) => panic!("{format:?} read {text:?} as {:?}", read.fields),
            Err(unread) => (unread.code, unread.at, unread.message),
        }
    }

    /// The places of a text that reads.
    fn places(format: Format, text: &str) -> Places {
        match read::<Sample>(format, text) {
            Ok(read) => read.places,
            Err(unread) => panic!("{format:?} did not read {text:?}: {unread:?}"),
        }
    }

    /// A place.
    fn at(line: u32, column: u32) -> Place {
        Place { line, column }
    }

    #[test]
    fn places_name_the_line_of_each_key_in_each_format() {
        let toml = "name = \"a\"\non = true\n\n[[rule]]\nname = \"first\"\n\n[[rule]]\nname = \"second\"\nmatch.paths = [\"src/**\", \"docs/**\"]\n";
        let places_of = places(Format::Toml, toml);
        assert_eq!(places_of.at("name"), at(1, 1));
        assert_eq!(places_of.at("on"), at(2, 1));
        assert_eq!(places_of.at("rule[0].name"), at(5, 1));
        assert_eq!(places_of.at("rule[1].name"), at(8, 1));
        assert_eq!(places_of.at("rule[1].match"), at(9, 1));
        assert_eq!(places_of.at("rule[1].match.paths"), at(9, 7));
        assert_eq!(places_of.at("rule[1].match.paths[1]"), at(9, 26));
        // A path that the file does not have falls back to the nearest above it.
        assert_eq!(places_of.at("rule[1].tier"), places_of.at("rule[1]"));

        let yaml = "name: a\non: true\nrule:\n  - name: first\n  - name: second\n    match:\n      paths: [src/**, docs/**]\n";
        let places_of = places(Format::Yaml, yaml);
        assert_eq!(places_of.at("name"), at(1, 1));
        assert_eq!(places_of.at("on"), at(2, 1));
        assert_eq!(places_of.at("rule"), at(3, 1));
        assert_eq!(places_of.at("rule[0]"), at(4, 5));
        assert_eq!(places_of.at("rule[0].name"), at(4, 5));
        assert_eq!(places_of.at("rule[1].name"), at(5, 5));
        assert_eq!(places_of.at("rule[1].match"), at(6, 5));
        assert_eq!(places_of.at("rule[1].match.paths"), at(7, 7));
        assert_eq!(places_of.at("rule[1].match.paths[1]"), at(7, 23));

        let markdown = "---\nname: a\ntier: deep\n---\n# A body\n";
        let read = read::<Sample>(Format::Markdown, markdown).ok();
        let places_of = read
            .as_ref()
            .map(|read| read.places.clone())
            .unwrap_or_default();
        assert_eq!(places_of.at("name"), at(2, 1));
        assert_eq!(places_of.at("tier"), at(3, 1));
        assert_eq!(
            read.and_then(|read| read.body),
            Some("# A body\n".to_owned())
        );

        // `syntax` gives the same places without the fields of a kind.
        assert_eq!(
            syntax(Format::Toml, toml).ok(),
            Some(places(Format::Toml, toml))
        );
        assert_eq!(
            syntax(Format::Yaml, yaml).ok(),
            Some(places(Format::Yaml, yaml))
        );
        assert_eq!(
            syntax(Format::Markdown, markdown)
                .ok()
                .map(|places| places.at("tier")),
            Some(at(3, 1))
        );
    }

    #[test]
    fn the_front_matter_counts_lines_from_the_file() {
        assert_eq!(
            unread(Format::Markdown, "---\nname: a\non: maybe\n---\n").1,
            at(3, 5)
        );
        let (code, place, _) = unread(Format::Markdown, "---\nname: a\nname: b\n---\n");
        assert_eq!((code, place.line), (Code::Syntax, 3));
        let (code, place, _) = unread(Format::Markdown, "---\nname: a\non: [\n---\n");
        assert_eq!(code, Code::Syntax);
        assert!(place.line >= 3, "{place:?}");
        let (code, place, _) = unread(Format::Markdown, "---\non: true\n---\n");
        assert_eq!((code, place.line), (Code::MissingKey, 2));
        assert_eq!(
            unread(Format::Markdown, "name: a\n"),
            (
                Code::FrontMatter,
                Place::START,
                "expected a front matter: a first line `---`, YAML, and a line `---`".to_owned()
            )
        );
    }

    #[test]
    fn serde_words_are_held_for_each_format() {
        let cases: [(Format, &str, Code, Place, &str); 12] = [
            (
                Format::Toml,
                "name = \"a\"\ncolour = 1\n",
                Code::UnknownKey,
                at(2, 1),
                UNKNOWN_KEY,
            ),
            (
                Format::Toml,
                "on = true\n",
                Code::MissingKey,
                Place::START,
                "missing field `name`",
            ),
            (
                Format::Toml,
                "name = \"a\"\non = 1\n",
                Code::WrongValue,
                at(2, 6),
                "expected a boolean",
            ),
            (
                Format::Toml,
                "name = \"a\"\nhosting = \"own_session\"\n",
                Code::WrongValue,
                at(2, 11),
                "expected `in-session` or `own-session`",
            ),
            (
                Format::Yaml,
                "name: a\ncolour: 1\n",
                Code::UnknownKey,
                at(2, 1),
                UNKNOWN_KEY,
            ),
            (
                Format::Yaml,
                "on: true\n",
                Code::MissingKey,
                at(1, 1),
                "missing field `name`",
            ),
            (
                Format::Yaml,
                "name: a\non: 1\n",
                Code::WrongValue,
                at(2, 5),
                "expected a boolean",
            ),
            (
                Format::Yaml,
                "name: a\nhosting: own_session\n",
                Code::WrongValue,
                at(2, 10),
                "expected `in-session` or `own-session`",
            ),
            (
                Format::Markdown,
                "---\nname: a\ncolour: 1\n---\n",
                Code::UnknownKey,
                at(3, 1),
                UNKNOWN_KEY,
            ),
            (
                Format::Markdown,
                "---\non: true\n---\n",
                Code::MissingKey,
                at(2, 1),
                "missing field `name`",
            ),
            (
                Format::Markdown,
                "---\nname: a\non: 1\n---\n",
                Code::WrongValue,
                at(3, 5),
                "expected a boolean",
            ),
            (
                Format::Markdown,
                "---\nname: a\nhosting: own_session\n---\n",
                Code::WrongValue,
                at(3, 10),
                "expected `in-session` or `own-session`",
            ),
        ];
        for (format, text, code, place, words) in cases {
            let (found, found_at, message) = unread(format, text);
            assert_eq!(
                (found, found_at),
                (code, place),
                "{format:?} {text:?}: {message}"
            );
            assert!(message.starts_with(words), "{format:?} {text:?}: {message}");
        }
        // A break of the grammar is `syntax` with the reader's words, which quote no line.
        for (format, text) in [
            (Format::Toml, "name = \"a\nname2 = 1\n"),
            (Format::Toml, "name = \"a\"\nname = \"b\"\n"),
            (Format::Yaml, "name: [a\n"),
            (Format::Yaml, "name: \"a\n"),
        ] {
            let (found, _, message) = unread(format, text);
            assert_eq!(found, Code::Syntax, "{format:?} {text:?}: {message}");
            assert!(!message.contains('\n'), "{format:?} {text:?}: {message}");
        }
    }

    #[test]
    fn a_value_found_is_dropped_from_the_message() {
        let token = "Tq7Vb2Xk9Lm4Np8Rs3Wd6Yf1Hg5Jc0Ze2Ua7Ib4Ox";
        let texts = [
            (Format::Toml, format!("name = \"a\"\non = \"{token}\"\n")),
            (
                Format::Toml,
                format!("name = \"a\"\nhosting = \"{token}\"\n"),
            ),
            (
                Format::Toml,
                format!("name = \"a\"\non = \"x, expected y {token}\"\n"),
            ),
            (Format::Toml, format!("name = \"a\"\nrule = \"{token}\"\n")),
            (Format::Toml, format!("name = 7{token}\n")),
            (Format::Yaml, format!("name: a\non: {token}\n")),
            (Format::Yaml, format!("name: a\nhosting: {token}\n")),
            (
                Format::Yaml,
                format!("name: a\non: \"x, expected y {token}\"\n"),
            ),
            (Format::Yaml, format!("name: [{token}]\n")),
            (
                Format::Markdown,
                format!("---\nname: a\ntier: [{token}]\n---\n"),
            ),
        ];
        for (format, text) in texts {
            let (_, _, message) = unread(format, &text);
            assert!(!message.contains(token), "{format:?} {text:?}: {message}");
        }
    }

    #[test]
    fn a_key_or_a_tag_found_is_dropped_from_the_message() {
        let token = "Tq7Vb2Xk9Lm4Np8Rs3Wd6Yf1Hg5Jc0Ze2Ua7Ib4Ox";
        let texts = [
            (Format::Toml, format!("name = \"a\"\n{token} = 1\n")),
            (
                Format::Toml,
                format!("name = \"a\"\n\"`{token}`, expected\" = 1\n"),
            ),
            (Format::Toml, format!("name = \"a\"\n[{token}]\nx = 1\n")),
            (Format::Toml, format!("name = \"a\"\n{token}.x = 1\n")),
            (
                Format::Toml,
                format!("name = \"a\"\n[[rule]]\nname = \"b\"\n{token} = 1\n"),
            ),
            (Format::Yaml, format!("name: a\n{token}: 1\n")),
            (Format::Yaml, format!("name: !{token} a\n")),
            (Format::Yaml, format!("!{token} name: a\n")),
            (Format::Yaml, format!("name: a\n{token}: 1\n{token}: 2\n")),
            (
                Format::Markdown,
                format!("---\nname: a\non: !{token} true\n---\n"),
            ),
        ];
        for (format, text) in texts {
            let (code, _, message) = unread(format, &text);
            assert!(
                !message.contains(token),
                "{format:?} {text:?}: {code:?} {message}"
            );
        }
        let (code, place, message) = unread(Format::Yaml, &format!("name: !{token} a\n"));
        assert_eq!((code, place.line), (Code::Syntax, 1), "{message}");
        // A key written twice, in a text of any keys.
        let twice = format!("name: a\n{token}: 1\n{token}: 2\n");
        let refused = read::<serde_json::Value>(Format::Yaml, &twice)
            .map(|_| ())
            .map_err(|unread| (unread.code, unread.at.line, unread.message));
        assert_eq!(
            refused,
            Err((
                Code::Syntax,
                3,
                "a key is written twice in one mapping".to_owned()
            ))
        );
    }

    #[test]
    fn yaml_refuses_a_key_written_twice_a_merge_key_and_yes_as_a_boolean() {
        let (code, place, message) = unread(Format::Yaml, "name: a\nname: b\n");
        assert_eq!((code, place.line), (Code::Syntax, 2), "{message}");
        assert!(!message.contains("DuplicateKeyPolicy"), "{message}");

        let merged = "base: &base {name: a}\nother:\n  <<: *base\n";
        let refused = read::<serde_json::Value>(Format::Yaml, merged);
        assert_eq!(
            refused.map_err(|unread| unread.code).map(|_| ()),
            Err(Code::Syntax)
        );

        let (code, place, message) = unread(Format::Yaml, "name: a\non: yes\n");
        assert_eq!((code, place.line), (Code::WrongValue, 2), "{message}");

        let (code, _, message) = unread(Format::Yaml, "name: !secret a\n");
        assert_eq!(code, Code::Syntax, "{message}");

        // A key written twice in TOML is the crate's own break of the grammar.
        let (code, place, _) = unread(Format::Toml, "name = \"a\"\nname = \"b\"\n");
        assert_eq!((code, place.line), (Code::Syntax, 2));
    }

    #[test]
    fn a_text_nested_deeper_than_a_reader_goes_is_syntax() {
        let deep = "[".repeat(100_000);
        for (format, text) in [
            (Format::Toml, format!("a = {deep}")),
            (Format::Yaml, format!("a: {deep}")),
            (Format::Markdown, format!("---\na: {deep}\n---\n")),
        ] {
            let read = read::<serde_json::Value>(format, &text);
            assert_eq!(
                read.map(|_| ()).map_err(|unread| unread.code),
                Err(Code::Syntax)
            );
        }
    }

    /// A list of so many entries, its key among them, in each format, on one line or on one each.
    fn lists(key: &str, entries: usize, between: &str) -> [(Format, String); 3] {
        let list = vec!["1"; entries - 1].join(between);
        let yaml = format!("? {key}\n: [{list}]\n");
        [
            (Format::Toml, format!("{key} = [{list}]\n")),
            (Format::Yaml, yaml.clone()),
            (Format::Markdown, format!("---\n{yaml}---\nThe body.\n")),
        ]
    }

    /// The work of the places grows with the entries of a text, and not with their square: four times the
    /// entries take four times the steps, and a few more for what does not grow.
    #[test]
    fn the_places_of_a_text_take_steps_that_grow_with_its_entries_alone() {
        for between in [",", ",\n  "] {
            let [few, many] = [1_000, 4_000].map(|entries| {
                lists("a", entries, between).map(|(format, text)| {
                    let (steps, places) = steps::of(|| syntax(format, &text));
                    let read = places.map(|places| places.iter().count());
                    assert_eq!(read, Ok(entries), "{format:?}");
                    steps
                })
            });
            for (few, many) in few.into_iter().zip(many) {
                assert!(few > 1_000, "the steps are counted: {few}");
                assert!(
                    many < few * 5,
                    "{few} steps, and {many} for four times the entries"
                );
            }
        }
    }

    /// A file of too many entries, or of too long paths, is refused whole and once, with how many it holds,
    /// and the refusal repeats nothing of it. Its work ends at the bound.
    #[test]
    fn a_text_of_more_entries_than_a_definition_holds_is_too_large() {
        for (format, text) in lists("a", MOST_ENTRIES, ",") {
            let places = syntax(format, &text).map(|places| places.iter().count());
            assert_eq!(places, Ok(MOST_ENTRIES), "{format:?}");
        }
        let key = "k".repeat(1_000);
        for (texts, entries, bytes) in [
            (lists("a", MOST_ENTRIES + 1, ","), MOST_ENTRIES + 1, 0),
            (lists("a", 100_000, ","), 100_000, 0),
            (lists(&key, 1_000, ","), 1_000, 0),
            (lists(&key, 2_000, ","), 2_000, MOST_PATHS + 2 * key.len()),
        ] {
            for (format, text) in texts {
                let (steps, read) = steps::of(|| read::<serde_json::Value>(format, &text));
                let is_large = entries > MOST_ENTRIES || bytes > 0;
                let Err(unread) = read else {
                    assert!(!is_large, "{format:?}: {entries}");
                    continue;
                };
                assert!(is_large, "{format:?}: {entries}: {unread:?}");
                assert_eq!((unread.code, unread.at), (Code::TooLarge, Place::START));
                let held = format!("the file holds {entries} keys and items of lists");
                assert!(unread.message.starts_with(&held), "{}", unread.message);
                assert!(!unread.message.contains("kkk"), "{}", unread.message);
                let most = 2 * text.len() + MOST_ENTRIES * 100 + bytes;
                assert!(steps < most, "{format:?}: {steps} steps, of {most}");
            }
        }
    }

    /// A key that is a list or a mapping has no path of its own that a kind names, and counts all the same.
    #[test]
    fn a_key_that_is_no_text_counts_as_an_entry() {
        for (keys, expected) in [(100, None), (MOST_ENTRIES + 1, Some(Code::TooLarge))] {
            for key in ["[]", "{}"] {
                let text = format!("? {key}\n: 1\n").repeat(keys);
                let unread = syntax(Format::Yaml, &text).err();
                let code = unread.as_ref().map(|unread| unread.code);
                assert_eq!(code, expected, "{keys} keys `{key}`: {unread:?}");
            }
        }
    }

    /// What the aliases of a file repeat has a bound in the events of its reader, and one in text.
    #[test]
    fn aliases_that_repeat_more_than_a_definition_holds_are_too_large() {
        let long = "x".repeat(100_000);
        let list = vec!["1"; 100].join(",");
        for (anchor, aliases, expected) in [
            (format!("[{list}]"), 50, None),
            (format!("[{list}]"), 90, Some(Code::TooLarge)),
            (long.clone(), 5, None),
            (long, 15, Some(Code::TooLarge)),
        ] {
            let text = format!("a: &x {anchor}\nb: [{}]\n", vec!["*x"; aliases].join(", "));
            for (format, text) in [
                (Format::Yaml, text.clone()),
                (Format::Markdown, format!("---\n{text}---\n")),
            ] {
                let unread = read::<serde_json::Value>(format, &text).err();
                let code = unread.as_ref().map(|unread| unread.code);
                assert_eq!(code, expected, "{format:?}: {aliases}: {unread:?}");
                assert!(unread.is_none_or(|unread| !unread.message.contains("xxx")));
            }
        }
    }

    #[test]
    fn a_format_is_named_by_its_ending_and_yml_is_not_read() {
        assert_eq!(Format::of_path("router.toml"), Some(Format::Toml));
        assert_eq!(Format::of_path("swarms/a.yaml"), Some(Format::Yaml));
        assert_eq!(Format::of_path("roles/a.md"), Some(Format::Markdown));
        assert_eq!(Format::of_path("swarms/a.yml"), None);
        assert_eq!(Format::of_path("api.json"), None);
        assert_eq!(Format::of_path("noending"), None);
    }
}
