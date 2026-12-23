//! What the definition of a type of worker says of its model.
//!
//! A type is a Markdown file of Claude Code in a folder of agents: its first lines, its head, stand
//! between two lines of three dashes in YAML, name the type and may name the model that a worker of it
//! starts on. A file is found in any folder below a folder of agents, and what counts is the name that
//! it gives itself, not the one of the file.
//!
//! # The places, and where that is written
//!
//! The first place that names the type counts, in this order. The pages are those of the documentation
//! of Claude Code (<https://code.claude.com/docs/en/>), read on 2026-12-23, when its last version was
//! 2.1.354. A version is the one that its changelog names. Hive was tested with none before 2.1.332, so
//! all but the last to come hold in each version that it was tested with.
//!
//! | | Place | Source | Since |
//! |---|---|---|---|
//! | 1 | the folder of agents in the managed settings of an organisation | sub-agents, the scope of a subagent | |
//! | 2 | the command line of the session (`--agents`) | the same | |
//! | 3 | the project: [`FOLDER`] of the folder that the session runs in, and of each above it up to the root of the repository, the nearest first | the same | |
//! | | in a worktree whose root has none of its own, that of the main checkout | worktrees, "Untracked skills, agents, and commands" | 2.1.47 |
//! | | a folder that `--add-dir` or `/add-dir` adds, "alongside" those of the project | sub-agents; permissions, additional directories | |
//! | | a folder that `.claude/settings.local.json` lists | permissions, additional directories | 2.1.349 |
//! | 4 | the person: [`OF_THE_PERSON`] of the configuration folder | sub-agents | |
//! | 5 | a plugin, whose types have a colon in their names, as no other has | sub-agents | 2.1.218 |
//! | | the types that the harness brings itself, over which each of the above stands | sub-agents | |
//!
//! A session that the desktop app starts in a worktree reads the main checkout in the place of the
//! worktree (worktrees). Hive starts none that way.
//!
//! The name in a call may be written in other capitals and with other separators than the one of the
//! type (2.1.140). Where two types differ in no more than that, and two files of one place give one name
//! (2.1.330), no page says which one starts, so their model is known only where they agree.
//!
//! # What is known, and what is not
//!
//! **A place that is not known ends the search** ([`model_of`]). The next place never answers for it,
//! since its model may be the cheaper one, and a budget would weigh the worker by a model that never
//! ran. So the caller says of each place, in the order above, whether it is absent, was read, or was not
//! read ([`Place`]). Only an absent place, and one of which every file is understood, lead on. A place
//! that the caller knows of and does not look into, as the main checkout behind a worktree, is one that
//! was not read.
//!
//! **A file is understood whole or not at all** ([`read`]). The harness passes over a file whose head does
//! not parse, and Hive has no reader of YAML. So this module holds a short list of the forms in which
//! such heads are written, and judges a head line by line:
//!
//! - an empty line, and a remark that begins its line;
//! - a key of ASCII letters, digits, `_` and `-`, a colon, a space, and a value on the same line: words,
//!   a text in quotes, or words and texts in quotes between brackets, with commas;
//! - a key with `|`, `>`, `|-` or `>-` and the lines of its text below, none less deep than the first;
//! - a key with nothing behind it, and below it items behind `- `, all at one depth, each of them words or
//!   a text in quotes.
//!
//! **One line of another form, anywhere in the head, makes the whole definition not known**
//! ([`Reading::NotKnown`]). It may define any type, so no type is known then that no nearer place defines.
//! "No type" is said only of a file with no head, and of a head that was understood whole and has no name
//! or no description. A mark of the encoding before the first line is read past, as the harness does since
//! 2.1.239.
//!
//! **What is given up by that** is every other form of YAML, also where it is right: members below a key,
//! as `hooks` and `mcpServers` have them, an object in braces, words or a text in quotes that go on on the
//! next line, a blank or a sign but `_`, `-`, `.` and `/` in the words between brackets, as
//! `[Bash(git:*)]` has it, a remark behind a value, a key in quotes, a tab, a line of blanks alone, a
//! blank other than the space, an escape in quotes but `\n`, `\t`, `\"` and `\\`, and three dashes within
//! the head. So is a head of more than 64 KB, which the harness does not load from a project since 2.1.340
//! and loads elsewhere, and a name that it may take for no text or for none of a type. One such file in a
//! project leaves each type of the person and of the harness not known there.
//!
//! **What this leaves out.** An environment that names the model of each worker
//! (`CLAUDE_CODE_SUBAGENT_MODEL`) stands behind a definition that names one and before one that names
//! none (2.1.251), and with `CLAUDE_CODE_SUBAGENT_MODEL_FORCE` before both (2.1.257). An organisation or a
//! command line that defines a type of the same name is seen only where the caller says so. So the model
//! that is read here is the one that a budget weighs a worker by before it starts, and never the one that
//! ran: the result of the call says that ([`super::worker::ran`]).

use std::iter::{Copied, Peekable};
use std::slice::Iter;

use hive_core::placement::DialSetting;

use super::worker::is_same;

/// The folder of the definitions of a project, below a folder of it.
pub const FOLDER: [&str; 2] = [".claude", "agents"];

/// The folder of the definitions of the person, below the configuration folder.
pub const OF_THE_PERSON: &str = "agents";

/// The line before and after what a file says of its type.
const FENCE: &str = "---";

/// The mark that some editors write before the first character of a file.
const MARK: char = '\u{feff}';

/// The most characters of the name of a type.
const NAME_MOST: usize = 256;

/// The most bytes of a head that the harness loads from every place.
const HEAD_MOST: usize = 64 * 1024;

/// The word for the model of the agent that spawns the worker.
const INHERIT: &str = "inherit";

/// The words that stand for no text in YAML, or in one of its versions, in small letters.
const NO_TEXTS: [&str; 10] = [
    "null", "true", "false", "yes", "no", "on", "off", "y", "n", "nan",
];

/// The model that a worker of a type starts on where its call names none.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Model {
    /// The one of the agent that spawns it: the definition names none, or says `inherit`.
    OfTheAgent,
    /// This one, by its id or by a short name.
    Named(DialSetting),
    /// Nobody can say which.
    Unclear,
}

/// A type of worker, as its definition says it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Definition {
    /// The name of the type.
    pub name: String,
    /// The model.
    pub model: Model,
}

/// What a file of a folder of agents defines.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Reading {
    /// No type: the file has no head, or one that was understood whole and gives no name or no
    /// description.
    Nothing,
    /// This type.
    Type(Definition),
    /// Nobody can say it here. The file may define any type, or none.
    NotKnown,
}

/// One place that may define a type, in the order of the harness (the module doc).
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Place {
    /// It does not stand.
    Absent,
    /// It was listed whole, and this is what each of its files defines. A file that did not read is
    /// [`Reading::NotKnown`].
    Read(Vec<Reading>),
    /// It stands, or may stand, and nobody looked into it.
    NotRead,
}

/// What a file of a folder of agents defines, by its whole text (the module doc).
pub fn read(text: &str) -> Reading {
    let text = text.strip_prefix(MARK).unwrap_or(text);
    let lines: Vec<&str> = text.lines().collect();
    let Some((&FENCE, below)) = lines.split_first() else {
        // What begins with a fence in another way may be a head to the harness.
        let blank = |letter: char| letter.is_whitespace() || letter == MARK;
        let is_head = text.trim_start_matches(blank).starts_with(FENCE);
        return if is_head {
            Reading::NotKnown
        } else {
            Reading::Nothing
        };
    };
    let end = below.iter().position(|line| *line == FENCE);
    let head = end.and_then(|end| below.get(..end));
    head.and_then(defined).unwrap_or(Reading::NotKnown)
}

/// What a head defines, or `None` where nobody can say it.
fn defined(head: &[&str]) -> Option<Reading> {
    let long = head.iter().map(|line| line.len() + 2).sum::<usize>() >= HEAD_MOST;
    if long || !head.iter().all(|line| is_clean(line)) {
        return None;
    }
    let members = members(head)?;
    let value = |key: &str| {
        members
            .iter()
            .find(|(of, _)| *of == key)
            .map(|(_, value)| value)
    };
    let (Some(name), Some(description)) = (value("name"), value("description")) else {
        return Some(Reading::Nothing);
    };
    let name = name.text().filter(|name| is_name(name))?;
    let is_described = match description {
        Value::Words(words) => is_text(words),
        // One of blanks alone, which an escape may write, may be none to the harness.
        Value::Quoted(text) => {
            let first = text.trim_start().chars().next();
            first.is_some_and(|first| first != '\\')
        }
        Value::Block => true,
        Value::List => false,
    };
    if !is_described {
        return None;
    }
    let model = match value("model") {
        None => Model::OfTheAgent,
        Some(model) => match model.text() {
            Some(INHERIT) => Model::OfTheAgent,
            Some(model) if is_model(model) => {
                DialSetting::from_reported(model).map_or(Model::Unclear, Model::Named)
            }
            _ => Model::Unclear,
        },
    };
    Some(Reading::Type(Definition {
        name: name.to_owned(),
        model,
    }))
}

/// Whether a line of a head holds only signs that stand for themselves in every reader: no tab, no sign
/// of control, no blank but the space, no mark, and no fence. A line of blanks alone is none.
fn is_clean(line: &str) -> bool {
    let odd = |letter: char| {
        letter != ' '
            && (letter.is_whitespace()
                || letter.is_control()
                || matches!(letter, MARK | '\u{fffe}' | '\u{ffff}'))
    };
    let blank = !line.is_empty() && line.trim_start_matches(' ').is_empty();
    !(blank || line.contains(odd) || line.contains(FENCE))
}

/// The value of a member of a head.
enum Value<'a> {
    /// Words without quotes.
    Words(&'a str),
    /// A text in quotes, as it is written between them.
    Quoted(&'a str),
    /// A text below its key, which is never empty.
    Block,
    /// A list.
    List,
}

impl<'a> Value<'a> {
    /// The value as one short text, or `None` where it is none, may be none to YAML, or holds a sign that
    /// stands for another.
    fn text(&self) -> Option<&'a str> {
        match self {
            Value::Words(words) => Some(*words).filter(|words| is_text(words)),
            Value::Quoted(text) => Some(*text).filter(|text| !text.contains(['\\', '\''])),
            Value::Block | Value::List => None,
        }
    }
}

/// The members of a head by their keys, or `None` where a line of it is of none of the forms.
fn members<'a>(head: &[&'a str]) -> Option<Vec<(&'a str, Value<'a>)>> {
    let mut members: Vec<(&str, Value<'_>)> = Vec::new();
    let mut lines = head.iter().copied().peekable();
    while let Some(line) = lines.next() {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (key, rest) = line.split_once(':')?;
        if !is_key(key) || members.iter().any(|(of, _)| *of == key) {
            return None;
        }
        if !(rest.is_empty() || rest.starts_with(' ')) {
            return None;
        }
        let value = match rest.trim_matches(' ') {
            "" => items(&mut lines)?,
            "|" | ">" | "|-" | ">-" => block(&mut lines)?,
            text => list(text).or_else(|| scalar(text))?,
        };
        members.push((key, value));
    }
    Some(members)
}

/// The lines below a head's line.
type Below<'l, 'a> = Peekable<Copied<Iter<'l, &'a str>>>;

/// The items below a key, at least one, all at one depth.
fn items<'a>(lines: &mut Below<'_, 'a>) -> Option<Value<'a>> {
    let mut at = None;
    while let Some(line) = lines.next_if(|line| line.trim_start_matches(' ').starts_with("- ")) {
        let item = line.trim_start_matches(' ');
        let depth = line.len() - item.len();
        if depth != *at.get_or_insert(depth) {
            return None;
        }
        scalar(item.strip_prefix("- ")?.trim_matches(' '))?;
    }
    at.map(|_| Value::List)
}

/// The text below a key, at least one line, none less deep than the first.
fn block<'a>(lines: &mut Below<'_, 'a>) -> Option<Value<'a>> {
    let mut first = None;
    while let Some(line) = lines.next_if(|line| line.is_empty() || line.starts_with(' ')) {
        let depth = line.len() - line.trim_start_matches(' ').len();
        if !line.is_empty() && depth < *first.get_or_insert(depth) {
            return None;
        }
    }
    first.map(|_| Value::Block)
}

/// Words or texts in quotes between brackets, with commas. The words of such a list hold no sign.
fn list(text: &str) -> Option<Value<'_>> {
    let inside = text.strip_prefix('[')?.strip_suffix(']')?;
    let is_word = |item: &str| {
        let is_plain = |letter: char| letter.is_ascii_alphanumeric() || "_-./".contains(letter);
        item.starts_with(|first: char| first.is_ascii_alphanumeric()) && item.chars().all(is_plain)
    };
    let is_item = |item: &str| is_word(item) || quoted(item).is_some();
    let whole = inside.trim_matches(' ').is_empty()
        || inside
            .split(',')
            .all(|item| is_item(item.trim_matches(' ')));
    whole.then_some(Value::List)
}

/// Words, or a text in quotes, that stand on one line.
fn scalar(text: &str) -> Option<Value<'_>> {
    if let Some(inside) = quoted(text) {
        return Some(Value::Quoted(inside));
    }
    // The signs with which words cannot begin (YAML 1.2.2, 5.3), and what ends them.
    let is_sign = |first: char| "-?:,[]{}#&*!|>'\"%@`".contains(first);
    let ends = text.contains(": ") || text.contains(" #") || text.ends_with(':');
    (!text.is_empty() && !text.starts_with(is_sign) && !ends).then_some(Value::Words(text))
}

/// What stands between two quotes that hold the whole text: a quote within single ones is written twice,
/// and within double ones a backslash begins one of four escapes.
fn quoted(text: &str) -> Option<&str> {
    let between = |quote: char| text.strip_prefix(quote)?.strip_suffix(quote);
    if let Some(inside) = between('\'') {
        return (!inside.replace("''", "").contains('\'')).then_some(inside);
    }
    let inside = between('"')?;
    let mut rest = inside.replace("\\\\", "");
    for escape in ["\\\"", "\\n", "\\t"] {
        rest = rest.replace(escape, "");
    }
    (!rest.contains(['"', '\\'])).then_some(inside)
}

/// Whether a key is a plain one.
fn is_key(key: &str) -> bool {
    let is_plain = |letter: char| letter.is_ascii_alphanumeric() || matches!(letter, '_' | '-');
    key.starts_with(|first: char| first.is_ascii_alphabetic()) && key.chars().all(is_plain)
}

/// Whether words are surely a text in YAML: no number, no date and none of [`NO_TEXTS`].
fn is_text(words: &str) -> bool {
    let may_count = |first: char| first.is_ascii_digit() || matches!(first, '+' | '.' | '~' | '=');
    !words.starts_with(may_count) && !NO_TEXTS.iter().any(|no| no.eq_ignore_ascii_case(words))
}

/// Whether the harness surely takes a text for the name of a type.
fn is_name(name: &str) -> bool {
    let is_whole = !name.is_empty() && name.trim_matches(' ') == name;
    is_whole && !name.starts_with('-') && !name.contains(':') && name.chars().count() <= NAME_MOST
}

/// Whether a text may name a model. The harness knows its models by small letters, and nobody says what it
/// makes of another text.
fn is_model(model: &str) -> bool {
    let of_a_name = |letter: char| {
        letter.is_ascii_lowercase() || letter.is_ascii_digit() || "-._:/@[]".contains(letter)
    };
    !model.is_empty() && model.chars().all(of_a_name)
}

/// The model of a type by the places that may define it, in the order of the harness (the module doc),
/// and by the types that the harness brings itself. `None` where all of them are known and none defines
/// the type.
///
/// Two files that give it one name in two spellings define two types, and which of them a call means is
/// not written. Of two files of one place that give it the same name the harness takes one, and does not
/// say which. In both cases the model is the one that all of them say, and else nobody can say it.
pub fn model_of(kind: &str, places: &[Place]) -> Option<Model> {
    let own = built_in(kind);
    let mut found: Vec<(&str, &Model)> = Vec::new();
    for place in places {
        // Where a nearer place gives this very name, nothing of this one stands before it.
        let above = found.len();
        let is_given = found.iter().any(|(name, _)| *name == kind);
        let files = match place {
            Place::Absent => continue,
            Place::Read(files) => files.as_slice(),
            Place::NotRead if is_given => continue,
            Place::NotRead => return Some(Model::Unclear),
        };
        for file in files {
            let (name, model) = match file {
                Reading::Type(of) => (of.name.as_str(), &of.model),
                Reading::NotKnown if !is_given => return Some(Model::Unclear),
                Reading::NotKnown | Reading::Nothing => continue,
            };
            let model = if is_same(name, kind) {
                model
            } else if may_be_same(name, kind) {
                &Model::Unclear
            } else {
                continue;
            };
            let nearer = found.get(..above).unwrap_or_default();
            if !nearer.iter().any(|(of, _)| *of == name) {
                found.push((name, model));
            }
        }
    }
    let own = own.as_ref();
    let own = own.filter(|(name, _)| !found.iter().any(|(of, _)| of == name));
    found.extend(own.map(|(name, model)| (*name, model)));
    let (_, first) = found.first()?;
    let agree = found.iter().all(|(_, model)| model == first);
    Some(if agree {
        (*first).clone()
    } else {
        Model::Unclear
    })
}

/// Whether two names, of which one is not ASCII, are one but for capitals and separators. Nobody says
/// whether the harness takes them for one type.
fn may_be_same(one: &str, other: &str) -> bool {
    let letters = |name: &str| -> String {
        let letters = name.chars().filter(|letter| letter.is_alphanumeric());
        letters.flat_map(char::to_lowercase).collect()
    };
    !(one.is_ascii() && other.is_ascii()) && letters(one) == letters(other)
}

/// The type that Claude Code brings itself under a name, with its model, by the page sub-agents.
///
/// `Explore` runs on the model of its agent, but on Opus for some accounts where that is Fable. It is
/// said to run on the one of its agent then too, which is the dearer one.
fn built_in(kind: &str) -> Option<(&'static str, Model)> {
    let named = |name: &str| DialSetting::from_reported(name).map_or(Model::Unclear, Model::Named);
    let brings = [
        ("general-purpose", Model::OfTheAgent),
        ("claude", Model::OfTheAgent),
        ("Explore", Model::OfTheAgent),
        ("Plan", Model::OfTheAgent),
        ("claude-code-guide", named("haiku")),
        ("web-fetch", named("haiku")),
        ("statusline-setup", named("sonnet")),
    ];
    brings.into_iter().find(|(name, _)| is_same(name, kind))
}

#[cfg(test)]
mod tests {
    use hive_core::strategy::config;
    use proptest::option;
    use proptest::prelude::*;
    use proptest::sample::select;

    use super::*;

    /// Where the rules are stated.
    const RULES: &str = "the module doc of crates/hive-claude/src/versions/definition.rs";

    fn named(text: &str) -> Model {
        Model::Named(DialSetting::from_reported(text).expect("a model of a test"))
    }

    fn definition(name: &str, model: Model) -> Reading {
        Reading::Type(Definition {
            name: name.to_owned(),
            model,
        })
    }

    /// A file with these lines at its top.
    fn file(head: &str) -> String {
        format!("---\n{head}\n---\n\nmodel: opus\nYou review code.\n")
    }

    /// Definitions as people write them, the first of them after those of the harness's own page.
    #[test]
    fn the_definitions_that_people_write_are_read() {
        for (head, model) in [
            (
                "name: reviewer\ndescription: Scans files (all of them), and says why. Use it after a change.\ntools: Read, Grep, Bash(git:*)\nmodel: sonnet",
                named("sonnet"),
            ),
            (
                "name: reviewer\ndescription: Implements endpoints\nskills:\n  - api-conventions\n  - \"error: handling\"\nautoCompactWindow: 200000\nmodel: inherit",
                Model::OfTheAgent,
            ),
            (
                "name: \"reviewer\"\ndescription: \"Use it when:\\n\\n<example>\\nuser: \\\"Go\\\"\\n</example>\"\ntools: [Read, \"Bash(git:*)\", mcp__one]\nmodel: 'claude-opus-5-5'",
                named("claude-opus-5-5"),
            ),
            (
                "# Of the team\nname: reviewer\n\ndescription: |\n  Reviews: all of it.\n\n    - and # deeper\n  model: opus\nmodel: claude-sonnet-5[1m]  ",
                named("claude-sonnet-5[1m]"),
            ),
            (
                "name: reviewer\ndescription: >-\n    It's folded.\ntools:\n- Read\n- Grep\ncolor: blue",
                Model::OfTheAgent,
            ),
        ] {
            let text = file(head);
            let wanted = definition("reviewer", model);
            assert_eq!(read(&text), wanted, "{head}: {RULES}");
            assert_eq!(read(&text.replace('\n', "\r\n")), wanted, "{head}: {RULES}");
            // Editors of Windows write the mark, and the harness reads past it.
            assert_eq!(read(&format!("{MARK}{text}")), wanted, "{head}: {RULES}");
        }
    }

    /// Lines that hold a form outside the list, some of which the harness reads and some of which it
    /// does not. Each stands between two members of a head.
    const OTHER_LINES: [&str; 54] = [
        // A name, a description or a model that a reader of plain lines does not see.
        "name\t: reviewer",
        "description\t: Reviews.",
        "\u{feff}name: reviewer",
        "\"name\": reviewer",
        "'model': opus",
        "\"n\\u0061me\": reviewer",
        " name: reviewer",
        "\tname: reviewer",
        "name : reviewer",
        "name:reviewer",
        "{name: reviewer, description: Reviews.}",
        "? name\n: reviewer",
        "!!str name: reviewer",
        "<<: {name: reviewer}",
        // Values that go on, or that end before the line does.
        "other: one\n  two",
        "other: one\n\n  two",
        "other: \"one\n  two\"",
        "other: [one,\n  two]",
        "other: one # two",
        "other: \"one\" # two",
        "other: \"one\" two",
        "other: [one] two",
        "other: [one, {two: 3}]",
        "other: [one, ]",
        "other: [one",
        "other: {one: 2}",
        "other: \"one",
        "other: 'it's'",
        "other: \"\\q\"",
        "other: \"\\\\\"\"",
        "other: one: two",
        "other: one:",
        "other: - one",
        "other: *one",
        "other: &one two",
        "other: @one",
        "other: |2\n  one",
        "other: one\nother: one",
        // Nothing behind a key, members below one, and lists and texts that end otherwise.
        "other:",
        "other:\n  one: two",
        "other:\n  - one\n   - two",
        "other:\n  - one: two",
        "other: |",
        "other: |\n    one\n  two",
        "other: |\n  one\n     ",
        "other: >\n   \n  one",
        // No member at all.
        "  ",
        "one",
        "- one",
        "...",
        "other: one --- two",
        // Signs that one reader takes for a blank or for the end of a line, and another does not.
        "other: one\u{a0}",
        "other: one\rtwo",
        "other: one\u{ffff}",
    ];

    /// The member `key` of a head in one of the forms, where `listed` says so also as a list.
    fn member(key: &'static str, listed: bool) -> impl Strategy<Value = String> {
        let words = "Uses [a-z0-9,./()'é ]{0,20}[a-z]";
        (words, 0..if listed { 7 } else { 4 }).prop_map(move |(words, form)| match form {
            0 => format!("{key}: {words}"),
            1 => format!("{key}:  \"{words}: \\\"a\\\" # \\\\ \\n\"  "),
            2 => format!("{key}: '{} #: '", words.replace('\'', "''")),
            3 => format!("{key}: >-\n\n  {words}: # a\n\n     - {words}  \n  name: b"),
            4 => format!("{key}:\n  - {words}\n  - \"a: b\""),
            5 => format!("{key}: [Read, \"Bash(a:*)\" , mcp__a-b]"),
            _ => format!("{key}: 2026-12-23"),
        })
    }

    /// A model as it is written behind its key, with what it says.
    fn models() -> impl Strategy<Value = (&'static str, Model)> {
        select(vec![
            ("opus", named("opus")),
            ("\"haiku\"", named("haiku")),
            ("'claude-sonnet-5[1m]' ", named("claude-sonnet-5[1m]")),
            ("inherit", Model::OfTheAgent),
            ("Inherit", Model::Unclear),
            ("Opus", Model::Unclear),
            ("null", Model::Unclear),
            ("5", Model::Unclear),
            ("\"\"", Model::Unclear),
            ("\"op\\tus\"", Model::Unclear),
            ("opus and more", Model::Unclear),
            ("[opus]", Model::Unclear),
            ("|\n  opus", Model::Unclear),
        ])
    }

    proptest! {
        #![proptest_config(config())]

        /// The one rule: a head of the listed forms says what it says, and a single line of another form
        /// at any place in it leaves the definition not known, whatever stands beside that line.
        #[test]
        fn a_head_is_understood_whole_or_not_at_all(
            name in option::weighted(0.8, select(vec!["reviewer", "\"reviewer\"", "'reviewer'  "])),
            description in option::weighted(0.8, member("description", false)),
            model in option::of(models()),
            more in (option::of(member("tools", true)), option::of(member("x_Y-2", true))),
            remark in option::of(select(vec!["", "# model: opus"])),
            (order, other, at) in (any::<u64>(), select(OTHER_LINES.to_vec()), any::<prop::sample::Index>()),
            (windows, marked) in any::<(bool, bool)>(),
        ) {
            let mut lines: Vec<String> = Vec::new();
            lines.extend(name.map(|name| format!("name: {name}")));
            lines.extend(description.clone());
            lines.extend(model.clone().map(|(text, _)| format!("model: {text}")));
            lines.extend([more.0, more.1].into_iter().flatten());
            lines.extend(remark.map(str::to_owned));
            lines.sort_by_key(|line| line.bytes().fold(order, |sum, byte| {
                sum.rotate_left(5) ^ u64::from(byte)
            }));
            let written = |lines: &[String]| {
                let text = file(&lines.join("\n"));
                let text = if windows { text.replace('\n', "\r\n") } else { text };
                if marked { format!("{MARK}{text}") } else { text }
            };
            let wanted = match (name, description) {
                (Some(_), Some(_)) => {
                    definition("reviewer", model.map_or(Model::OfTheAgent, |(_, model)| model))
                }
                _ => Reading::Nothing,
            };
            prop_assert_eq!(read(&written(&lines)), wanted, "{:?}: {}", &lines, RULES);
            lines.insert(at.index(lines.len() + 1), other.to_owned());
            prop_assert_eq!(read(&written(&lines)), Reading::NotKnown, "{:?}: {}", &lines, RULES);
        }
    }

    #[test]
    fn a_name_or_a_description_that_the_harness_may_not_take_leaves_the_definition_not_known() {
        let long = "a".repeat(NAME_MOST + 1);
        for name in [
            "null",
            "5",
            "True",
            "~",
            "\"\"",
            "\" reviewer\"",
            "\"re\\tviewer\"",
            "\"-reviewer\"",
            "plugin:reviewer",
            "[reviewer]",
            "|\n  reviewer",
            long.as_str(),
        ] {
            let head = format!("name: {name}\ndescription: Reviews.");
            assert_eq!(read(&file(&head)), Reading::NotKnown, "{name:?}: {RULES}");
        }
        for description in [
            "null",
            "5",
            "\"\"",
            "'  '",
            "\" \\n\"",
            "[]",
            "\n  - Reviews.",
        ] {
            let head = format!("name: reviewer\ndescription: {description}");
            assert_eq!(
                read(&file(&head)),
                Reading::NotKnown,
                "{description:?}: {RULES}"
            );
        }
        let most = "a".repeat(NAME_MOST);
        let text = file(&format!("name: {most}\ndescription: Reviews."));
        assert_eq!(read(&text), definition(&most, Model::OfTheAgent), "{RULES}");
        // The harness loads a long head from one place and not from another.
        let of_length = |length: usize| {
            let tools = "a".repeat(length);
            read(&file(&format!(
                "name: reviewer\ndescription: Reviews.\ntools: {tools}"
            )))
        };
        assert_eq!(of_length(HEAD_MOST), Reading::NotKnown, "{RULES}");
        assert_eq!(
            of_length(HEAD_MOST - 100),
            definition("reviewer", Model::OfTheAgent)
        );
    }

    #[test]
    fn a_file_with_no_head_defines_no_type_and_one_whose_head_begins_or_ends_otherwise_is_not_known()
     {
        let head = "name: reviewer\ndescription: Reviews.";
        for text in [
            String::new(),
            "# Notes on the agents\n\n---\n\nname: reviewer\n".to_owned(),
            format!("# Notes\n{head}\n---\n"),
            "---\n---\n".to_owned(),
            file("title: Notes\ndescription: Reviews."),
            file("name: reviewer"),
        ] {
            assert_eq!(read(&text), Reading::Nothing, "{text:?}: {RULES}");
        }
        for text in [
            format!("\n---\n{head}\n---\n"),
            format!("{MARK}{MARK}---\n{head}\n---\n"),
            format!("--- \n{head}\n---\n"),
            format!("----\n{head}\n---\n"),
            format!("---\n{head}\n--- \n---\n"),
            format!("---\n{head}\n"),
        ] {
            assert_eq!(read(&text), Reading::NotKnown, "{text:?}: {RULES}");
        }
    }

    #[test]
    fn the_first_place_that_defines_a_type_says_its_model() {
        let near = Place::Read(vec![
            definition("reviewer", named("haiku")),
            definition("writer", named("opus")),
            Reading::Nothing,
        ]);
        let above = Place::Read(vec![
            definition("reviewer", named("sonnet")),
            definition("Writer", named("opus")),
            definition("tester", Model::OfTheAgent),
            definition("Explore", named("haiku")),
        ]);
        let person = Place::Read(vec![
            definition("tester", named("opus")),
            definition("twice", named("opus")),
            definition("twice", named("opus")),
            definition("either", named("opus")),
            definition("either", named("haiku")),
            definition("Tested", named("haiku")),
            definition("tested", named("opus")),
            definition("plan", named("haiku")),
            definition("claude", Model::Unclear),
            definition("Prüfer", named("haiku")),
            definition("code-reviewer", named("haiku")),
        ]);
        let places = [near, Place::Absent, Place::Read(Vec::new()), above, person];
        for (kind, wanted) in [
            ("reviewer", Some(named("haiku"))),
            ("Reviewer", Some(named("haiku"))),
            ("writer", Some(named("opus"))),
            ("tester", Some(Model::OfTheAgent)),
            ("twice", Some(named("opus"))),
            ("either", Some(Model::Unclear)),
            // Two spellings are two types, and which one a call means is not written.
            ("tested", Some(Model::Unclear)),
            ("Tested", Some(Model::Unclear)),
            // A definition stands over the type of the harness, by the same name.
            ("Explore", Some(named("haiku"))),
            ("Plan", Some(Model::Unclear)),
            ("claude", Some(Model::Unclear)),
            ("web-fetch", Some(named("haiku"))),
            ("Prüfer", Some(named("haiku"))),
            ("prüfer", Some(Model::Unclear)),
            ("Code Reviewer", Some(named("haiku"))),
            ("code.reviewer", None),
            ("nobody", None),
        ] {
            assert_eq!(model_of(kind, &places), wanted, "{kind}: {RULES}");
        }
    }

    /// The case of each: the nearer file is not understood, and the farther one, or the harness
    /// itself, has the type on a cheaper model.
    #[test]
    fn a_place_that_is_not_known_ends_the_search_and_the_next_never_answers_for_it() {
        let person = || Place::Read(vec![definition("reviewer", named("haiku"))]);
        for nearer in [
            Place::NotRead,
            Place::Read(vec![Reading::NotKnown]),
            Place::Read(vec![
                definition("reviewer", named("haiku")),
                Reading::NotKnown,
            ]),
        ] {
            let case = format!("{nearer:?}");
            let model = model_of("reviewer", &[nearer, person()]);
            assert_eq!(model, Some(Model::Unclear), "{case}: {RULES}");
        }
        for (nearer, kinds) in [
            (
                Place::NotRead,
                &["web-fetch", "general-purpose", "nobody"][..],
            ),
            (
                Place::Read(vec![Reading::NotKnown]),
                &["web-fetch", "nobody"][..],
            ),
        ] {
            for kind in kinds {
                let model = model_of(kind, std::slice::from_ref(&nearer));
                assert_eq!(model, Some(Model::Unclear), "{kind} {nearer:?}: {RULES}");
            }
        }
        // A place behind the one that gives this very name is not asked, whatever it is.
        for farther in [Place::NotRead, Place::Read(vec![Reading::NotKnown])] {
            let places = [person(), farther];
            assert_eq!(
                model_of("reviewer", &places),
                Some(named("haiku")),
                "{RULES}"
            );
            assert_eq!(
                model_of("Reviewer", &places),
                Some(Model::Unclear),
                "{RULES}"
            );
        }
    }

    #[test]
    fn a_type_that_the_harness_brings_has_the_model_that_its_page_says() {
        for (kind, wanted) in [
            ("general-purpose", Some(Model::OfTheAgent)),
            ("claude", Some(Model::OfTheAgent)),
            ("Explore", Some(Model::OfTheAgent)),
            ("explore", Some(Model::OfTheAgent)),
            ("Plan", Some(Model::OfTheAgent)),
            ("web-fetch", Some(named("haiku"))),
            ("claude-code-guide", Some(named("haiku"))),
            ("statusline-setup", Some(named("sonnet"))),
            ("reviewer", None),
            ("fork", None),
        ] {
            assert_eq!(model_of(kind, &[]), wanted, "{kind}: {RULES}");
            assert_eq!(model_of(kind, &[Place::Absent]), wanted, "{kind}: {RULES}");
        }
    }
}
