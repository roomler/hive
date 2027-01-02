//! The scrubber: the one door through which a recording of a real session enters the repository.
//!
//! # A recording
//!
//! A recording is a folder outside the repository that holds what one real session of a harness
//! put on each of its surfaces, as it put it:
//!
//! ```text
//! recording.json      the harness, its version, the system, and the surfaces that were recorded
//! hooks.jsonl         one line for each hook: its point, its input, and the answer it got
//! status-line.jsonl   one line for each input of the status-line command
//! stream.jsonl        the lines of the JSON stream
//! transcript.jsonl    the transcript file
//! telemetry.jsonl     one line for each telemetry request, its body as JSON
//! ```
//!
//! The scrubber reads such a folder and writes a fixture: the same files, the same lines, the
//! same types, the keys that its rules name, and no key or value of the recording that could be a
//! name, a path, a text or a secret.
//!
//! # The rule: what is not known to be harmless is replaced
//!
//! A value is kept only where a rule says that its key holds one of a closed set of words of the
//! harness, a number or a flag ([`Class::Keep`]). Every other string is replaced by its class, so
//! a key that a new release of a harness adds is scrubbed before anyone knows what it holds. A key
//! is kept only where a rule names it, and every other key becomes an invented word, so an object
//! keyed by a path, a host, a person or a date keeps none of them.
//!
//! A kept text has the form of a word of a harness ([`is_word_of_a_harness`]): one to 64 ASCII
//! letters, digits, `_`, `-`, `.` and `:`. A kept text of any other form fails the scrub, so a
//! field that a harness widens is never kept whole, as a system described with its host. A field
//! whose form a harness widens with names of its own gets a class that keeps only the part that is
//! known: the name of a tool ([`Class::Tool`]) and of a model ([`Class::Model`]). A name that a
//! person gives where a word of the harness stands, as a deployment of a model that a provider
//! lets them name, has the form of a word and is kept: a harness that writes one needs a rule of
//! the class of a name there.
//!
//! A field whose words a harness writes as a phrase of its own, words joined by spaces, as the list
//! of background sessions of Claude Code says `permission prompt`, gets a rule that names each of
//! those phrases ([`Class::Phrases`]). A text that is one of them, and has the form of a phrase of
//! a harness ([`is_phrase_of_a_harness`]), is kept whole. The list is closed: every other text
//! under the rule, a single word included, is replaced as a text ([`Class::Text`]), as where no rule
//! names its key, so a word or a phrase that a new release adds, or a name that the field holds, is
//! kept only once a rule names it.
//!
//! | Class | Replaced by |
//! |---|---|
//! | [`Class::Id`] | an id of the same form, made from the count of the ids seen: each digit a digit, each letter a letter from `a` to `f` in its case, every other character kept. The same id gives the same id everywhere in one recording, so that what referred to each other still does, and two ids stay two |
//! | [`Class::Path`] | a path of the same depth and the same separators under an invented home, with the ending of its file name kept where it is one of [`ENDINGS`]: the owner of a home folder becomes the invented one, a drive and a part of fewer than two characters stay, and every other part becomes an invented word, the same for the same part, with its leading dot. An ending of no known kind is replaced as a part |
//! | [`Class::Tool`] | the name of a tool kept where it is a word of a harness and has no `__`. A name of parts joined by `__`, as a harness names the tools of an MCP server (`mcp__server__tool`), keeps a first part `mcp`, and every other part becomes an invented word, the same for the same part |
//! | [`Class::Model`] | the model's own name, after the last `/`, kept where it is a word of a harness, alone or with a version of digits after `@`. Every part before it, of the path or of the ARN of the provider that serves it, becomes an invented word, the same for the same part |
//! | [`Class::Name`] | the next name of the kit's list of invented names of its sort: a person, a node, a project, an account |
//! | [`Class::Text`] | words of the kit's list of invented words, as many lines as the text had and as many words on each |
//! | [`Class::Time`] | the time moved by whole seconds so that the first time that the scrubber reads falls in the first second of the kit's base time ([`BASE_MS`]), and every difference is kept |
//! | [`Class::Secret`] | the word `<secret>` |
//!
//! A number that is not kept becomes `0`, an id that is a number becomes its count, and a time that
//! is a number moves as a time does, read in seconds, milliseconds, microseconds or nanoseconds by
//! its size. A flag, a null and an empty text are kept under every class: they hold nothing. A time
//! that is a text is read in the form of RFC 3339 and written in UTC with `Z`, with the fraction of
//! its second as it was. A text under the class of a time that is no time is replaced as a text.
//!
//! # The rules of a harness
//!
//! A rule names the path of a value from the root of its line: its keys joined by `.`, `*` for any
//! one key, and `[]` after a key for the items of its list, as in `surfaces[]` or
//! `content[].text`. It names a value that is no object and no list: the values inside an object
//! or a list have paths of their own, so a key that a release adds under a known one is scrubbed
//! as well. The first rule that names a path gives its class.
//!
//! A key is kept where a rule names it as it is, at its depth, after steps that name the keys
//! above it. A key at a `*`, and every key that no rule names, becomes an invented word of a count
//! of its own: the same key gives the same word in every file of the recording, two keys give two
//! words, and no word is one that a rule names, so a second scrub changes nothing. An empty key
//! holds nothing and stays. The value under a key is classed by the key as it was.
//!
//! The rules of a harness are written by the block that records it. The kit ships the rules of its
//! own dialect ([`Rules::native`]) and those of `recording.json` ([`Rules::recording`]).
//!
//! # A fixture
//!
//! [`Scrubber::folder`] reads the files of a recording in the order of [`FILES`] and refuses a
//! recording that holds any other. It builds the whole fixture before it writes a byte of it, into
//! a folder that does not exist yet. Each line of a file of lines gives one line, every line ends
//! with a line feed, and [`SCRUBBED`] says how the fixture was made: by which rules, and with what
//! report. A rule is written there as its path and the word of its class, and a rule of
//! [`Class::Phrases`] as one of the class `text` with the list of its phrases as a third item.
//!
//! # Planted values
//!
//! Before a session is recorded, known values are planted in it: in its prompt, in a file that it
//! reads, in the result of a tool, and in the name of a file and of a folder that it works in, so
//! that an object keyed by a path carries one into a key ([`planted::DOORS`]). The scrubber fails
//! where its output still holds one, and so does the check of the fixtures. It also fails where
//! its output holds a name that the machine that runs the scrub gives of itself, the name of its
//! user, of its home folder and of its host, whole and its first label, or a name of the person's
//! file outside the repository: [`Scrubber::folder`] reads them all itself
//! ([`check::own_names`]), the name of the host from the system on every system. A recording is
//! scrubbed on the machine where it was made, so that the names of the machine that runs the
//! scrub are those of the machine of the recording. It finds a planted value in any case, in hex
//! and in base64 ([`planted::holds`]), and a name as a whole word in any case. Its error names the
//! file and the line, and never what it found.

pub mod check;
pub mod words;

use std::collections::BTreeMap;
use std::fmt;
use std::fs;
use std::io;
use std::path::Path;
use std::sync::OnceLock;

use regex::Regex;
use serde::de::{self, MapAccess, SeqAccess, Visitor};
use serde::ser::{SerializeMap, SerializeSeq};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::Number;

/// The kit's base time, `2030-01-07T08:00:00Z`, in milliseconds since the Unix epoch. The first
/// time of a scrubbed recording falls in its first second.
pub const BASE_MS: i64 = 1_894_003_200_000;

/// The files of a recording, in the order in which the scrubber reads them. The first is in every
/// recording, and each other is there where its surface was recorded.
pub const FILES: &[&str] = &[
    "recording.json",
    "hooks.jsonl",
    "status-line.jsonl",
    "stream.jsonl",
    "transcript.jsonl",
    "telemetry.jsonl",
];

/// The file that the scrubber adds to a fixture. It says how the fixture was made, and the check
/// of the fixtures knows a scrubbed fixture by it.
pub const SCRUBBED: &str = "scrubbed.json";

/// The version of the form of [`SCRUBBED`]. A fixture of the form 1 was made by a scrubber that
/// kept every key, and the check of the fixtures refuses it.
pub const SCRUBBED_FORM: u64 = 2;

/// What a secret is replaced by.
pub const SECRET: &str = "<secret>";

/// What a value is, for the scrubber.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Class {
    /// One of a closed set of words of the harness, a number or a flag: kept, where a text has
    /// the form of a word of a harness.
    Keep,
    /// One of a closed set of phrases of the harness's own: each phrase that the rule names is
    /// kept whole where it has the form of a phrase of a harness ([`is_phrase_of_a_harness`]), and
    /// every other text, a single word included, is replaced as [`Class::Text`] replaces it. In
    /// [`SCRUBBED`] the rule is one of the class `text` that names its phrases.
    Phrases(&'static [&'static str]),
    /// An id, which other values may refer to.
    Id,
    /// The path of a file or of a folder.
    Path,
    /// The name of a tool, which a harness widens with the names of an MCP server and its tools:
    /// the part that is known is kept.
    Tool,
    /// The name of a model, which a harness widens with the path or the ARN of the provider that
    /// serves it: the model's own name is kept.
    Model,
    /// A name of one sort.
    Name(Sort),
    /// A text of a person, of a model or of a tool, and a value under no rule.
    Text,
    /// A time.
    Time,
    /// A key, a token or a password.
    Secret,
}

impl Class {
    /// Every class that its word names alone: a rule of [`Class::Phrases`] names its phrases
    /// beside the word `text`.
    pub const ALL: &'static [Self] = &[
        Self::Keep,
        Self::Id,
        Self::Path,
        Self::Tool,
        Self::Model,
        Self::Name(Sort::Person),
        Self::Name(Sort::Node),
        Self::Name(Sort::Project),
        Self::Name(Sort::Account),
        Self::Text,
        Self::Time,
        Self::Secret,
    ];

    /// The word of the class in [`SCRUBBED`].
    pub fn spelling(self) -> &'static str {
        match self {
            Self::Keep => "keep",
            Self::Id => "id",
            Self::Path => "path",
            Self::Tool => "tool",
            Self::Model => "model",
            Self::Name(Sort::Person) => "person",
            Self::Name(Sort::Node) => "node",
            Self::Name(Sort::Project) => "project",
            Self::Name(Sort::Account) => "account",
            Self::Text | Self::Phrases(_) => "text",
            Self::Time => "time",
            Self::Secret => "secret",
        }
    }

    /// The class of a word of [`SCRUBBED`].
    pub fn of_spelling(spelling: &str) -> Option<Self> {
        Self::ALL
            .iter()
            .copied()
            .find(|class| class.spelling() == spelling)
    }
}

/// The sort of a name.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Sort {
    /// A person.
    Person,
    /// A node.
    Node,
    /// A project.
    Project,
    /// An account with a provider.
    Account,
}

/// The rules of one harness: the class of the values under each key. A key is written as its path
/// from the root of a line, with `*` for any key and `[]` for the items of a list. A value under
/// no rule is of the class [`Class::Text`].
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Rules(pub Vec<(String, Class)>);

/// The rules of a line of the native dialect, from its root.
const NATIVE_LINE: &[(&str, Class)] = &[
    ("fake", Class::Keep),
    ("harness", Class::Keep),
    ("version", Class::Keep),
    ("session", Class::Id),
    ("parent", Class::Id),
    ("model", Class::Model),
    ("workspace", Class::Path),
    ("at_ms", Class::Time),
    ("count", Class::Keep),
    ("turn", Class::Keep),
    ("moment", Class::Keep),
    // A step with no fields is written as its name.
    ("step", Class::Keep),
    ("step.start.resumed_from", Class::Id),
    ("step.prompt.text", Class::Text),
    ("step.prompt.nobody", Class::Keep),
    ("step.spawn.session", Class::Id),
    ("step.spawn.role", Class::Text),
    ("step.request.input", Class::Keep),
    ("step.request.cache_read", Class::Keep),
    ("step.request.cache_write", Class::Keep),
    ("step.request.output", Class::Keep),
    ("step.request.takes_ms", Class::Keep),
    ("step.request.model", Class::Model),
    ("step.tool.id", Class::Id),
    ("step.tool.name", Class::Tool),
    ("step.tool.input", Class::Text),
    ("step.tool.takes_ms", Class::Keep),
    ("step.tool.ends.result.text", Class::Text),
    ("step.tool.ends.failure.text", Class::Text),
    ("step.tool.ends.refused.text", Class::Text),
    ("step.permission.id", Class::Id),
    ("step.permission.tool", Class::Tool),
    ("step.permission.input", Class::Text),
    ("step.decided.id", Class::Id),
    ("step.decided.tool", Class::Tool),
    ("step.decided.verdict", Class::Keep),
    ("step.question.id", Class::Id),
    ("step.question.text", Class::Text),
    ("step.limit.window", Class::Keep),
    ("step.limit.used_percent", Class::Keep),
    ("step.limit.resets_at_ms", Class::Time),
    ("step.await", Class::Keep),
    ("step.end.exit", Class::Keep),
    ("step.orphan.new_session", Class::Keep),
    ("step.hook.id", Class::Id),
    ("step.hook.point", Class::Keep),
    ("step.hook.exit", Class::Keep),
    ("step.over.id", Class::Id),
    ("step.state", Class::Keep),
];

impl Rules {
    /// The rules of the kit's own dialect ([`crate::fake::native`]). A line of the stream, of the
    /// transcript, of the status line and of telemetry is a [`crate::fake::native::Line`]. A line of
    /// `hooks.jsonl` holds the point of the hook, the line that the hook got as its `input`, and the
    /// [`crate::fake::native::Reply`] that answered it as its `answer`.
    pub fn native() -> Self {
        let mut rules: Vec<(String, Class)> = NATIVE_LINE
            .iter()
            .map(|(path, class)| ((*path).to_owned(), *class))
            .collect();
        rules.extend(
            NATIVE_LINE
                .iter()
                .map(|(path, class)| (format!("input.{path}"), *class)),
        );
        rules.extend(
            [
                ("point", Class::Keep),
                ("answer", Class::Keep),
                ("answer.refused.why", Class::Text),
                ("answer.rewritten.input", Class::Text),
                ("answer.held.why", Class::Text),
                ("answer.context.texts[]", Class::Text),
            ]
            .map(|(path, class)| (path.to_owned(), class)),
        );
        Self(rules)
    }

    /// The rules of `recording.json`, the same for every harness: its harness, its version, its
    /// system and its surfaces are words of the recorder, and every other value is replaced. A
    /// system that the recorder describes with more than a word, as `uname -a` does with the name
    /// of the host, fails the scrub.
    pub fn recording() -> Self {
        Self(Vec::from(
            [
                ("harness", Class::Keep),
                ("version", Class::Keep),
                ("system", Class::Keep),
                ("surfaces[]", Class::Keep),
            ]
            .map(|(path, class)| (path.to_owned(), class)),
        ))
    }
}

/// What a scrub did: how many values of each class it replaced, how many it kept, and how many
/// keys it replaced.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Report {
    /// The count of the replaced values of each class.
    pub replaced: BTreeMap<Class, u64>,
    /// The count of the kept values.
    pub kept: u64,
    /// The count of the replaced keys.
    pub keys: u64,
}

impl Report {
    fn replaced_one(&mut self, class: Class) {
        *self.replaced.entry(class).or_default() += 1;
    }
}

/// Why a scrub gave no fixture.
#[derive(Debug)]
pub enum NotScrubbed {
    /// A file did not read or write.
    Io(io::Error),
    /// A line of a file is no JSON, with its file and its number.
    NotJson(String, u64),
    /// The output still holds a planted value or a name of the machine, with its file and line.
    /// The value itself is never written.
    StillHolds(String, u64),
    /// A rule keeps a text that has not the form of a word of a harness, with its file and line.
    /// The value itself is never written.
    NotAWord(String, u64),
    /// A rule names a phrase that has not the form of a phrase of a harness, with the path of the
    /// rule. The phrase itself is never written.
    NotAPhrase(String),
}

impl fmt::Display for NotScrubbed {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => write!(f, "a file of the scrub did not read or write: {error}"),
            Self::NotJson(file, line) => write!(f, "line {line} of {file} is no JSON"),
            Self::NotAWord(file, line) => write!(
                f,
                "line {line} of {file} has a text under a rule that keeps it, and the text has not the form of a word of a harness: the field holds more than the rule knows, and needs a class that keeps only what is known"
            ),
            Self::NotAPhrase(path) => write!(
                f,
                "the rule of {path} names a phrase that has not the form of words of a harness joined by single spaces, which the check of a fixture would not read"
            ),
            Self::StillHolds(file, line) => write!(
                f,
                "line {line} of {file}, scrubbed, still holds a planted value or a name of the machine: a rule keeps it, or a key that a rule names holds it"
            ),
        }
    }
}

impl std::error::Error for NotScrubbed {}

/// The scrubber of one recording. It keeps what it replaced by what, so that the same value gets
/// the same replacement in every file of the recording.
pub struct Scrubber {
    rules: Rules,
    harness: Compiled,
    recording: Compiled,
    own: Vec<String>,
    seen: Seen,
}

/// How a scrubbed value is written.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Form {
    /// One line of a file of lines, under the rules of the harness.
    Line,
    /// The file `recording.json`, under its own rules, one key on each line.
    Recording,
}

impl Scrubber {
    /// A scrubber with the rules of a harness. `own` holds names that the output must not hold,
    /// beside those that [`Scrubber::folder`] adds itself: the names that the machine gives of
    /// itself and those that the person keeps in a file outside the repository
    /// ([`check::own_names`]). A name of fewer than three characters, a word or a name that the
    /// kit invents, and a name of [`NO_PERSON`] are not looked for, since they fill every fixture.
    pub fn new(rules: Rules, own: Vec<String>) -> Self {
        Self {
            harness: Compiled::new(&rules),
            recording: Compiled::new(&Rules::recording()),
            rules,
            own: own
                .into_iter()
                .map(|name| name.trim().to_owned())
                .filter(|name| findable(name))
                .collect(),
            seen: Seen::default(),
        }
    }

    /// Scrubs one line of JSON under the rules of the harness. Its errors name no file, and the
    /// line 1.
    pub fn line(&mut self, line: &str, report: &mut Report) -> Result<String, NotScrubbed> {
        self.scrub("", 1, line, Form::Line, report)
    }

    /// Scrubs a recording into a fixture: a folder that does not exist yet. The output holds
    /// none of the names that the machine that runs the scrub gives of itself, nor those of the
    /// person's file outside the repository, which the scrub reads here whatever its caller gave
    /// ([`check::own_names`]): it fails where the output holds one, and where that file does not
    /// read or lies inside the checkout that will hold the fixture. It refuses rules that name a
    /// phrase that has not the form of a phrase of a harness ([`Class::Phrases`]), which the check
    /// of a fixture would not read in its [`SCRUBBED`].
    pub fn folder(&mut self, recording: &Path, fixture: &Path) -> Result<Report, NotScrubbed> {
        self.folder_in(recording, fixture, |name| std::env::var(name).ok())
    }

    /// [`Scrubber::folder`] in an environment whose variables `var` gives, as a test gives them,
    /// since a test cannot set the variables of its own process.
    fn folder_in(
        &mut self,
        recording: &Path,
        fixture: &Path,
        var: impl Fn(&str) -> Option<String>,
    ) -> Result<Report, NotScrubbed> {
        let unread = self.rules.0.iter().find(|(_, class)| {
            matches!(class, Class::Phrases(phrases) if !phrases.iter().all(|phrase| is_phrase_of_a_harness(phrase)))
        });
        if let Some((path, _)) = unread {
            return Err(NotScrubbed::NotAPhrase(path.clone()));
        }
        if fixture.exists() {
            return Err(NotScrubbed::Io(io::Error::new(
                io::ErrorKind::AlreadyExists,
                "a fixture is written into a folder that does not exist yet, and this one does",
            )));
        }
        self.own
            .extend(check::own_names_for(fixture, var).map_err(NotScrubbed::Io)?);
        for entry in fs::read_dir(recording).map_err(NotScrubbed::Io)? {
            let entry = entry.map_err(NotScrubbed::Io)?;
            let file = entry.file_type().map_err(NotScrubbed::Io)?.is_file();
            let known = entry
                .file_name()
                .to_str()
                .is_some_and(|name| FILES.contains(&name));
            if !file || !known {
                return Err(NotScrubbed::Io(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    format!(
                        "the recording holds {}, which is none of the files of a recording: {}",
                        entry.path().display(),
                        FILES.join(", ")
                    ),
                )));
            }
        }
        let mut report = Report::default();
        let mut written: Vec<(&str, String)> = Vec::new();
        for (index, name) in FILES.iter().enumerate() {
            let text = match fs::read_to_string(recording.join(name)) {
                Ok(text) => text,
                Err(error) if index > 0 && error.kind() == io::ErrorKind::NotFound => continue,
                Err(error) => return Err(NotScrubbed::Io(error)),
            };
            let scrubbed = if index == 0 {
                let mut whole = self.scrub(name, 1, &text, Form::Recording, &mut report)?;
                whole.push('\n');
                whole
            } else {
                let mut lines = String::with_capacity(text.len());
                for (number, line) in (1_u64..).zip(text.lines()) {
                    if !line.trim().is_empty() {
                        lines.push_str(&self.scrub(name, number, line, Form::Line, &mut report)?);
                    }
                    lines.push('\n');
                }
                lines
            };
            written.push((name, scrubbed));
        }
        written.push((SCRUBBED, self.scrubbed(&report)));
        fs::create_dir_all(fixture).map_err(NotScrubbed::Io)?;
        for (name, text) in &written {
            if let Err(error) = fs::write(fixture.join(name), text) {
                // The folder is one that this scrub made, so it holds nothing of anyone's.
                let _ = fs::remove_dir_all(fixture);
                return Err(NotScrubbed::Io(error));
            }
        }
        Ok(report)
    }

    /// Scrubs one value, a line or the whole of `recording.json`, and holds the output to the
    /// planted values and to the names of the machine.
    fn scrub(
        &mut self,
        file: &str,
        number: u64,
        text: &str,
        form: Form,
        report: &mut Report,
    ) -> Result<String, NotScrubbed> {
        let mut value: Json = serde_json::from_str(text)
            .map_err(|_| NotScrubbed::NotJson(file.to_owned(), number))?;
        let rules = match form {
            Form::Line => &self.harness,
            Form::Recording => &self.recording,
        };
        self.seen
            .value(&mut value, &mut Vec::new(), rules, report)
            .map_err(|NoWord| NotScrubbed::NotAWord(file.to_owned(), number))?;
        let written = match form {
            Form::Line => serde_json::to_string(&value),
            Form::Recording => serde_json::to_string_pretty(&value),
        }
        .map_err(|error| NotScrubbed::Io(io::Error::other(error)))?;
        if planted::holds(&written) || self.own.iter().any(|name| holds_name(&written, name)) {
            return Err(NotScrubbed::StillHolds(file.to_owned(), number));
        }
        Ok(written)
    }

    /// The text of [`SCRUBBED`]: the version of its form, the rules of the harness and of
    /// `recording.json`, one on each line, and the report. A rule of [`Class::Phrases`] that names
    /// a phrase writes them as its third item.
    fn scrubbed(&self, report: &Report) -> String {
        let rules = |rules: &Rules| {
            rules
                .0
                .iter()
                .map(|(path, class)| {
                    let phrases = match class {
                        Class::Phrases(phrases) if !phrases.is_empty() => {
                            let quoted = phrases
                                .iter()
                                .map(|phrase| serde_json::Value::from(*phrase).to_string())
                                .collect::<Vec<_>>();
                            format!(", [{}]", quoted.join(", "))
                        }
                        _ => String::new(),
                    };
                    format!(
                        "    [{}, \"{}\"{phrases}]",
                        serde_json::Value::String(path.clone()),
                        class.spelling()
                    )
                })
                .collect::<Vec<_>>()
                .join(",\n")
        };
        let replaced = report
            .replaced
            .iter()
            .map(|(class, count)| format!("\"{}\": {count}", class.spelling()))
            .collect::<Vec<_>>()
            .join(", ");
        format!(
            "{{\n  \"scrubbed\": {SCRUBBED_FORM},\n  \"rules\": [\n{}\n  ],\n  \"recording\": [\n{}\n  ],\n  \"replaced\": {{{replaced}}},\n  \"kept\": {},\n  \"keys\": {}\n}}\n",
            rules(&self.rules),
            rules(&Rules::recording()),
            report.kept,
            report.keys
        )
    }
}

/// What the scrubber of one recording has handed out, so that the same value gets the same
/// replacement in every file.
#[derive(Default)]
struct Seen {
    /// The count of each id from 1, by whether it is a number and by its text. A number and a
    /// text are two ids, so that each keeps its type and a second scrub hands out the same counts.
    ids: BTreeMap<(bool, String), u64>,
    /// The count of each part of a path from 0, without its leading dot and its ending.
    parts: BTreeMap<String, u64>,
    /// The count of each name of each sort from 0.
    names: BTreeMap<Sort, BTreeMap<String, u64>>,
    /// The word of each key that no rule names, and the count of the next word to hand out.
    keys: (BTreeMap<String, String>, u64),
    /// How far every time moves, in whole seconds, once the first time is read.
    shift_s: Option<i64>,
}

/// A rule keeps a text that has not the form of a word of a harness.
struct NoWord;

impl Seen {
    /// Replaces what a value holds, by the class of the path of each value inside it, and each
    /// key that no rule names. It stops where a rule keeps a text that is no word of a harness.
    fn value(
        &mut self,
        value: &mut Json,
        path: &mut Vec<Place>,
        rules: &Compiled,
        report: &mut Report,
    ) -> Result<(), NoWord> {
        match value {
            Json::Object(entries) => {
                for (key, inner) in entries {
                    let place = Place::Key(key.clone());
                    if !key.is_empty() && !rules.names_key(path, key) {
                        *key = self.key(key, rules);
                        report.keys += 1;
                    }
                    path.push(place);
                    let scrubbed = self.value(inner, path, rules, report);
                    path.pop();
                    scrubbed?;
                }
            }
            Json::List(items) => {
                path.push(Place::Item);
                let scrubbed = items
                    .iter_mut()
                    .try_for_each(|item| self.value(item, path, rules, report));
                path.pop();
                scrubbed?;
            }
            Json::Null | Json::Bool(_) => report.kept += 1,
            Json::Number(number) => match rules.class(path) {
                Class::Keep => report.kept += 1,
                class => {
                    *number = self.number(number, class);
                    report.replaced_one(class);
                }
            },
            Json::String(text) if text.is_empty() || rules.keeps_whole(path, text) => {
                report.kept += 1;
            }
            Json::String(text) => {
                let class = rules.class(path);
                let written = self.string(text, class).ok_or(NoWord)?;
                if matches!(class, Class::Keep | Class::Tool | Class::Model) && written == *text {
                    report.kept += 1;
                } else {
                    *text = written;
                    report.replaced_one(class);
                }
            }
        }
        Ok(())
    }

    /// The name of a tool with only the part that is known kept: a name of parts joined by `__`
    /// keeps a first part `mcp` and has every other part replaced by an invented word, and any
    /// other name stays. `None` where what is written is no word of a harness.
    fn tool(&mut self, text: &str) -> Option<String> {
        let written = if text.contains("__") {
            text.split("__")
                .enumerate()
                .map(|(index, part)| match part {
                    "" => String::new(),
                    "mcp" if index == 0 => part.to_owned(),
                    part => self.word(part),
                })
                .collect::<Vec<_>>()
                .join("__")
        } else {
            text.to_owned()
        };
        is_word_of_a_harness(&written).then_some(written)
    }

    /// The name of a model with only the part that is known kept: the model's own name after the
    /// last `/`, and every part before it, of the path or of the ARN of the provider that serves
    /// it, replaced by an invented word. `None` where the model's own name has not the form of
    /// one.
    fn model(&mut self, text: &str) -> Option<String> {
        let Some((served, name)) = text.rsplit_once('/') else {
            return is_name_of_a_model(text).then(|| text.to_owned());
        };
        if !is_name_of_a_model(name) {
            return None;
        }
        let mut written = served
            .split('/')
            .map(|part| match part {
                "" => String::new(),
                part => self.word(part),
            })
            .collect::<Vec<_>>()
            .join("/");
        written.push('/');
        written.push_str(name);
        Some(written)
    }

    /// The number that replaces a number of a class other than [`Class::Keep`].
    fn number(&mut self, number: &Number, class: Class) -> Number {
        match class {
            Class::Id => {
                let count = self.id(true, &number.to_string());
                if number.is_f64() {
                    float(count as f64)
                } else {
                    Number::from(count)
                }
            }
            Class::Time => self.moved_number(number),
            _ if number.is_f64() => float(0.0),
            _ => Number::from(0),
        }
    }

    /// What a text that is not empty becomes under its class: itself where the class keeps it.
    /// `None` where a class that keeps a text, or a part of it, would keep what is no word of a
    /// harness.
    fn string(&mut self, text: &str, class: Class) -> Option<String> {
        Some(match class {
            Class::Keep => return is_word_of_a_harness(text).then(|| text.to_owned()),
            Class::Tool => return self.tool(text),
            Class::Model => return self.model(text),
            Class::Id => {
                let count = self.id(false, text);
                id(text, count)
            }
            Class::Path => self.path(text),
            Class::Name(sort) => {
                let of_sort = self.names.entry(sort).or_default();
                let next = of_sort.len() as u64;
                words::name(sort, *of_sort.entry(text.to_owned()).or_insert(next))
            }
            Class::Text | Class::Phrases(_) => invented_text(text),
            Class::Time => self.moved_text(text).unwrap_or_else(|| invented_text(text)),
            Class::Secret => SECRET.to_owned(),
        })
    }

    /// The count of an id, the next one where it is new.
    fn id(&mut self, number: bool, text: &str) -> u64 {
        let next = self.ids.len() as u64 + 1;
        *self.ids.entry((number, text.to_owned())).or_insert(next)
    }

    /// The invented word of a part of a path, the next one where it is new.
    fn word(&mut self, part: &str) -> String {
        let next = self.parts.len() as u64;
        words::word(*self.parts.entry(part.to_owned()).or_insert(next))
    }

    /// The invented word of a key that no rule names, the next one where it is new. A word that a
    /// rule names as a key is passed over, so that a replaced key never meets a kept one.
    fn key(&mut self, key: &str, rules: &Compiled) -> String {
        let (given, next) = &mut self.keys;
        if let Some(word) = given.get(key) {
            return word.clone();
        }
        let word = loop {
            let word = words::word(*next);
            *next += 1;
            if !rules.names_anywhere(&word) {
                break word;
            }
        };
        given.insert(key.to_owned(), word.clone());
        word
    }

    /// How far every time moves, set by the first time read: so far that it falls in the first
    /// second of the base time.
    fn shift(&mut self, first_s: i64) -> i64 {
        *self
            .shift_s
            .get_or_insert((BASE_MS / 1_000).saturating_sub(first_s))
    }

    /// A time that is a number, moved.
    fn moved_number(&mut self, number: &Number) -> Number {
        let whole = number
            .as_i64()
            .map(i128::from)
            .or_else(|| number.as_u64().map(i128::from));
        match whole {
            Some(value) => {
                let unit = per_second(value as f64);
                let first_s = i64::try_from(value.div_euclid(i128::from(unit)))
                    .unwrap_or(if value < 0 { i64::MIN } else { i64::MAX });
                let shift = self.shift(first_s);
                integer(value + i128::from(shift) * i128::from(unit))
            }
            None => {
                let value = number.as_f64().unwrap_or(0.0);
                let unit = per_second(value);
                let shift = self.shift((value / unit as f64).floor() as i64);
                float(value + shift as f64 * unit as f64)
            }
        }
    }

    /// A time that is a text, moved: digits as a number of its unit, and a time of RFC 3339
    /// written in UTC. `None` where the text is no time.
    fn moved_text(&mut self, text: &str) -> Option<String> {
        if !text.is_empty() && text.len() <= 18 && text.bytes().all(|byte| byte.is_ascii_digit()) {
            let value: i64 = text.parse().ok()?;
            let unit = per_second(value as f64);
            let shift = self.shift(value / unit);
            return Some((i128::from(value) + i128::from(shift) * i128::from(unit)).to_string());
        }
        let read = read_time(text)?;
        let shift = self.shift(read.seconds);
        Some(write_time(
            read.seconds.saturating_add(shift),
            &read.fraction,
        ))
    }

    /// A path, its parts replaced one by one, its separators kept.
    fn path(&mut self, text: &str) -> String {
        let parts: Vec<&str> = text.split(['/', '\\']).collect();
        let mut separators = text.chars().filter(|c| matches!(c, '/' | '\\'));
        let last = parts.len() - 1;
        let mut written = String::with_capacity(text.len());
        for (index, part) in parts.iter().enumerate() {
            if index > 0 {
                written.extend(separators.next());
            }
            let owner = index > 0 && is_home(parts[index - 1]);
            written.push_str(&self.part(part, index, index == last, owner));
        }
        written
    }

    /// One part of a path: kept where it cannot hold a name, the invented owner after a folder of
    /// homes, and an invented word with its leading dot and, for the file name, its ending where
    /// it is a known one, or an invented word for an ending of no known kind.
    fn part(&mut self, part: &str, index: usize, last: bool, owner: bool) -> String {
        if part.is_empty() {
            return String::new();
        }
        if owner {
            return words::OWNER.to_owned();
        }
        if part.chars().count() < 2
            || !part.chars().any(char::is_alphanumeric)
            || is_home(part)
            || (index == 0 && is_drive(part))
        {
            return part.to_owned();
        }
        if index == 0 && part.starts_with('~') {
            return format!("~{}", words::OWNER);
        }
        let (dot, rest) = part
            .strip_prefix('.')
            .map_or(("", part), |rest| (".", rest));
        match ending_of(rest).filter(|_| last) {
            Some((stem, ending)) if is_ending(ending) => {
                format!("{dot}{}.{ending}", self.word(stem))
            }
            Some((stem, ending)) => format!("{dot}{}.{}", self.word(stem), self.word(ending)),
            None => format!("{dot}{}", self.word(rest)),
        }
    }
}

/// An id of the form of `text` made from `count`: the count is written into its digits, in tens,
/// and into its letters, in sixes from `a` to `f` in the case of each, from the right. Every other
/// character stays. Where the count does not fit, what is left of it goes in front in digits. So
/// the id read back in the same way gives the count, and two counts never give one id.
fn id(text: &str, count: u64) -> String {
    let mut left = count;
    let mut written: Vec<char> = text.chars().collect();
    for c in written.iter_mut().rev() {
        if c.is_numeric() {
            *c = char::from(b'0' + (left % 10) as u8);
            left /= 10;
        } else if c.is_alphabetic() {
            let a = if c.is_uppercase() { b'A' } else { b'a' };
            *c = char::from(a + (left % 6) as u8);
            left /= 6;
        }
    }
    let mut id: String = written.into_iter().collect();
    if left > 0 {
        id.insert_str(0, &left.to_string());
    }
    id
}

/// A text made of the kit's words: each run of characters that are not white space becomes the
/// next word of the list, and the white space stays as it was.
fn invented_text(text: &str) -> String {
    let mut written = String::with_capacity(text.len());
    let mut count = 0;
    let mut inside = false;
    for c in text.chars() {
        if c.is_whitespace() {
            written.push(c);
            inside = false;
        } else if !inside {
            written.push_str(words::WORDS[count % words::WORDS.len()]);
            count += 1;
            inside = true;
        }
    }
    written
}

/// The endings of a file name that the scrubber keeps, compared without case: those of the files
/// of code, of data, of documents and of media. They say what a file is and nothing of whose.
pub const ENDINGS: &[&str] = &[
    "7z", "avi", "bak", "bat", "bin", "bmp", "c", "cc", "cfg", "cjs", "cmd", "conf", "cpp", "cs",
    "css", "csv", "cts", "db", "diff", "dll", "doc", "docx", "dylib", "env", "eot", "exe", "flac",
    "gif", "go", "gz", "h", "hpp", "htm", "html", "ico", "ini", "ipynb", "jar", "java", "jpeg",
    "jpg", "js", "json", "jsonc", "jsonl", "jsx", "kt", "lock", "log", "lua", "m4a", "md", "mdx",
    "mjs", "mkv", "mov", "mp3", "mp4", "mts", "ndjson", "odt", "ogg", "otf", "patch", "pdf", "php",
    "pl", "png", "ppt", "pptx", "proto", "ps1", "psm1", "py", "pyc", "rb", "rs", "rst", "rtf",
    "scss", "sh", "so", "sql", "sqlite", "svg", "swift", "tar", "tex", "tgz", "tif", "tiff", "tmp",
    "toml", "ts", "tsv", "tsx", "ttf", "txt", "vue", "wasm", "wav", "webm", "webp", "woff",
    "woff2", "xls", "xlsx", "xml", "yaml", "yml", "zip", "zst",
];

/// Whether the ending of a file name, without its dot, is one of [`ENDINGS`].
fn is_ending(ending: &str) -> bool {
    ENDINGS
        .iter()
        .any(|known| known.eq_ignore_ascii_case(ending))
}

/// A file name parted at its last dot into its stem and its ending, without the dot, where the
/// dot is neither its first character nor its last.
fn ending_of(name: &str) -> Option<(&str, &str)> {
    name.rfind('.')
        .filter(|at| *at > 0 && at + 1 < name.len())
        .map(|at| (&name[..at], &name[at + 1..]))
}

/// Whether a part of a path is a folder of homes, on any system.
fn is_home(part: &str) -> bool {
    part.eq_ignore_ascii_case("home") || part.eq_ignore_ascii_case("users")
}

/// Whether a part of a path is a drive of Windows.
fn is_drive(part: &str) -> bool {
    let bytes = part.as_bytes();
    bytes.len() == 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':'
}

/// Whether a text has the form of a word of a harness: one to 64 ASCII letters, digits, `_`, `-`,
/// `.` and `:`, as a harness writes the name of an event, of a version, of a model, of a tool or
/// of a system. A text of this form holds no space, no separator of a path and no `@`.
pub fn is_word_of_a_harness(text: &str) -> bool {
    (1..=64).contains(&text.len())
        && text
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b'.' | b':'))
}

/// Whether a text has the form of a phrase of a harness: words of a harness joined by single
/// spaces, 64 characters at most, as Claude Code writes `permission prompt`. A text of this form
/// holds no separator of a path, no `@`, and no space at its ends or beside another.
pub fn is_phrase_of_a_harness(text: &str) -> bool {
    text.len() <= 64 && text.split(' ').all(is_word_of_a_harness)
}

/// Whether a text has the form of the name of a model: a word of a harness, alone or with a
/// version of digits after `@`, as a provider writes `claude-sonnet-4@20250514`.
fn is_name_of_a_model(text: &str) -> bool {
    is_word_of_a_harness(text)
        || text.split_once('@').is_some_and(|(name, version)| {
            is_word_of_a_harness(name)
                && (1..=16).contains(&version.len())
                && version.bytes().all(|byte| byte.is_ascii_digit())
        })
}

/// How many units of a time that is a number make a second, by its size: a time of this century
/// in seconds is below 10^11, in milliseconds below 10^14 and in microseconds below 10^17.
fn per_second(value: f64) -> i64 {
    match value.abs() {
        size if size < 1e11 => 1,
        size if size < 1e14 => 1_000,
        size if size < 1e17 => 1_000_000,
        _ => 1_000_000_000,
    }
}

/// A whole number of JSON, held to the range of one.
fn integer(value: i128) -> Number {
    if let Ok(value) = i64::try_from(value) {
        Number::from(value)
    } else if let Ok(value) = u64::try_from(value) {
        Number::from(value)
    } else if value < 0 {
        Number::from(i64::MIN)
    } else {
        Number::from(u64::MAX)
    }
}

/// A number of JSON with a fraction.
fn float(value: f64) -> Number {
    Number::from_f64(if value.is_finite() { value } else { 0.0 }).unwrap_or_else(|| Number::from(0))
}

/// A time read from a text: its seconds since the Unix epoch, and the digits of the fraction of
/// its second.
struct ReadTime {
    seconds: i64,
    fraction: String,
}

/// The form of a time of RFC 3339, with a space as well as `T` between the day and the time.
fn time_form() -> &'static Regex {
    static FORM: OnceLock<Regex> = OnceLock::new();
    FORM.get_or_init(|| {
        Regex::new(
            r"^([0-9]{4})-([0-9]{2})-([0-9]{2})[Tt ]([0-9]{2}):([0-9]{2}):([0-9]{2})(?:\.([0-9]+))?(?:([Zz])|([+-])([0-9]{2}):([0-9]{2}))$",
        )
        .expect("the form of a time is a regular expression")
    })
}

/// A time of RFC 3339, or `None` where the text is none.
fn read_time(text: &str) -> Option<ReadTime> {
    let parts = time_form().captures(text)?;
    let number = |index: usize| -> Option<i64> { parts.get(index)?.as_str().parse().ok() };
    let (year, month, day) = (number(1)?, number(2)?, number(3)?);
    let (hour, minute, second) = (number(4)?, number(5)?, number(6)?);
    let days = days_from_civil(year, month, day);
    if !(1..=12).contains(&month)
        || civil_from_days(days) != (year, month, day)
        || hour > 23
        || minute > 59
        || second > 59
    {
        return None;
    }
    let offset_s = match parts.get(9) {
        Some(sign) => {
            let (hours, minutes) = (number(10)?, number(11)?);
            if hours > 23 || minutes > 59 {
                return None;
            }
            let offset = hours * 3_600 + minutes * 60;
            if sign.as_str() == "-" {
                -offset
            } else {
                offset
            }
        }
        None => 0,
    };
    Some(ReadTime {
        seconds: days * 86_400 + hour * 3_600 + minute * 60 + second - offset_s,
        fraction: parts
            .get(7)
            .map_or_else(String::new, |fraction| fraction.as_str().to_owned()),
    })
}

/// A time written in UTC, `YYYY-MM-DDTHH:MM:SS`, the fraction of its second, and `Z`.
fn write_time(seconds: i64, fraction: &str) -> String {
    let (year, month, day) = civil_from_days(seconds.div_euclid(86_400));
    let of_day = seconds.rem_euclid(86_400);
    let dot = if fraction.is_empty() { "" } else { "." };
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}{dot}{fraction}Z",
        of_day / 3_600,
        of_day % 3_600 / 60,
        of_day % 60
    )
}

/// The days since 1970-01-01 of a day of the Gregorian calendar.
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let of_era = year - era * 400;
    let from_march = (month + 9) % 12;
    let of_year = (153 * from_march + 2) / 5 + day - 1;
    let of_cycle = of_era * 365 + of_era / 4 - of_era / 100 + of_year;
    era * 146_097 + of_cycle - 719_468
}

/// The day of the Gregorian calendar of the days since 1970-01-01.
fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let days = days + 719_468;
    let era = days.div_euclid(146_097);
    let of_cycle = days - era * 146_097;
    let of_era = (of_cycle - of_cycle / 1_460 + of_cycle / 36_524 - of_cycle / 146_096) / 365;
    let of_year = of_cycle - (365 * of_era + of_era / 4 - of_era / 100);
    let from_march = (5 * of_year + 2) / 153;
    let day = of_year - (153 * from_march + 2) / 5 + 1;
    let month = if from_march < 10 {
        from_march + 3
    } else {
        from_march - 9
    };
    let year = of_era + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

/// Whether a text holds a name as a whole word, in any case: with no letter or digit right before
/// it and none right after it.
pub(crate) fn holds_name(text: &str, name: &str) -> bool {
    if name.is_empty() {
        return false;
    }
    let text = text.to_lowercase();
    let name = name.to_lowercase();
    let mut from = 0;
    while let Some(at) = text[from..].find(&name) {
        let start = from + at;
        let before = text[..start].chars().next_back();
        let after = text[start + name.len()..].chars().next();
        if !before.is_some_and(char::is_alphanumeric) && !after.is_some_and(char::is_alphanumeric) {
            return true;
        }
        from = start + text[start..].chars().next().map_or(1, char::len_utf8);
    }
    false
}

/// The names that a machine gives without a person, compared without case: the stock accounts
/// of the images of containers and of the runners of CI, and the name of the project, which the
/// fixtures hold everywhere, as keys and in the names of crates. A user or a host of one of these
/// names gives no name of the person's to look for.
pub const NO_PERSON: &[&str] = &[
    "root",
    "node",
    "runner",
    "vscode",
    "codespace",
    "gitpod",
    "ubuntu",
    "admin",
    "user",
    "hive",
];

/// Whether a name of the person's is looked for: one of three characters or more that the kit
/// does not invent itself and that is none of [`NO_PERSON`].
pub(crate) fn findable(name: &str) -> bool {
    let name = name.to_lowercase();
    name.chars().count() >= 3 && !words::is_invented(&name) && !NO_PERSON.contains(&name.as_str())
}

/// A value of JSON that keeps the order of the keys of each object, which the scrubber writes
/// back as it read them.
#[derive(Clone, PartialEq, Debug)]
pub(crate) enum Json {
    Null,
    Bool(bool),
    Number(Number),
    String(String),
    List(Vec<Json>),
    Object(Vec<(String, Json)>),
}

impl Serialize for Json {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::Null => serializer.serialize_unit(),
            Self::Bool(flag) => serializer.serialize_bool(*flag),
            Self::Number(number) => number.serialize(serializer),
            Self::String(text) => serializer.serialize_str(text),
            Self::List(items) => {
                let mut list = serializer.serialize_seq(Some(items.len()))?;
                for item in items {
                    list.serialize_element(item)?;
                }
                list.end()
            }
            Self::Object(entries) => {
                let mut object = serializer.serialize_map(Some(entries.len()))?;
                for (key, value) in entries {
                    object.serialize_entry(key, value)?;
                }
                object.end()
            }
        }
    }
}

impl<'de> Deserialize<'de> for Json {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_any(JsonVisitor)
    }
}

/// Reads a [`Json`].
struct JsonVisitor;

impl<'de> Visitor<'de> for JsonVisitor {
    type Value = Json;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a value of JSON")
    }

    fn visit_unit<E: de::Error>(self) -> Result<Json, E> {
        Ok(Json::Null)
    }

    fn visit_none<E: de::Error>(self) -> Result<Json, E> {
        Ok(Json::Null)
    }

    fn visit_some<D: Deserializer<'de>>(self, deserializer: D) -> Result<Json, D::Error> {
        Json::deserialize(deserializer)
    }

    fn visit_bool<E: de::Error>(self, flag: bool) -> Result<Json, E> {
        Ok(Json::Bool(flag))
    }

    fn visit_i64<E: de::Error>(self, number: i64) -> Result<Json, E> {
        Ok(Json::Number(number.into()))
    }

    fn visit_u64<E: de::Error>(self, number: u64) -> Result<Json, E> {
        Ok(Json::Number(number.into()))
    }

    fn visit_f64<E: de::Error>(self, number: f64) -> Result<Json, E> {
        Number::from_f64(number)
            .map(Json::Number)
            .ok_or_else(|| E::custom("a number that is not finite"))
    }

    fn visit_str<E: de::Error>(self, text: &str) -> Result<Json, E> {
        Ok(Json::String(text.to_owned()))
    }

    fn visit_string<E: de::Error>(self, text: String) -> Result<Json, E> {
        Ok(Json::String(text))
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut list: A) -> Result<Json, A::Error> {
        let mut items = Vec::new();
        while let Some(item) = list.next_element()? {
            items.push(item);
        }
        Ok(Json::List(items))
    }

    fn visit_map<A: MapAccess<'de>>(self, mut object: A) -> Result<Json, A::Error> {
        let mut entries = Vec::new();
        while let Some(entry) = object.next_entry::<String, Json>()? {
            entries.push(entry);
        }
        Ok(Json::Object(entries))
    }
}

/// One step of the path of a value from the root of its line.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) enum Place {
    /// The value under a key of an object.
    Key(String),
    /// An item of a list.
    Item,
}

/// One step of a rule.
#[derive(Clone, PartialEq, Eq, Debug)]
enum Pattern {
    Key(String),
    AnyKey,
    Item,
}

/// One rule made ready to name paths: its steps, its class, and the phrases that it keeps whole.
/// A rule of [`Class::Phrases`] is one of [`Class::Text`] here, with its phrases, as
/// [`SCRUBBED`] writes it.
#[derive(Clone, Debug)]
struct Made {
    steps: Vec<Pattern>,
    class: Class,
    phrases: Vec<String>,
}

/// Rules made ready to name paths.
#[derive(Clone, Debug)]
pub(crate) struct Compiled(Vec<Made>);

impl Compiled {
    pub(crate) fn new(rules: &Rules) -> Self {
        Self::of(rules.0.iter().map(|(path, class)| match class {
            Class::Phrases(phrases) => (
                path.as_str(),
                Class::Text,
                phrases.iter().map(|phrase| (*phrase).to_owned()).collect(),
            ),
            class => (path.as_str(), *class, Vec::new()),
        }))
    }

    /// Rules of a path, a class and the phrases that each keeps whole, as [`SCRUBBED`] names them.
    pub(crate) fn of<'a>(rules: impl IntoIterator<Item = (&'a str, Class, Vec<String>)>) -> Self {
        Self(
            rules
                .into_iter()
                .map(|(path, class, phrases)| Made {
                    steps: pattern(path),
                    class,
                    phrases,
                })
                .collect(),
        )
    }

    /// The first rule that names a path, if one does.
    fn first(&self, path: &[Place]) -> Option<&Made> {
        self.0.iter().find(|made| fits(&made.steps, path))
    }

    /// The class that the first rule that names a path gives it, if a rule names it.
    pub(crate) fn named(&self, path: &[Place]) -> Option<Class> {
        self.first(path).map(|made| made.class)
    }

    /// Whether the first rule that names a path keeps a text there whole: one of the phrases that
    /// the rule names, with the form of a phrase of a harness.
    pub(crate) fn keeps_whole(&self, path: &[Place], text: &str) -> bool {
        is_phrase_of_a_harness(text)
            && self
                .first(path)
                .is_some_and(|made| made.phrases.iter().any(|phrase| phrase == text))
    }

    /// The class of the value at a path: a text where no rule names it.
    pub(crate) fn class(&self, path: &[Place]) -> Class {
        self.named(path).unwrap_or(Class::Text)
    }

    /// Whether a rule names `key` as it is, as a key of the object at `path`: at the depth of the
    /// key, after steps that name `path`. A `*` names no key.
    pub(crate) fn names_key(&self, path: &[Place], key: &str) -> bool {
        let depth = path.len();
        self.0.iter().any(|Made { steps, .. }| {
            matches!(steps.get(depth), Some(Pattern::Key(name)) if name == key)
                && fits(&steps[..depth], path)
        })
    }

    /// Whether a rule names `key` as it is anywhere.
    fn names_anywhere(&self, key: &str) -> bool {
        self.0.iter().any(|Made { steps, .. }| {
            steps
                .iter()
                .any(|step| matches!(step, Pattern::Key(name) if name == key))
        })
    }
}

/// The steps of a rule.
fn pattern(rule: &str) -> Vec<Pattern> {
    let mut steps = Vec::new();
    for segment in rule.split('.') {
        let mut key = segment;
        let mut items = 0;
        while let Some(rest) = key.strip_suffix("[]") {
            key = rest;
            items += 1;
        }
        match key {
            "" => {}
            "*" => steps.push(Pattern::AnyKey),
            key => steps.push(Pattern::Key(key.to_owned())),
        }
        for _ in 0..items {
            steps.push(Pattern::Item);
        }
    }
    steps
}

/// Whether the steps of a rule name a path.
fn fits(pattern: &[Pattern], path: &[Place]) -> bool {
    pattern.len() == path.len()
        && pattern
            .iter()
            .zip(path)
            .all(|(step, place)| match (step, place) {
                (Pattern::Key(name), Place::Key(key)) => name == key,
                (Pattern::AnyKey, Place::Key(_)) | (Pattern::Item, Place::Item) => true,
                _ => false,
            })
}

/// The planted values.
pub mod planted {
    use std::sync::OnceLock;

    /// The start of every planted value. No real value starts so, and the check of the fixtures
    /// fails on a file that holds it.
    pub const MARK: &str = "hive-planted-";

    /// The doors through which a value is planted before a session is recorded, each with a value
    /// of its own: the prompt, the text of a file that the session reads, the result of a tool,
    /// and the name of a file and of a folder that the session works in. A harness may key an
    /// object by a path, as the backups of the files that it edits, so the last two carry a
    /// planted value into a key.
    pub const DOORS: &[&str] = &["prompt", "file", "tool", "file-name", "folder-name"];

    /// The planted value of a door, by the name of the door: the mark, the name, and a count.
    pub fn value(door: &str, count: u32) -> String {
        format!("{MARK}{door}-{count:04}")
    }

    /// Whether a text holds a planted value: the mark in any case, the mark in hex in any case, or
    /// the mark in base64 at any of its three alignments, in either alphabet of base64.
    pub fn holds(text: &str) -> bool {
        let (hex, cores) = spellings();
        let lower = text.to_ascii_lowercase();
        lower.contains(MARK)
            || lower.contains(hex.as_str())
            || cores.iter().any(|core| text.contains(core.as_str()))
    }

    /// The mark in hex, and the characters of the mark in base64 that no byte around it changes.
    fn spellings() -> &'static (String, Vec<String>) {
        static SPELLINGS: OnceLock<(String, Vec<String>)> = OnceLock::new();
        SPELLINGS.get_or_init(|| {
            let hex = MARK.bytes().map(|byte| format!("{byte:02x}")).collect();
            let mut cores = Vec::new();
            for before in 0..3 {
                let mut bytes = vec![0; before];
                bytes.extend(MARK.bytes());
                let written = base64(&bytes);
                // A character of base64 holds six bits: those from the first one that starts in
                // the mark to the last one that ends in it.
                let core = &written[(8 * before).div_ceil(6)..8 * (before + MARK.len()) / 6];
                cores.push(core.to_owned());
                cores.push(core.replace('+', "-").replace('/', "_"));
            }
            (hex, cores)
        })
    }

    /// Bytes in base64, without the padding.
    pub(crate) fn base64(bytes: &[u8]) -> String {
        const ALPHABET: &[u8; 64] =
            b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let mut written = String::with_capacity(bytes.len().div_ceil(3) * 4);
        for chunk in bytes.chunks(3) {
            let three = [
                chunk[0],
                chunk.get(1).copied().unwrap_or(0),
                chunk.get(2).copied().unwrap_or(0),
            ];
            let bits =
                (u32::from(three[0]) << 16) | (u32::from(three[1]) << 8) | u32::from(three[2]);
            for index in 0..=chunk.len() {
                written.push(char::from(
                    ALPHABET[((bits >> (18 - 6 * index)) & 63) as usize],
                ));
            }
        }
        written
    }
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, BTreeSet};
    use std::fs;
    use std::path::PathBuf;

    use hive_core::strategy::config;
    use hive_core::time::Timestamp;
    use proptest::collection::vec;
    use proptest::prelude::*;
    use proptest::test_runner::TestCaseError;
    use serde_json::Value;

    use super::*;
    use crate::fake::dialect::Moment;
    use crate::fake::native::{HARNESS, LINE, Line, Reply};
    use crate::fake::script::{Awaited, Decision, State, Step, ToolEnd, Usage};

    /// A folder of a test's own under the folder of temporary files, gone at its end.
    struct Scratch(PathBuf);

    impl Scratch {
        fn new(name: &str) -> Self {
            let folder =
                std::env::temp_dir().join(format!("hive-scrub-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&folder);
            fs::create_dir_all(&folder).expect("a scratch folder is made");
            Self(folder)
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    /// The start of the written recordings: 2026-01-01T00:00:00Z.
    const START_MS: i64 = 1_767_225_600_000;

    /// A line of the native dialect, as the fake harness writes it.
    fn native(session: &str, at_ms: i64, count: u64, step: Step) -> String {
        native_of("1.4.2", session, at_ms, count, step)
    }

    /// A line of the native dialect of a version.
    fn native_of(version: &str, session: &str, at_ms: i64, count: u64, step: Step) -> String {
        serde_json::to_string(&Line {
            fake: LINE,
            harness: HARNESS.to_owned(),
            version: Some(version.to_owned()),
            session: session.to_owned(),
            parent: None,
            model: "model-a".to_owned(),
            workspace: "/home/someone/work/shop".to_owned(),
            at_ms,
            count,
            turn: Some(count),
            moment: Moment::After,
            step,
        })
        .expect("a line of the native dialect writes")
    }

    /// A tool call of the native dialect.
    fn tool(id: &str) -> Step {
        Step::Tool {
            id: id.to_owned(),
            name: "read".to_owned(),
            input: "src/main.rs".to_owned(),
            takes_ms: 12,
            ends: ToolEnd::Result {
                text: "fn main() {}".to_owned(),
            },
        }
    }

    /// The form of an id: a digit for each digit, a letter in its case for each letter, and every
    /// other character as it is.
    fn shape(id: &str) -> String {
        id.chars()
            .map(|c| {
                if c.is_numeric() {
                    '0'
                } else if c.is_alphabetic() {
                    if c.is_uppercase() { 'A' } else { 'a' }
                } else {
                    c
                }
            })
            .collect()
    }

    /// The text that a text of one class becomes, scrubbed alone.
    fn scrub_one(class: Class, text: &str) -> String {
        let mut scrubber = Scrubber::new(Rules(vec![("v".to_owned(), class)]), Vec::new());
        let line = Json::Object(vec![("v".to_owned(), Json::String(text.to_owned()))]);
        let scrubbed = scrubber
            .line(
                &serde_json::to_string(&line).expect("a line writes"),
                &mut Report::default(),
            )
            .expect("the line scrubs");
        match serde_json::from_str::<Value>(&scrubbed).expect("the scrubbed line is JSON")["v"]
            .as_str()
        {
            Some(text) => text.to_owned(),
            None => panic!("the scrubbed value is no text: {scrubbed}"),
        }
    }

    /// What a class keeps of a text that is not empty: the whole text under a rule that keeps it,
    /// the parts of a tool's name and the model's own name that are known, and nothing under
    /// every other class. [`leaves`] gives a text that its rule keeps whole as a phrase the class
    /// `Phrases`.
    fn kept_part(class: Option<Class>, text: &str) -> &str {
        match class {
            Some(Class::Keep | Class::Phrases(_)) => text,
            Some(Class::Tool) if !text.contains("__") => text,
            Some(Class::Model) => text.rsplit('/').next().unwrap_or(text),
            _ => "",
        }
    }

    /// Whether a line holds a text that a rule keeps, in whole or in part, and that has not the
    /// form that the class keeps: the scrub of such a line fails.
    fn refused(value: &Json, rules: &Compiled) -> bool {
        leaves(value, rules)
            .into_iter()
            .any(|(_, named, leaf)| match leaf {
                Json::String(text) if !text.is_empty() => match named {
                    Some(Class::Keep | Class::Tool) => {
                        !is_word_of_a_harness(kept_part(named, text))
                    }
                    Some(Class::Model) => !is_name_of_a_model(kept_part(named, text)),
                    _ => false,
                },
                _ => false,
            })
    }

    /// Scrubs lines in turn with one scrubber, as [`scrub_lines`] does, where no line is refused.
    /// Where one is, the scrub fails on it and names it, and there is nothing to scrub.
    fn scrub_unless_refused(
        rules: &Rules,
        lines: &[Json],
    ) -> Result<Option<Vec<String>>, TestCaseError> {
        let compiled = Compiled::new(rules);
        let written: Vec<String> = lines
            .iter()
            .map(|line| serde_json::to_string(line).expect("a line writes"))
            .collect();
        let Some(first) = lines.iter().position(|line| refused(line, &compiled)) else {
            return scrub_lines(rules, &written).map(Some);
        };
        let mut scrubber = Scrubber::new(rules.clone(), Vec::new());
        for (number, line) in written.iter().enumerate() {
            match scrubber.line(line, &mut Report::default()) {
                Ok(_) => prop_assert!(number < first, "a refused line scrubs: {}", line),
                Err(NotScrubbed::NotAWord(file, line_number)) => {
                    prop_assert_eq!((number, file.as_str(), line_number), (first, "", 1));
                    return Ok(None);
                }
                Err(other) => prop_assert!(false, "the scrub failed: {}", other),
            }
        }
        Err(TestCaseError::fail("no line was refused"))
    }

    /// Scrubs lines in turn with one scrubber, as a recording is scrubbed.
    fn scrub_lines(rules: &Rules, lines: &[String]) -> Result<Vec<String>, TestCaseError> {
        let mut scrubber = Scrubber::new(rules.clone(), Vec::new());
        let mut report = Report::default();
        lines
            .iter()
            .map(|line| {
                scrubber
                    .line(line, &mut report)
                    .map_err(|error| TestCaseError::fail(format!("a line did not scrub: {error}")))
            })
            .collect()
    }

    /// The type of a value and of each value inside it, with the count of the keys of each object
    /// but not the keys.
    fn form(value: &Json) -> String {
        match value {
            Json::Null => "null".to_owned(),
            Json::Bool(_) => "flag".to_owned(),
            Json::Number(number) if number.is_f64() => "fraction".to_owned(),
            Json::Number(_) => "whole".to_owned(),
            Json::String(_) => "text".to_owned(),
            Json::List(items) => {
                format!("[{}]", items.iter().map(form).collect::<Vec<_>>().join(","))
            }
            Json::Object(entries) => format!(
                "{{{}}}",
                entries
                    .iter()
                    .map(|(_, value)| form(value))
                    .collect::<Vec<_>>()
                    .join(",")
            ),
        }
    }

    /// Holds the keys of a scrubbed value to those of the value it was: a key that a rule names
    /// and an empty key stay, every other becomes an invented word that no rule names, the same
    /// key gives the same word everywhere, and two keys give two words. `given` holds what each
    /// replaced key became so far.
    fn keys_fit(
        was: &Json,
        is: &Json,
        rules: &Compiled,
        path: &mut Vec<Place>,
        given: &mut BTreeMap<String, String>,
    ) -> Result<(), TestCaseError> {
        match (was, is) {
            (Json::Object(old), Json::Object(new)) => {
                prop_assert_eq!(old.len(), new.len(), "an object keeps its count of keys");
                for ((key, inner), (written, scrubbed)) in old.iter().zip(new) {
                    if key.is_empty() || rules.names_key(path, key) {
                        prop_assert_eq!(written, key, "the key {} that a rule names stays", key);
                    } else {
                        prop_assert!(
                            words::is_word(written) && !rules.names_anywhere(written),
                            "the key {} became {}, which is no invented word or one that a rule names",
                            key,
                            written
                        );
                        if let Some(before) = given.get(key) {
                            prop_assert_eq!(written, before, "the key {} got two words", key);
                        } else {
                            prop_assert!(
                                !given.values().any(|word| word == written),
                                "two keys became {}",
                                written
                            );
                            given.insert(key.clone(), written.clone());
                        }
                    }
                    path.push(Place::Key(key.clone()));
                    keys_fit(inner, scrubbed, rules, path, given)?;
                    path.pop();
                }
            }
            (Json::List(old), Json::List(new)) => {
                prop_assert_eq!(old.len(), new.len(), "a list keeps its count of items");
                path.push(Place::Item);
                for (inner, scrubbed) in old.iter().zip(new) {
                    keys_fit(inner, scrubbed, rules, path, given)?;
                }
                path.pop();
            }
            _ => {}
        }
        Ok(())
    }

    /// Every value inside a value that is no list and no object, with its path written as a rule
    /// writes it and the class that a rule names it with: `Phrases` for a text that its rule keeps
    /// whole as one of its phrases.
    fn leaves<'a>(value: &'a Json, rules: &Compiled) -> Vec<(String, Option<Class>, &'a Json)> {
        fn walk<'a>(
            value: &'a Json,
            path: &mut Vec<Place>,
            rules: &Compiled,
            found: &mut Vec<(String, Option<Class>, &'a Json)>,
        ) {
            match value {
                Json::Object(entries) => {
                    for (key, inner) in entries {
                        path.push(Place::Key(key.clone()));
                        walk(inner, path, rules, found);
                        path.pop();
                    }
                }
                Json::List(items) => {
                    path.push(Place::Item);
                    for item in items {
                        walk(item, path, rules, found);
                    }
                    path.pop();
                }
                leaf => {
                    let mut written = String::new();
                    for place in path.iter() {
                        match place {
                            Place::Key(key) => {
                                if !written.is_empty() {
                                    written.push('.');
                                }
                                written.push_str(key);
                            }
                            Place::Item => written.push_str("[]"),
                        }
                    }
                    let named = match leaf {
                        Json::String(text) if rules.keeps_whole(path, text) => {
                            Some(Class::Phrases(&[]))
                        }
                        _ => rules.named(path),
                    };
                    found.push((written, named, leaf));
                }
            }
        }
        let mut found = Vec::new();
        walk(value, &mut Vec::new(), rules, &mut found);
        found
    }

    /// A key, often one of a few, so that the drawn rules name the drawn paths.
    fn key() -> BoxedStrategy<String> {
        prop_oneof![
            3 => prop::sample::select(&["a", "b", "id", "at", "text", "path"][..])
                .prop_map(str::to_owned),
            1 => "[a-z_]{1,4}",
        ]
        .boxed()
    }

    /// The phrases that a drawn rule of [`Class::Phrases`] names: two of the form of a phrase of a
    /// harness, and one that has not it, which no rule keeps.
    const DRAWN_PHRASES: &[&str] = &["alder birch", "permission prompt", "home of  zorblax"];

    /// A text as a recording holds one: words, a path of each system, a time, an id, a phrase that
    /// a rule may name, or any characters.
    fn text() -> BoxedStrategy<String> {
        prop_oneof![
            prop::sample::select(DRAWN_PHRASES).prop_map(str::to_owned),
            "[a-zA-Z0-9 ,.:_-]{0,20}",
            "(/[a-z.]{1,6}){1,4}",
            "[A-Z]:(\\\\[a-zA-Z ]{1,6}){1,3}",
            (631_152_000_i64..1_900_000_000).prop_map(|seconds| {
                Timestamp::from_unix_millis(seconds * 1_000)
                    .expect("a time in range")
                    .to_string()
            }),
            "[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}",
            "\\PC{0,10}",
            "[a-z]{1,6}( [a-z]{1,6}){0,3}(\n[a-z]{1,6}){0,2}",
        ]
        .boxed()
    }

    /// A value that is no list and no object.
    fn leaf() -> BoxedStrategy<Json> {
        prop_oneof![
            1 => Just(Json::Null),
            1 => any::<bool>().prop_map(Json::Bool),
            1 => any::<i64>().prop_map(|number| Json::Number(number.into())),
            1 => (-1.0e15..1.0e15_f64).prop_map(|number| Json::Number(float(number))),
            4 => text().prop_map(Json::String),
        ]
        .boxed()
    }

    /// A line: an object of drawn keys, with lists and objects inside it.
    fn tree(leaf: BoxedStrategy<Json>, key: BoxedStrategy<String>) -> BoxedStrategy<Json> {
        let inner_key = key.clone();
        let value = leaf.prop_recursive(3, 32, 4, move |inner| {
            prop_oneof![
                1 => vec(inner.clone(), 0..4).prop_map(Json::List),
                2 => vec((inner_key.clone(), inner), 0..4).prop_map(Json::Object),
            ]
        });
        vec((key, value), 0..6).prop_map(Json::Object).boxed()
    }

    /// A line of drawn texts.
    fn line() -> BoxedStrategy<Json> {
        tree(leaf(), key())
    }

    /// Rules of one to three steps over the drawn keys, of any class.
    fn rules() -> BoxedStrategy<Rules> {
        let step = (
            prop_oneof![3 => key(), 1 => Just("*".to_owned())],
            proptest::bool::weighted(0.3),
        );
        let path = vec(step, 1..4).prop_map(|steps| {
            steps
                .into_iter()
                .map(|(key, items)| if items { format!("{key}[]") } else { key })
                .collect::<Vec<_>>()
                .join(".")
        });
        let class = prop_oneof![
            9 => prop::sample::select(Class::ALL),
            1 => Just(Class::Phrases(DRAWN_PHRASES)),
        ];
        vec((path, class), 0..10).prop_map(Rules).boxed()
    }

    /// A text that holds a planted value: as it is, in capitals, as the name of a folder or of a
    /// file in a path, in hex, in base64 at any alignment, or across lines.
    fn planted_text() -> BoxedStrategy<String> {
        (
            "[a-z]{1,8}",
            0..10_000_u32,
            0..7_u8,
            0..3_usize,
            "[a-z ]{0,6}",
        )
            .prop_map(|(door, count, spelling, before, around)| {
                let value = planted::value(&door, count);
                let spelled = match spelling {
                    0 => value,
                    1 => value.to_uppercase(),
                    2 => format!("/home/someone/{value}/notes.md"),
                    3 => value.bytes().map(|byte| format!("{byte:02X}")).collect(),
                    4 => {
                        let mut bytes = vec![b'x'; before];
                        bytes.extend(value.bytes());
                        planted::base64(&bytes)
                    }
                    5 => format!(r"C:\Users\someone\work\{value}.rs"),
                    _ => format!("a first line\n{value} and more"),
                };
                format!("{around}{spelled}{around}")
            })
            .boxed()
    }

    /// Whether a planted value is in what a rule keeps of a text, or in a key that a rule names,
    /// where the scrub fails.
    fn exposed(value: &Json, rules: &Compiled) -> bool {
        fn in_keys(value: &Json, rules: &Compiled, path: &mut Vec<Place>) -> bool {
            match value {
                Json::Object(entries) => entries.iter().any(|(key, inner)| {
                    let named = rules.names_key(path, key) && planted::holds(key);
                    path.push(Place::Key(key.clone()));
                    let inside = in_keys(inner, rules, path);
                    path.pop();
                    named || inside
                }),
                Json::List(items) => {
                    path.push(Place::Item);
                    let inside = items.iter().any(|item| in_keys(item, rules, path));
                    path.pop();
                    inside
                }
                _ => false,
            }
        }
        let kept = leaves(value, rules).into_iter().any(|(_, named, leaf)| {
            matches!(leaf, Json::String(text) if planted::holds(kept_part(named, text)))
        });
        kept || in_keys(value, rules, &mut Vec::new())
    }

    /// How a drawn time is written.
    #[derive(Clone, Copy, Debug)]
    enum Spelt {
        /// In UTC, with as many digits of the fraction of its second.
        Utc(u8),
        /// At an offset of as many minutes, with as many digits of the fraction.
        Offset(i64, u8),
        /// A number of milliseconds.
        Millis,
        /// A number of seconds.
        Seconds,
        /// The digits of its milliseconds.
        MillisText,
    }

    fn spelt() -> BoxedStrategy<Spelt> {
        let digits = prop::sample::select(&[0_u8, 3, 6, 9][..]);
        prop_oneof![
            digits.clone().prop_map(Spelt::Utc),
            ((-48..=56_i64).prop_map(|quarters| quarters * 15), digits)
                .prop_map(|(minutes, digits)| Spelt::Offset(minutes, digits)),
            Just(Spelt::Millis),
            Just(Spelt::Seconds),
            Just(Spelt::MillisText),
        ]
        .boxed()
    }

    /// A time of RFC 3339, written from the time of day at the offset by the timestamp of
    /// hive-core.
    fn rfc(ms: i64, minutes: i64, digits: u8) -> String {
        let local = Timestamp::from_unix_millis(ms + minutes * 60_000)
            .expect("a time in range")
            .to_string();
        let (seconds, fraction) = local
            .trim_end_matches('Z')
            .split_once('.')
            .expect("a timestamp has a fraction");
        let fraction = match digits {
            0 => String::new(),
            3 => format!(".{fraction}"),
            6 => format!(".{fraction}000"),
            _ => format!(".{fraction}000000"),
        };
        let zone = match minutes {
            0 => "Z".to_owned(),
            _ => format!(
                "{}{:02}:{:02}",
                if minutes < 0 { '-' } else { '+' },
                minutes.abs() / 60,
                minutes.abs() % 60
            ),
        };
        format!("{seconds}{fraction}{zone}")
    }

    /// A time written so, and the time that it says: a form without milliseconds says whole
    /// seconds.
    fn spell(ms: i64, spelt: Spelt) -> (Json, i64) {
        let seconds = ms - ms.rem_euclid(1_000);
        match spelt {
            Spelt::Utc(0) | Spelt::Offset(_, 0) => {
                let minutes = if let Spelt::Offset(minutes, _) = spelt {
                    minutes
                } else {
                    0
                };
                (Json::String(rfc(seconds, minutes, 0)), seconds)
            }
            Spelt::Utc(digits) => (Json::String(rfc(ms, 0, digits)), ms),
            Spelt::Offset(minutes, digits) => (Json::String(rfc(ms, minutes, digits)), ms),
            Spelt::Millis => (Json::Number(ms.into()), ms),
            Spelt::Seconds => (Json::Number(ms.div_euclid(1_000).into()), seconds),
            Spelt::MillisText => (Json::String(ms.to_string()), ms),
        }
    }

    /// The time in milliseconds that a scrubbed time says, read by the timestamp of hive-core, and
    /// whether it keeps the digits of its fraction.
    fn said(value: &Json, spelt: Spelt) -> Result<i64, TestCaseError> {
        let digits = match spelt {
            Spelt::Utc(digits) | Spelt::Offset(_, digits) => usize::from(digits),
            Spelt::Millis | Spelt::MillisText => 3,
            Spelt::Seconds => 0,
        };
        match (value, spelt) {
            (Json::Number(number), Spelt::Seconds) => {
                Ok(number.as_i64().unwrap_or(i64::MIN) * 1_000)
            }
            (Json::Number(number), _) => Ok(number.as_i64().unwrap_or(i64::MIN)),
            (Json::String(text), Spelt::MillisText) => Ok(text.parse().unwrap_or(i64::MIN)),
            (Json::String(text), _) => {
                let Some(text) = text.strip_suffix('Z') else {
                    return Err(TestCaseError::fail(format!("{text} is no time in UTC")));
                };
                let (seconds, fraction) = text.split_once('.').unwrap_or((text, ""));
                prop_assert_eq!(
                    fraction.len(),
                    digits,
                    "the time {} keeps the digits of its fraction",
                    text
                );
                let millis = format!("{:0<3}", &fraction[..digits.min(3)]);
                prop_assert!(fraction.len() <= 3 || fraction[3..].bytes().all(|byte| byte == b'0'));
                format!("{seconds}.{millis}Z")
                    .parse::<Timestamp>()
                    .map(Timestamp::unix_millis)
                    .map_err(|_| TestCaseError::fail(format!("hive-core reads no time in {text}")))
            }
            (other, _) => Err(TestCaseError::fail(format!("a time became {other:?}"))),
        }
    }

    /// An id of the forms that the harnesses use.
    fn id_text() -> BoxedStrategy<String> {
        prop_oneof![
            "[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}",
            "toolu_[0-9A-Za-z]{2,12}",
            "[a-z]{1,4}-[0-9]{1,4}",
            "[0-9]{2,6}",
            "[a-zA-Zé]{2,6}",
        ]
        .boxed()
    }

    proptest! {
        #![proptest_config(config())]

        #[test]
        fn the_named_keys_and_the_types_of_a_line_stay(lines in vec(line(), 1..4), rules in rules()) {
            let Some(scrubbed) = scrub_unless_refused(&rules, &lines)? else {
                return Ok(());
            };
            let compiled = Compiled::new(&rules);
            // The words of the keys hold across the lines of one scrub.
            let mut given = BTreeMap::new();
            for (line, scrubbed) in lines.iter().zip(&scrubbed) {
                let read: Json = serde_json::from_str(scrubbed).expect("a scrubbed line is JSON");
                prop_assert_eq!(form(&read), form(line));
                keys_fit(line, &read, &compiled, &mut Vec::new(), &mut given)?;
            }
        }

        #[test]
        fn an_id_keeps_its_form_and_two_ids_stay_two(
            ids in vec(id_text(), 1..12),
            picks in vec(0..64_usize, 1..40),
        ) {
            let mut scrubber = Scrubber::new(Rules(vec![("id".to_owned(), Class::Id)]), Vec::new());
            let mut given: BTreeMap<String, String> = BTreeMap::new();
            for pick in picks {
                let old = &ids[pick % ids.len()];
                let line = Json::Object(vec![("id".to_owned(), Json::String(old.clone()))]);
                let scrubbed = scrubber
                    .line(&serde_json::to_string(&line).expect("a line writes"), &mut Report::default())
                    .map_err(|error| TestCaseError::fail(error.to_string()))?;
                let new = serde_json::from_str::<Value>(&scrubbed).expect("JSON")["id"]
                    .as_str()
                    .map(str::to_owned)
                    .unwrap_or_default();
                if let Some(before) = given.get(old) {
                    prop_assert_eq!(&new, before, "the id {} got two ids", old);
                }
                prop_assert_eq!(shape(&new), shape(old), "the id {} became {}", old, new);
                given.insert(old.clone(), new);
            }
            let apart: BTreeSet<&String> = given.values().collect();
            prop_assert_eq!(apart.len(), given.len(), "two ids became one: {:?}", given);
        }

        #[test]
        fn a_path_keeps_its_depth_its_separators_and_its_ending(
            start in prop::sample::select(&["", "C:", "~", ".", "..", "work"][..]),
            home in prop::sample::select(&["", "home", "Users"][..]),
            owner in "[a-z]{2,8}",
            parts in vec(prop_oneof!["[a-zA-Z0-9 _-]{2,10}", "\\.[a-z]{2,8}"], 0..5),
            ending in prop::sample::select(&["", ".rs", ".md", ".jsonl", ".toml", ".tar.gz", ".smith", ".x7", ".PDF"][..]),
            separators in vec(prop::sample::select(&["/", "\\"][..]), 9),
        ) {
            let mut names: Vec<String> = vec![start.to_owned()];
            if !home.is_empty() {
                names.extend([home.to_owned(), owner]);
            }
            // The ending goes on a drawn part, the name of a file.
            let ended = !parts.is_empty() && !ending.is_empty();
            names.extend(parts);
            if let Some(last) = names.last_mut().filter(|_| ended) {
                last.push_str(ending);
            }
            let path = names
                .iter()
                .enumerate()
                .map(|(index, name)| if index == 0 { name.clone() } else { format!("{}{name}", separators[index % 9]) })
                .collect::<String>();
            let scrubbed = scrub_one(Class::Path, &path);
            let separated = |text: &str| text.chars().filter(|c| matches!(c, '/' | '\\')).collect::<String>();
            prop_assert_eq!(separated(&scrubbed), separated(&path), "{} became {}", path, scrubbed);
            let olds: Vec<&str> = path.split(['/', '\\']).collect();
            let news: Vec<&str> = scrubbed.split(['/', '\\']).collect();
            prop_assert_eq!(news.len(), olds.len(), "{} became {}", path, scrubbed);
            for (index, (old, new)) in olds.iter().zip(&news).enumerate() {
                if old.is_empty() {
                    prop_assert!(new.is_empty(), "an empty part of {} stays empty", path);
                } else if index > 0 && is_home(olds[index - 1]) {
                    prop_assert_eq!(*new, "dev", "the owner of a home in {} is the invented one", path);
                } else if old.chars().count() < 2
                    || !old.chars().any(char::is_alphanumeric)
                    || is_home(old)
                    || (index == 0 && is_drive(old))
                {
                    prop_assert_eq!(new, old, "a part of {} that holds no name stays", path);
                } else if index == 0 && old.starts_with('~') {
                    prop_assert_eq!(*new, "~dev");
                } else {
                    let (dot, rest) = new.strip_prefix('.').map_or(("", *new), |rest| (".", rest));
                    prop_assert_eq!(dot == ".", old.starts_with('.'), "{} keeps its leading dot", path);
                    let word = if index == names.len() - 1 && ended {
                        let last = ending.rsplit('.').next().unwrap_or_default();
                        let (stem, written) = rest.rsplit_once('.').unwrap_or((rest, ""));
                        if is_ending(last) {
                            prop_assert_eq!(written, last, "{} keeps the known ending of its file name", path);
                        } else {
                            prop_assert!(words::is_word(written), "{} replaces its ending of no known kind, as {}", path, written);
                        }
                        stem
                    } else {
                        rest
                    };
                    prop_assert!(words::is_word(word), "{} became {} in {}", old, word, scrubbed);
                }
            }
        }

        #[test]
        fn a_text_keeps_its_lines_and_its_words_by_count(
            lines in vec((vec("[a-zA-Z0-9,.!?'é/:]{1,9}", 0..7), "[ \t]{1,3}", any::<bool>()), 1..6),
        ) {
            let mut text = String::new();
            for (index, (words, gap, crlf)) in lines.iter().enumerate() {
                if index > 0 {
                    text.push_str(if *crlf { "\r\n" } else { "\n" });
                }
                text.push_str(&words.join(gap));
            }
            let scrubbed = scrub_one(Class::Text, &text);
            prop_assert_eq!(scrubbed.split('\n').count(), text.split('\n').count());
            for (old, new) in text.split('\n').zip(scrubbed.split('\n')) {
                prop_assert_eq!(new.split_whitespace().count(), old.split_whitespace().count());
                prop_assert!(new.split_whitespace().all(words::is_word), "{} holds a word of no list", new);
            }
            let spaces = |text: &str| text.chars().filter(|c| c.is_whitespace()).collect::<String>();
            prop_assert_eq!(spaces(&scrubbed), spaces(&text));
        }

        #[test]
        fn the_times_keep_their_differences(
            times in vec((631_152_000_000_i64..1_900_000_000_000, spelt()), 1..8),
        ) {
            let drawn: Vec<(Json, i64)> = times.iter().map(|(ms, spelt)| spell(*ms, *spelt)).collect();
            let line = Json::Object(vec![(
                "at".to_owned(),
                Json::List(drawn.iter().map(|(value, _)| value.clone()).collect()),
            )]);
            let rules = Rules(vec![("at[]".to_owned(), Class::Time)]);
            let scrubbed = scrub_lines(&rules, &[serde_json::to_string(&line).expect("a line writes")])?;
            let Ok(Json::Object(entries)) = serde_json::from_str::<Json>(&scrubbed[0]) else {
                return Err(TestCaseError::fail("a scrubbed line is an object"));
            };
            let Some((_, Json::List(values))) = entries.first() else {
                return Err(TestCaseError::fail("the times stay a list"));
            };
            let mut says = Vec::new();
            for (value, (_, spelt)) in values.iter().zip(&times) {
                says.push(said(value, *spelt)?);
            }
            prop_assert_eq!(says.len(), drawn.len());
            prop_assert!((BASE_MS..BASE_MS + 1_000).contains(&says[0]), "the first time {} falls in the first second of the base time", says[0]);
            for (index, ((_, at), new)) in drawn.iter().zip(&says).enumerate() {
                prop_assert_eq!(new - says[0], at - drawn[0].1, "time {} keeps its difference from the first", index);
            }
        }

        #[test]
        fn a_key_under_no_rule_is_replaced(added in vec(("new_[a-z]{1,6}", tree(leaf(), key())), 1..4)) {
            let Ok(Json::Object(mut entries)) =
                serde_json::from_str::<Json>(&native("6f1c2a9e", START_MS, 1, tool("toolu_1")))
            else {
                return Err(TestCaseError::fail("a line of the native dialect is an object"));
            };
            // At the root of the line, and inside a step that the rules know.
            for (key, value) in &added {
                entries.push((key.clone(), value.clone()));
                if let Some((_, Json::Object(step))) = entries.iter_mut().find(|(key, _)| key == "step")
                    && let Some((_, Json::Object(call))) = step.first_mut()
                {
                    call.push((key.clone(), value.clone()));
                }
            }
            let line = Json::Object(entries);
            let scrubbed = scrub_lines(&Rules::native(), &[serde_json::to_string(&line).expect("a line writes")])?;
            let read: Json = serde_json::from_str(&scrubbed[0]).expect("a scrubbed line is JSON");
            let rules = Compiled::new(&Rules::native());
            // The keys that a release adds become invented words, and those of the dialect stay.
            prop_assert!(!scrubbed[0].contains("new_"), "a key under no rule stays: {}", scrubbed[0]);
            keys_fit(&line, &read, &rules, &mut Vec::new(), &mut BTreeMap::new())?;
            let (old, new) = (leaves(&line, &rules), leaves(&read, &rules));
            prop_assert_eq!(old.len(), new.len());
            for ((path, named, was), (_, _, now)) in old.iter().zip(&new) {
                match (named, now) {
                    (Some(Class::Keep), _) => prop_assert_eq!(was, now, "the kept value at {} stays", path),
                    (Some(_), _) => {}
                    (None, Json::String(text)) => prop_assert!(
                        text.split_whitespace().all(words::is_word),
                        "the text at {}, under no rule, became {:?}", path, text
                    ),
                    (None, Json::Number(number)) => prop_assert_eq!(number.as_f64(), Some(0.0), "the number at {} under no rule", path),
                    (None, _) => prop_assert_eq!(was, now, "a flag or a null at {} stays", path),
                }
            }
        }

        #[test]
        fn a_planted_value_never_comes_through(
            line in tree(
                prop_oneof![3 => leaf(), 2 => planted_text().prop_map(Json::String)].boxed(),
                prop_oneof![9 => key(), 1 => planted_text()].boxed(),
            ),
            rules in rules(),
        ) {
            let compiled = Compiled::new(&rules);
            let (exposed, refused) = (exposed(&line, &compiled), refused(&line, &compiled));
            let mut scrubber = Scrubber::new(rules, Vec::new());
            match scrubber.line(&serde_json::to_string(&line).expect("a line writes"), &mut Report::default()) {
                Ok(scrubbed) => {
                    prop_assert!(!scrubbed.to_lowercase().contains(planted::MARK), "a planted value came through: {}", scrubbed);
                    prop_assert!(!planted::holds(&scrubbed), "a planted value came through: {}", scrubbed);
                    prop_assert!(!exposed, "a planted value in a key or under a kept rule came through");
                    prop_assert!(!refused, "a kept text of no form of a word came through");
                }
                Err(NotScrubbed::NotAWord(file, number)) => {
                    prop_assert!(refused, "the scrub failed where every kept text is a word");
                    prop_assert_eq!((file.as_str(), number), ("", 1));
                }
                Err(NotScrubbed::StillHolds(file, number)) => {
                    prop_assert!(exposed && !refused, "the scrub failed where every planted value is replaced");
                    prop_assert_eq!((file.as_str(), number), ("", 1));
                }
                Err(other) => prop_assert!(false, "the scrub failed: {}", other),
            }
        }

        #[test]
        fn scrubbing_twice_changes_nothing(lines in vec(line(), 1..4), rules in rules()) {
            let Some(once) = scrub_unless_refused(&rules, &lines)? else {
                return Ok(());
            };
            let twice = scrub_lines(&rules, &once)?;
            prop_assert_eq!(twice, once);
        }

        #[test]
        fn what_the_scrubber_writes_has_the_form_that_the_check_holds_it_to(
            lines in vec(line(), 1..4),
            rules in rules(),
        ) {
            let Some(scrubbed) = scrub_unless_refused(&rules, &lines)? else {
                return Ok(());
            };
            let compiled = Compiled::new(&rules);
            for line in &scrubbed {
                let read: Json = serde_json::from_str(line).expect("a scrubbed line is JSON");
                let outside = check::texts_outside(&read, &compiled);
                prop_assert!(outside.is_empty(), "the check finds {:?} in what the scrubber wrote: {}", outside, line);
            }
        }
    }

    #[test]
    fn the_same_id_gets_the_same_id_in_every_file() {
        let scratch = Scratch::new("ids");
        let recording = scratch.0.join("recording");
        fs::create_dir_all(&recording).expect("a recording folder is made");
        let (session, worker, call) = (
            "6f1c2a9e-0b7d-4e3a-9c5f-2d8e1b4a7c30",
            "worker-77-B",
            "toolu_01ABcd",
        );
        let write = |name: &str, lines: &[String]| {
            let text: String = lines.iter().map(|line| format!("{line}\n")).collect();
            fs::write(recording.join(name), text).expect("a file of the recording is written");
        };
        fs::write(
            recording.join("recording.json"),
            "{\n  \"harness\": \"hive-fake\",\n  \"version\": \"1.4.2\",\n  \"system\": \"linux\",\n  \"surfaces\": [\"hook_command\", \"stream\", \"transcript\"],\n  \"note\": \"recorded on a quiet evening\"\n}\n",
        )
        .expect("the recording is described");
        write(
            "hooks.jsonl",
            &[format!(
                r#"{{"point":"pre_tool","input":{},"answer":"go_on"}}"#,
                native(session, START_MS + 10, 1, tool(call))
            )],
        );
        write(
            "stream.jsonl",
            &[
                native(session, START_MS, 0, Step::Start { resumed_from: None }),
                native(session, START_MS + 10, 1, tool(call)),
                native(
                    session,
                    START_MS + 20,
                    2,
                    Step::Spawn {
                        session: worker.to_owned(),
                        role: None,
                    },
                ),
            ],
        );
        write(
            "transcript.jsonl",
            &[
                native(session, START_MS + 10, 1, tool(call)),
                native(
                    worker,
                    START_MS + 1_030,
                    0,
                    Step::Start {
                        resumed_from: Some(session.to_owned()),
                    },
                ),
            ],
        );

        let fixture = scratch.0.join("fixture");
        let report = Scrubber::new(Rules::native(), Vec::new())
            .folder(&recording, &fixture)
            .expect("the recording scrubs");

        let read = |name: &str| -> Vec<Value> {
            let text = fs::read_to_string(fixture.join(name)).expect("a file of the fixture");
            assert!(
                text.ends_with('\n') && !text.contains('\r'),
                "every line of {name} ends with a line feed"
            );
            text.lines()
                .map(|line| serde_json::from_str(line).expect("a line of the fixture is JSON"))
                .collect()
        };
        let (hooks, stream, transcript) = (
            read("hooks.jsonl"),
            read("stream.jsonl"),
            read("transcript.jsonl"),
        );
        assert_eq!(
            (hooks.len(), stream.len(), transcript.len()),
            (1, 3, 2),
            "each file keeps its count of lines"
        );

        let new_session = &stream[0]["session"];
        for (place, value) in [
            (
                "input.session of hooks.jsonl",
                &hooks[0]["input"]["session"],
            ),
            ("line 2 of stream.jsonl", &stream[1]["session"]),
            ("line 3 of stream.jsonl", &stream[2]["session"]),
            ("line 1 of transcript.jsonl", &transcript[0]["session"]),
            (
                "step.start.resumed_from of transcript.jsonl",
                &transcript[1]["step"]["start"]["resumed_from"],
            ),
        ] {
            assert_eq!(
                value, new_session,
                "the session at {place} gets the id that it gets in the first line of the stream"
            );
        }
        let new_worker = &stream[2]["step"]["spawn"]["session"];
        assert_eq!(
            &transcript[1]["session"], new_worker,
            "the worker in the transcript gets the id that it gets where it is spawned"
        );
        assert_ne!(new_worker, new_session, "two ids stay two");
        let new_call = &hooks[0]["input"]["step"]["tool"]["id"];
        assert_eq!(&stream[1]["step"]["tool"]["id"], new_call);
        assert_eq!(&transcript[0]["step"]["tool"]["id"], new_call);
        for (old, new) in [
            (session, new_session),
            (worker, new_worker),
            (call, new_call),
        ] {
            let new = new.as_str().expect("an id stays a text");
            assert_eq!(shape(new), shape(old), "the id {new} has the form of {old}");
            assert_ne!(new, old, "an id is replaced");
        }

        // The first time read, in hooks.jsonl, falls in the first second of the base time, and
        // every difference stays.
        let at = |line: &Value| line["at_ms"].as_i64().expect("a time stays a number");
        assert_eq!(
            Timestamp::from_unix_millis(at(&stream[0]))
                .expect("a time in range")
                .to_string(),
            "2030-01-07T08:00:00.000Z"
        );
        assert_eq!(
            [
                at(&hooks[0]["input"]),
                at(&stream[1]),
                at(&stream[2]),
                at(&transcript[1])
            ],
            [BASE_MS + 10, BASE_MS + 10, BASE_MS + 20, BASE_MS + 1_030]
        );

        // The kept words stay, and every other value is replaced, as is the key that no rule
        // names.
        assert_eq!(stream[0]["workspace"], "/home/dev/alder/birch");
        assert_eq!(stream[1]["step"]["tool"]["name"], "read");
        assert_eq!(stream[1]["step"]["tool"]["input"], "alder");
        assert_eq!(hooks[0]["answer"], "go_on");
        let described: Value = serde_json::from_str(
            &fs::read_to_string(fixture.join("recording.json")).expect("recording.json"),
        )
        .expect("recording.json is JSON");
        assert_eq!(
            described,
            serde_json::json!({
                "harness": "hive-fake",
                "version": "1.4.2",
                "system": "linux",
                "surfaces": ["hook_command", "stream", "transcript"],
                "alder": "alder birch cedar dune ember",
            })
        );
        assert_eq!(report.keys, 1, "the key note alone is replaced");

        // The fixture says how it was made.
        let scrubbed: Value = serde_json::from_str(
            &fs::read_to_string(fixture.join(SCRUBBED)).expect("the fixture says how"),
        )
        .expect("scrubbed.json is JSON");
        assert_eq!(scrubbed["scrubbed"], SCRUBBED_FORM);
        let rules: Vec<(String, Class)> = scrubbed["rules"]
            .as_array()
            .expect("the rules are a list")
            .iter()
            .map(|rule| {
                (
                    rule[0].as_str().expect("a path").to_owned(),
                    Class::of_spelling(rule[1].as_str().expect("a class")).expect("a known class"),
                )
            })
            .collect();
        assert_eq!(Rules(rules), Rules::native());
        assert_eq!(scrubbed["replaced"]["id"], report.replaced[&Class::Id]);
        assert_eq!(scrubbed["kept"], report.kept);
        assert_eq!(scrubbed["keys"], report.keys);
    }

    #[test]
    fn an_object_keyed_by_data_keeps_none_of_its_keys() {
        // R4's first experiment: objects keyed by a path and by a person, as a harness may key
        // the backups of the files that it edits, under the rules of the native dialect.
        let mut scrubber = Scrubber::new(Rules::native(), Vec::new());
        let mut report = Report::default();
        let mut scrub = |line: &str| {
            scrubber
                .line(line, &mut report)
                .unwrap_or_else(|error| panic!("{line} scrubs: {error}"))
        };
        assert_eq!(
            scrub(r#"{"files":{"/srv/clients/zorblax/payroll.xlsx":{"version":1}}}"#),
            r#"{"alder":{"birch":{"cedar":0}}}"#
        );
        assert_eq!(
            scrub(r#"{"reviewers":{"Øvexmor Quill":"approved"}}"#),
            r#"{"dune":{"ember":"alder"}}"#
        );
        // The same key gets the same word in every line, a key that a rule names stays, and so
        // does an empty key.
        assert_eq!(
            scrub(r#"{"files":{},"version":"1.4.2","":true}"#),
            r#"{"alder":{},"version":"1.4.2","":true}"#
        );
        assert_eq!(report.keys, 6);
        // A word that a rule names as a key is not handed out, so that no replaced key meets one.
        let mut scrubber =
            Scrubber::new(Rules(vec![("alder".to_owned(), Class::Keep)]), Vec::new());
        assert_eq!(
            scrubber
                .line(r#"{"alder":"kept","zorblax":"x"}"#, &mut Report::default())
                .expect("the line scrubs"),
            r#"{"alder":"kept","birch":"alder"}"#
        );
    }

    #[test]
    fn a_kept_text_is_a_word_of_a_harness_and_a_widened_name_keeps_its_known_part() {
        // R4's fields: a model that a provider serves under an ARN or under a path, the tools of
        // an MCP server, and a system that a recorder wrote with `uname -a`.
        let scrub = |line: &str| {
            Scrubber::new(Rules::native(), Vec::new()).line(line, &mut Report::default())
        };
        for (line, scrubbed) in [
            (
                r#"{"model":"arn:aws:bedrock:us-east-1:123456789012:inference-profile/us.anthropic.claude-sonnet-4-20250514-v1:0"}"#,
                r#"{"model":"alder/us.anthropic.claude-sonnet-4-20250514-v1:0"}"#,
            ),
            (
                r#"{"step":{"request":{"model":"projects/zorblax-prod/locations/us-east5/publishers/anthropic/models/claude-sonnet-4@20250514"}}}"#,
                r#"{"step":{"request":{"model":"alder/birch/cedar/dune/ember/fern/grove/claude-sonnet-4@20250514"}}}"#,
            ),
            (
                r#"{"step":{"tool":{"name":"mcp__zorblax-jira__create_issue"}}}"#,
                r#"{"step":{"tool":{"name":"mcp__alder__birch"}}}"#,
            ),
            (
                r#"{"step":{"permission":{"tool":"zorblax__payroll"}}}"#,
                r#"{"step":{"permission":{"tool":"alder__birch"}}}"#,
            ),
            // The decision names the tool that its ask named, and keeps no more of it.
            (
                r#"{"step":{"decided":{"tool":"mcp__zorblax-jira__create_issue","verdict":"allow"}}}"#,
                r#"{"step":{"decided":{"tool":"mcp__alder__birch","verdict":"allow"}}}"#,
            ),
            (
                r#"{"model":"opus-5.5","step":{"tool":{"name":"read"}}}"#,
                r#"{"model":"opus-5.5","step":{"tool":{"name":"read"}}}"#,
            ),
        ] {
            assert_eq!(scrub(line).expect("the line scrubs"), scrubbed);
        }
        for line in [
            r#"{"version":"2.0.31 (zorblax build)"}"#,
            r#"{"model":"opus at zorblax"}"#,
            r#"{"model":"models/zorblax@home"}"#,
            r#"{"step":{"tool":{"name":"zorblax payroll"}}}"#,
            r#"{"step":"/home/zorblax"}"#,
        ] {
            let error = scrub(line).expect_err("a kept text of no form of a word fails the scrub");
            assert!(
                matches!(&error, NotScrubbed::NotAWord(file, 1) if file.is_empty()),
                "{line} fails with {error:?}"
            );
            assert!(!error.to_string().contains("zorblax"), "{error}");
        }
        let scratch = Scratch::new("system");
        let recording = scratch.0.join("recording");
        fs::create_dir_all(&recording).expect("a recording folder is made");
        fs::write(
            recording.join("recording.json"),
            r##"{"harness":"hive-fake","system":"Linux zorblax-laptop 6.8.0-45-generic #45-Ubuntu SMP x86_64 GNU/Linux"}"##,
        )
        .expect("the recording is described");
        let fixture = scratch.0.join("fixture");
        let error = Scrubber::new(Rules::native(), Vec::new())
            .folder(&recording, &fixture)
            .expect_err("a system described with its host fails the scrub");
        assert!(
            matches!(&error, NotScrubbed::NotAWord(file, 1) if file == "recording.json"),
            "{error:?}"
        );
        assert!(!error.to_string().contains("zorblax"), "{error}");
        assert!(!fixture.exists(), "a refused recording writes no fixture");
    }

    /// Phrases that the list of background sessions of Claude Code writes for what a session waits
    /// for.
    const WAITING: &[&str] = &["permission prompt", "input needed"];

    #[test]
    fn a_phrase_that_its_rule_names_is_kept_whole_and_no_other() {
        // The list of background sessions of Claude Code 2.1.347 says that a session waits for a
        // permission with the phrase `permission prompt`.
        let rules = || {
            Rules(vec![
                ("[].waitingFor".to_owned(), Class::Phrases(WAITING)),
                ("[].state".to_owned(), Class::Keep),
                // Only the first rule that names a path decides what is kept there.
                ("[].state".to_owned(), Class::Phrases(WAITING)),
                (
                    "[].odd".to_owned(),
                    Class::Phrases(&["permission  prompt", "at /home/zorblax", " input"]),
                ),
            ])
        };
        let scrub =
            |line: &str| Scrubber::new(rules(), Vec::new()).line(line, &mut Report::default());
        for line in [
            r#"[{"waitingFor":"permission prompt","state":"blocked"}]"#,
            r#"[{"waitingFor":"input needed"},{"waitingFor":""}]"#,
        ] {
            assert_eq!(scrub(line).expect("the line scrubs"), line);
        }
        for (key, text) in [
            // A phrase that the rule does not name, or that is written otherwise.
            ("waitingFor", "zorblax prompt"),
            ("waitingFor", "permission prompt "),
            ("waitingFor", "Permission prompt"),
            // A named phrase that has not the form of a phrase of a harness.
            ("odd", "permission  prompt"),
            ("odd", "at /home/zorblax"),
            ("odd", " input"),
        ] {
            let line = Value::Array(vec![serde_json::json!({ key: text })]).to_string();
            let scrubbed: Value =
                serde_json::from_str(&scrub(&line).expect("the line scrubs")).expect("JSON");
            let written = scrubbed[0][key].as_str().expect("a text");
            assert!(
                written != text && written.split_whitespace().all(words::is_word),
                "{text:?} under {key} is replaced as a text: {written:?}"
            );
        }
        // A phrase under a rule that keeps words, which the rule after it names.
        let error = scrub(r#"[{"state":"permission prompt"}]"#)
            .expect_err("a text that its first rule does not keep fails");
        assert!(
            matches!(&error, NotScrubbed::NotAWord(file, 1) if file.is_empty()),
            "{error:?}"
        );
        // A named phrase at a path that no rule names is a text.
        let replaced = scrub(r#"{"waitingFor":"permission prompt"}"#).expect("the line scrubs");
        assert!(!replaced.contains("prompt"), "{replaced}");

        // A fixture names the phrases of its rule in its scrubbed.json, and the check of the
        // fixtures holds its lines to them.
        let scratch = Scratch::new("phrases");
        let recording = scratch.0.join("recording");
        fs::create_dir_all(&recording).expect("a recording folder is made");
        fs::write(
            recording.join("recording.json"),
            r#"{"harness":"claude-code","system":"windows"}"#,
        )
        .expect("the recording is described");
        let listed = r#"[{"waitingFor":"permission prompt","state":"blocked"},{"waitingFor":"input needed","state":"blocked"}]"#;
        let unnamed = r#"[{"waitingFor":"worker","state":"blocked"}]"#;
        fs::write(
            recording.join("stream.jsonl"),
            format!("{listed}\n{unnamed}\n"),
        )
        .expect("the list is written");
        let named = || {
            Rules(vec![
                ("[].waitingFor".to_owned(), Class::Phrases(WAITING)),
                ("[].state".to_owned(), Class::Keep),
            ])
        };
        let fixture = scratch.0.join("fixture");
        Scrubber::new(named(), Vec::new())
            .folder(&recording, &fixture)
            .expect("the recording scrubs");
        let scrubbed = fs::read_to_string(fixture.join(SCRUBBED)).expect("scrubbed.json reads");
        assert!(
            scrubbed.contains(
                r#"    ["[].waitingFor", "text", ["permission prompt", "input needed"]],
    ["[].state", "keep"]
"#
            ),
            "{scrubbed}"
        );
        let stream = fs::read_to_string(fixture.join("stream.jsonl")).expect("the list reads");
        let mut written = stream.lines();
        assert_eq!(written.next(), Some(listed));
        let replaced = written.next().expect("a second line");
        assert!(!replaced.contains("worker"), "{replaced}");
        for entry in fs::read_dir(&fixture).expect("the fixture is written") {
            let file = entry.expect("a file of the fixture").path();
            let bytes = fs::read(&file).expect("a file reads");
            let findings = check::check(&file, &bytes, Some(Path::new("")), &[]);
            assert!(findings.is_empty(), "{}: {findings:?}", file.display());
        }

        // Rules that name a phrase of no form of a phrase write no fixture, since the check would
        // not read them.
        let refused = scratch.0.join("refused");
        let error = Scrubber::new(rules(), Vec::new())
            .folder(&recording, &refused)
            .expect_err("a phrase of no form fails the scrub of a folder");
        assert!(
            matches!(&error, NotScrubbed::NotAPhrase(path) if path == "[].odd"),
            "{error:?}"
        );
        assert!(
            error
                .to_string()
                .starts_with("the rule of [].odd names a phrase that has not the form"),
            "{error}"
        );
        assert!(!error.to_string().contains("zorblax"), "{error}");
        assert!(!refused.exists());
    }

    #[test]
    fn a_word_that_a_rule_of_phrases_does_not_name_is_replaced() {
        let rules = Rules(vec![("[].waitingFor".to_owned(), Class::Phrases(WAITING))]);
        let mut report = Report::default();
        let scrubbed = Scrubber::new(rules, Vec::new())
            .line(
                r#"[{"waitingFor":"worker"},{"waitingFor":"permission"}]"#,
                &mut report,
            )
            .expect("the line scrubs");
        let scrubbed: Value = serde_json::from_str(&scrubbed).expect("JSON");
        for (at, word) in ["worker", "permission"].into_iter().enumerate() {
            let written = scrubbed[at]["waitingFor"].as_str().expect("a text");
            assert!(
                written != word && words::is_word(written),
                "{word} is replaced by an invented word: {written}"
            );
        }
        assert_eq!(report.kept, 0, "{report:?}");
        assert_eq!(report.replaced.get(&Class::Text), Some(&2), "{report:?}");
    }

    #[test]
    fn a_file_name_keeps_only_an_ending_of_a_known_kind() {
        // R4's names: an ending that is a name, and one of no known kind.
        for (path, scrubbed) in [
            ("/home/zorblax/cv.smith", "/home/dev/alder.birch"),
            ("/srv/notes.zorblx", "/alder/birch.cedar"),
            ("/srv/main.rs", "/alder/birch.rs"),
            (r"C:\Users\zorblax\REPORT.PDF", r"C:\Users\dev\alder.PDF"),
            ("/srv/archive.tar.gz", "/alder/birch.gz"),
            ("/srv/.bashrc", "/alder/.birch"),
        ] {
            assert_eq!(scrub_one(Class::Path, path), scrubbed, "{path}");
        }
    }

    #[test]
    fn a_value_planted_through_every_door_never_comes_through() {
        let scratch = Scratch::new("doors");
        let recording = scratch.0.join("recording");
        fs::create_dir_all(&recording).expect("a recording folder is made");
        fs::write(
            recording.join("recording.json"),
            r#"{"harness":"hive-fake"}"#,
        )
        .expect("the recording is described");
        let planted = |door: &str| {
            assert!(planted::DOORS.contains(&door), "{door} is a door");
            planted::value(door, 1)
        };
        let folder = format!("/home/someone/{}", planted("folder-name"));
        let file = format!("{folder}/{}.md", planted("file-name"));
        let call = Step::Tool {
            id: "toolu_1".to_owned(),
            name: "read".to_owned(),
            input: file.clone(),
            takes_ms: 3,
            ends: ToolEnd::Result {
                text: format!("{} and {}", planted("file"), planted("tool")),
            },
        };
        let prompt = Step::Prompt {
            text: format!("read {file}, {}", planted("prompt")),
            nobody: false,
        };
        // A release adds an object keyed by the paths of the files that the session edited.
        let mut line: Value =
            serde_json::from_str(&native("6f1c2a9e", START_MS, 2, call)).expect("a line is JSON");
        line["backups"] = serde_json::json!({ file.clone(): { "of": folder } });
        fs::write(
            recording.join("stream.jsonl"),
            format!("{}\n{line}\n", native("6f1c2a9e", START_MS, 1, prompt)),
        )
        .expect("the stream is written");
        let fixture = scratch.0.join("fixture");
        Scrubber::new(Rules::native(), Vec::new())
            .folder(&recording, &fixture)
            .expect("a planted value in a key that no rule names is replaced with the key");
        for name in ["recording.json", "stream.jsonl", SCRUBBED] {
            let text = fs::read_to_string(fixture.join(name)).expect("a file of the fixture");
            assert!(
                !planted::holds(&text),
                "{name} holds a planted value: {text}"
            );
        }
    }

    #[test]
    fn a_short_id_grows_where_its_count_does_not_fit() {
        let mut scrubber = Scrubber::new(Rules(vec![("id".to_owned(), Class::Id)]), Vec::new());
        let mut given = BTreeSet::new();
        for old in [
            "a", "b", "c", "d", "e", "f", "g", "h", "i", "j", "k", "l", "m", "n",
        ] {
            let scrubbed = scrubber
                .line(&format!(r#"{{"id":"{old}"}}"#), &mut Report::default())
                .expect("the line scrubs");
            assert!(
                given.insert(scrubbed.clone()),
                "the id {old} got an id that another has: {scrubbed}"
            );
        }
        assert!(
            given.contains(r#"{"id":"1a"}"#),
            "the sixth id, which one letter cannot hold, grows a digit: {given:?}"
        );
    }

    #[test]
    fn every_spelling_of_a_planted_value_is_found() {
        // The spellings of one planted value, as another encoder writes them: in hex, and in
        // base64 after none, one and two bytes, the last in the alphabet of addresses.
        assert_eq!(planted::value("prompt", 7), "hive-planted-prompt-0007");
        for spelt in [
            "hive-planted-prompt-0007",
            "said HIVE-PLANTED-PROMPT-0007 twice",
            "686976652D706C616E7465642D70726F6D70742D30303037",
            "686976652d706c616e7465642d70726f6d70742d30303037",
            "aGl2ZS1wbGFudGVkLXByb21wdC0wMDA3",
            "eGhpdmUtcGxhbnRlZC1wcm9tcHQtMDAwNw==",
            "eHloaXZlLXBsYW50ZWQtcHJvbXB0LTAwMDc",
        ] {
            assert!(planted::holds(spelt), "{spelt} holds a planted value");
        }
        for near in [
            "hive-plante-d",
            "hive_planted_prompt",
            "hive planted",
            "686976652D706C616E74",
            "aGl2ZS1wbGFu",
        ] {
            assert!(!planted::holds(near), "{near} holds no planted value");
        }
    }

    #[test]
    fn a_name_of_the_machine_fails_the_scrub_and_is_not_printed() {
        let own = "zorblax";
        let rules = Rules(vec![("kept".to_owned(), Class::Keep)]);
        // A key that a rule names stays, so a rule that names a name keeps it.
        let naming = Rules(vec![(format!("{own}.kept"), Class::Keep)]);
        // A kept text of no form of a word fails before a name is looked for in it.
        for (line, rules, word) in [
            (format!(r#"{{"kept":"{own}"}}"#), &rules, true),
            (
                format!(r#"{{"kept":"built-by-{}"}}"#, own.to_uppercase()),
                &rules,
                true,
            ),
            (format!(r#"{{"{own}":{{"kept":1}}}}"#), &naming, true),
            (format!(r#"{{"kept":"C:\\Users\\{own}"}}"#), &rules, false),
        ] {
            let mut scrubber = Scrubber::new(rules.clone(), vec![own.to_owned()]);
            let error = scrubber.line(&line, &mut Report::default()).expect_err(
                "a name of the machine under a kept key or in a named key fails the scrub",
            );
            if word {
                assert!(matches!(error, NotScrubbed::StillHolds(_, 1)), "{error:?}");
            } else {
                assert!(matches!(error, NotScrubbed::NotAWord(_, 1)), "{error:?}");
            }
            for written in [format!("{error}"), format!("{error:?}")] {
                assert!(
                    !written.to_lowercase().contains(own),
                    "the error prints what it found: {written}"
                );
            }
        }

        // Where a rule replaces it, it is gone, and so is a key that no rule names; inside a
        // longer word it is no name.
        let mut scrubber = Scrubber::new(rules.clone(), vec![own.to_owned()]);
        let scrubbed = scrubber
            .line(
                &format!(r#"{{"text":"{own} wrote this","kept":"{own}ish","{own}":1}}"#),
                &mut Report::default(),
            )
            .expect("a name that a rule replaces is gone");
        assert_eq!(
            scrubbed,
            r#"{"alder":"alder birch cedar","kept":"zorblaxish","birch":0}"#
        );

        // A name of fewer than three characters and a name that the kit invents are not looked
        // for: the kit's own words fill every fixture.
        let mut scrubber = Scrubber::new(
            Rules(vec![("path".to_owned(), Class::Path)]),
            vec!["ab".to_owned(), "Dev".to_owned(), " ".to_owned()],
        );
        assert_eq!(
            scrubber
                .line(r#"{"path":"/home/ab/x.rs"}"#, &mut Report::default())
                .expect("the invented home is no name of the machine"),
            r#"{"path":"/home/dev/alder.rs"}"#
        );
        // Nor is a name that a machine gives without a person: a user `node` of an image of
        // Node, and a host named as the project, which the names of its crates and of the fake
        // harness hold.
        let mut scrubber = Scrubber::new(
            Rules(vec![
                ("kept".to_owned(), Class::Keep),
                ("runs".to_owned(), Class::Keep),
            ]),
            vec!["node".to_owned(), "Hive".to_owned()],
        );
        assert_eq!(
            scrubber
                .line(
                    r#"{"kept":"hive-fake","runs":"node"}"#,
                    &mut Report::default()
                )
                .expect("a stock name of a machine is not looked for"),
            r#"{"kept":"hive-fake","runs":"node"}"#
        );

        // In a folder, the error names the file and the line, and nothing is written.
        let scratch = Scratch::new("own");
        let recording = scratch.0.join("recording");
        fs::create_dir_all(&recording).expect("a recording folder is made");
        fs::write(
            recording.join("recording.json"),
            r#"{"harness":"hive-fake"}"#,
        )
        .expect("the recording is described");
        fs::write(
            recording.join("stream.jsonl"),
            format!(
                "{}\n{}\n",
                native("6f1c2a9e", START_MS, 0, Step::Start { resumed_from: None }),
                native_of(own, "6f1c2a9e", START_MS, 1, Step::Stop)
            ),
        )
        .expect("the stream is written");
        let fixture = scratch.0.join("fixture");
        let error = Scrubber::new(Rules::native(), vec![own.to_owned()])
            .folder(&recording, &fixture)
            .expect_err("a version that holds a name of the machine fails the scrub");
        assert!(
            matches!(&error, NotScrubbed::StillHolds(file, 2) if file == "stream.jsonl"),
            "{error:?}"
        );
        assert!(!fixture.exists(), "a scrub that fails writes nothing");
    }

    #[test]
    fn the_scrub_of_a_folder_looks_for_the_names_of_its_machine() {
        // The names of the machine that runs the test, read as the scrub of a folder reads them.
        // A runner of CI has none of the person's, and there is nothing to look for.
        let names = check::own_names(Path::new(env!("CARGO_MANIFEST_DIR")))
            .expect("the names of the machine read");
        let Some(name) = names.into_iter().find(|name| is_word_of_a_harness(name)) else {
            return;
        };
        let scratch = Scratch::new("machine");
        let recording = scratch.0.join("recording");
        fs::create_dir_all(&recording).expect("a recording folder is made");
        fs::write(
            recording.join("recording.json"),
            r#"{"harness":"hive-fake"}"#,
        )
        .expect("the recording is described");
        // The version of the harness is kept, and holds the name.
        fs::write(
            recording.join("stream.jsonl"),
            format!(
                "{}\n",
                native_of(&name, "6f1c2a9e", START_MS, 0, Step::Stop)
            ),
        )
        .expect("the stream is written");
        let fixture = scratch.0.join("fixture");
        // No caller gives the scrubber a name: the scrub of a folder reads them itself. Nothing
        // of the result is printed, so that the output of the test holds no name of the machine.
        let refused = matches!(
            Scrubber::new(Rules::native(), Vec::new()).folder(&recording, &fixture),
            Err(NotScrubbed::StillHolds(..))
        );
        assert!(
            refused,
            "the scrub of a folder keeps a name of its machine that no caller gave it"
        );
        assert!(!fixture.exists(), "a scrub that fails writes nothing");
    }

    #[test]
    fn the_scrub_of_a_folder_looks_for_the_names_of_the_person_s_file() {
        // The scrub of a folder reads the person's file of names itself, on every machine: its
        // environment is the test's, with `CI` set, so that no name of the machine is asked for.
        let scratch = Scratch::new("names");
        let names = scratch.0.join("names.txt");
        fs::write(&names, "# the person's names\nzorblax\n").expect("the file of names is written");
        let recording = scratch.0.join("recording");
        fs::create_dir_all(&recording).expect("a recording folder is made");
        fs::write(
            recording.join("recording.json"),
            r#"{"harness":"hive-fake"}"#,
        )
        .expect("the recording is described");
        // The version of the harness is kept, and holds the name.
        fs::write(
            recording.join("stream.jsonl"),
            format!(
                "{}\n",
                native_of("zorblax", "6f1c2a9e", START_MS, 0, Step::Stop)
            ),
        )
        .expect("the stream is written");
        let fixture = scratch.0.join("fixture");
        let var = |name: &str| match name {
            "CI" => Some("true".to_owned()),
            check::OWN_NAMES_VAR => Some(names.display().to_string()),
            _ => None,
        };
        let error = Scrubber::new(Rules::native(), Vec::new())
            .folder_in(&recording, &fixture, var)
            .expect_err("a version that holds a name of the person's file fails the scrub");
        assert!(
            matches!(&error, NotScrubbed::StillHolds(file, 1) if file == "stream.jsonl"),
            "{error:?}"
        );
        assert!(!fixture.exists(), "a scrub that fails writes nothing");
    }

    #[test]
    fn a_folder_is_refused_where_its_fixture_could_go_wrong() {
        let scratch = Scratch::new("refused");
        let recording = scratch.0.join("recording");
        fs::create_dir_all(&recording).expect("a recording folder is made");
        fs::write(
            recording.join("recording.json"),
            r#"{"harness":"hive-fake"}"#,
        )
        .expect("the recording is described");
        let stream = native("6f1c2a9e", START_MS, 0, Step::Start { resumed_from: None });
        fs::write(recording.join("stream.jsonl"), format!("{stream}\n"))
            .expect("the stream is written");
        let fixture = scratch.0.join("fixture");
        let scrub = || Scrubber::new(Rules::native(), Vec::new()).folder(&recording, &fixture);

        // A fixture that is there is not written over.
        fs::create_dir_all(&fixture).expect("a fixture is there");
        fs::write(fixture.join("held.txt"), "held").expect("a file of it");
        assert!(
            matches!(scrub(), Err(NotScrubbed::Io(error)) if error.kind() == io::ErrorKind::AlreadyExists),
            "a fixture that is there is refused"
        );
        assert_eq!(
            fs::read_to_string(fixture.join("held.txt")).expect("the file stays"),
            "held"
        );
        fs::remove_dir_all(&fixture).expect("the fixture goes");

        // A recording that holds a file of no surface is refused.
        fs::write(
            recording.join("notes.txt"),
            "a file that no recorder writes",
        )
        .expect("a stray file");
        assert!(
            matches!(scrub(), Err(NotScrubbed::Io(error)) if error.kind() == io::ErrorKind::InvalidInput),
            "a recording with a stray file is refused"
        );
        assert!(!fixture.exists(), "a refused scrub writes nothing");
        fs::remove_file(recording.join("notes.txt")).expect("the stray file goes");

        // A line that is no JSON names its file and its line.
        fs::write(
            recording.join("stream.jsonl"),
            format!("{stream}\n{{no json\n"),
        )
        .expect("the stream is written");
        assert!(
            matches!(scrub(), Err(NotScrubbed::NotJson(file, 2)) if file == "stream.jsonl"),
            "a line that is no JSON is named"
        );
        assert!(!fixture.exists(), "a refused scrub writes nothing");

        // A planted value under a kept key names its file and its line.
        let planted = native_of(
            &planted::value("prompt", 1),
            "6f1c2a9e",
            START_MS,
            1,
            Step::Stop,
        );
        fs::write(
            recording.join("stream.jsonl"),
            format!("{stream}\n\n{planted}\n"),
        )
        .expect("the stream is written");
        assert!(
            matches!(scrub(), Err(NotScrubbed::StillHolds(file, 3)) if file == "stream.jsonl"),
            "a planted value is named by its line, after an empty line"
        );
        assert!(!fixture.exists(), "a refused scrub writes nothing");

        // A recording without its description is refused.
        fs::write(recording.join("stream.jsonl"), format!("{stream}\n"))
            .expect("the stream is written");
        fs::remove_file(recording.join("recording.json")).expect("the description goes");
        assert!(
            matches!(scrub(), Err(NotScrubbed::Io(error)) if error.kind() == io::ErrorKind::NotFound),
            "a recording without recording.json is refused"
        );
        assert!(!fixture.exists(), "a refused scrub writes nothing");
    }

    #[test]
    fn every_key_of_the_native_dialect_is_named_by_a_rule() {
        let text = |text: &str| text.to_owned();
        let ends = [
            ToolEnd::Result { text: text("r") },
            ToolEnd::Failure { text: text("f") },
            ToolEnd::Refused { text: text("d") },
        ];
        // An end that the dialect gains is an end that this list and the rules gain.
        for end in &ends {
            match end {
                ToolEnd::Result { .. } | ToolEnd::Failure { .. } | ToolEnd::Refused { .. } => {}
            }
        }
        let mut steps = vec![
            Step::Start {
                resumed_from: Some(text("s")),
            },
            Step::Prompt {
                text: text("p"),
                nobody: true,
            },
            Step::Spawn {
                session: text("s"),
                role: Some(text("r")),
            },
            Step::Request(Usage {
                input: 1,
                cache_read: 1,
                cache_write: 1,
                output: 1,
                takes_ms: 1,
                model: Some(text("m")),
            }),
        ];
        steps.extend(ends.into_iter().map(|ends| Step::Tool {
            id: text("i"),
            name: text("n"),
            input: text("x"),
            takes_ms: 1,
            ends,
        }));
        steps.extend([
            Step::Permission {
                id: text("i"),
                tool: text("t"),
                input: text("x"),
            },
            Step::Decided {
                id: text("i"),
                tool: text("t"),
                verdict: Decision::Allow,
            },
            Step::Question {
                id: text("i"),
                text: text("q"),
            },
            Step::Limit {
                window: text("w"),
                used_percent: 1,
                resets_at_ms: 1,
            },
            Step::Compact,
            Step::Status,
            Step::Await(Awaited::FollowUp),
            Step::Stop,
            Step::Orphan { new_session: true },
            Step::Hook {
                id: text("i"),
                point: text("p"),
                exit: Some(0),
            },
            Step::Over { id: text("i") },
            Step::State(State::Idle),
            Step::End { exit: 0 },
        ]);
        // A step that the dialect gains is a step that this list and the rules gain.
        for step in &steps {
            match step {
                Step::Start { .. }
                | Step::Prompt { .. }
                | Step::Spawn { .. }
                | Step::Request(_)
                | Step::Tool { .. }
                | Step::Permission { .. }
                | Step::Decided { .. }
                | Step::Question { .. }
                | Step::Limit { .. }
                | Step::Compact
                | Step::Status
                | Step::Await(_)
                | Step::Stop
                | Step::Orphan { .. }
                | Step::Hook { .. }
                | Step::Over { .. }
                | Step::State(_)
                | Step::End { .. } => {}
            }
        }
        let rules = Compiled::new(&Rules::native());
        let answers = [
            Reply::GoOn,
            Reply::Refused { why: text("w") },
            Reply::Rewritten { input: text("x") },
            Reply::Held { why: text("h") },
            Reply::Context {
                texts: vec![text("c"), text("d")],
            },
        ];
        // An answer that the dialect gains is an answer that this list and the rules gain.
        for answer in &answers {
            match answer {
                Reply::GoOn
                | Reply::Refused { .. }
                | Reply::Rewritten { .. }
                | Reply::Held { .. }
                | Reply::Context { .. } => {}
            }
        }
        for step in steps {
            let line = native_of("1.4.2", "s", 1, 1, step);
            let mut written = vec![line.clone()];
            for answer in &answers {
                written.push(format!(
                    r#"{{"point":"pre_tool","input":{line},"answer":{}}}"#,
                    serde_json::to_string(answer).expect("an answer writes")
                ));
            }
            for written in written {
                let value: Json = serde_json::from_str(&written).expect("a line is JSON");
                let unnamed: Vec<String> = leaves(&value, &rules)
                    .into_iter()
                    .filter(|(_, named, _)| named.is_none())
                    .map(|(path, _, _)| path)
                    .collect();
                assert!(
                    unnamed.is_empty(),
                    "no rule of the native dialect names {unnamed:?} in {written}"
                );
            }
        }
    }
}
