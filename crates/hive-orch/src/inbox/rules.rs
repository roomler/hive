//! Standing rules: the person's words, stated once in a file, that answer a kind of item without
//! them.
//!
//! A rule is made in the inbox file of the installation, `inbox.toml` in the home, which the
//! registry reads as the kind `inbox` and checks as it reads it
//! ([`hive_registry::kinds::inbox`]). A project's own file, which a session can write, may only
//! add `ask` rules, which narrow and never answer. A rule is taken back by taking it out of the
//! file: the next snapshot of the registry holds it no longer, and a rule that was to take a
//! recommendation later takes nothing, as [`decide`] reads the rules in force each time it is
//! asked. An item that a rule answered names the rule and the project that declares it in its
//! answer (`Decider::Rule`).
//!
//! Three forms:
//!
//! - [`Form::Yes`]: always yes to a permission of these classes, and where named these commands,
//!   in these projects. A yes reaches one request: the steer command carries a verdict and no
//!   scope, so it never becomes the harness's own lasting permission.
//! - [`Form::Recommended`]: take the recommendation of an item of these kinds after a wait. The
//!   item stays in the inbox with the rule's answer in force until the person overturns it or
//!   closes it.
//! - [`Form::Ask`]: always ask. It beats every other rule.
//!
//! What no rule answers, whatever its file says ([`Guard`]): a kind that a rule may not answer
//! (`NeedsYouKind::rule_may_answer`) and the kinds plan, gate and done; a permission whose tool
//! has no class, or whose call writes or names a file that grants, such as the settings of a
//! harness or a definition file of Hive; a call that the guard cannot read whole; a call that
//! publishes, merges or deletes, unless the rule names that consequence in words in `also`; an
//! item that no way reaches but attaching; an item the person put aside. An answer to a question
//! gives words and never a permission: what the session does with it still asks the harness and
//! the interceptor.
//!
//! # What the guard reads whole
//!
//! The guard answers for the person only what it reads whole, and asks the rest. It reads by an
//! allow-list, never by a list of what to refuse:
//!
//! - A command is read only from the tools whose input is a shell command, and only where each of
//!   its characters is a letter, a digit, whitespace, a quote, one of `-_./=:,+@`, or a separator
//!   (`;`, `&`, `|`, a line feed, or a carriage return before a line feed, as bash under Cygwin
//!   may drop a carriage return and join what stands around it). Every other character expands,
//!   substitutes, groups, redirects, globs, escapes or comments in bash, sh, PowerShell or cmd,
//!   and a character beyond ASCII may be read as one of them. The words `2>&1`, `1>&2` and `>&2`,
//!   which join two streams and name no file, are the one redirection it reads.
//! - A command is cut at every separator, inside quotes too, so a part holds at most what one
//!   command of a shell holds. Each run of whitespace is one space in the part as written.
//! - The reader of words reads each part into the words that its program receives, as each shell
//!   hands them over. As bash reads them, a quote holds whitespace and the other quote, and is
//!   taken off. As PowerShell reads them, a word but the first is also split at each comma
//!   outside quotes, a word that starts with a quoted run ends after it, a word that starts with
//!   a dash is split before its first dot, and `''` or `""` inside quotes is one quote. A word
//!   that the reader cannot settle makes the call unreadable: a quote that the part does not
//!   close, which a separator inside quotes leaves, and a word that holds a `"`, which a program
//!   on Windows reads again by its own rules. Every later check reads only these words, for code,
//!   for grants and for consequences alike, and none reads the command a second way.
//! - A part is read when, in each reading, its first word is a program and not an assignment,
//!   and that program neither runs code or another program that the words give (a shell, an
//!   interpreter, a wrapper, a control word, a launcher with its subcommand that runs a command),
//!   nor takes a flag that gives code or a program to run, nor names `..`, nor gives a shell or a
//!   wrapper as the value of a word with `=`. A program named by a path is read by the last name
//!   of the path, without the ending of a program of Windows and in lower case, so that
//!   `"C:/Program Files/Git/bin/bash.exe"` is `bash`.
//! - The reader of flags reads every flag, for code, for grants and for consequences alike: its
//!   name up to the first character that no name of a flag holds, such as `=`, `:` or `.`; after
//!   one dash, a group of short flags, each letter read as a flag and a value glued after any of
//!   them; and after two, a long flag, which a program that takes one cut short (git, the
//!   programs of GNU, npm) also reads by a beginning of its name, unless the word names whole
//!   another flag that the program knows, as `tar --checkpoint` names no `--checkpoint-action`.
//!   It reads the flags of a program in each piece of a word after a `,` too, which PowerShell
//!   may hand over as a word of its own, and a flag that gives code to any program in each piece
//!   between `=`, `,` and whitespace, as Go reads the flags in the value of `-ldflags`. So a
//!   message that names such a flag, as `-m "drop -exec"`, is asked. A short flag of git is read
//!   where git reads it: `-c` with a value before the subcommand or after `clone`, `-x` after
//!   `rebase`, `-u` after `clone` and `ls-remote`; behind a flag of git that the guard does not
//!   know, which may take the subcommand for its value, each wherever it stands. A dashed command
//!   of git, as `git-push`, is read as git and its subcommand, and the words after `--` of gh as
//!   the flags of `git clone`.
//! - A call of a forge, gh or glab, only reads where its verb only reads and no flag but `-h` or
//!   `--help`, each a whole word, stands anywhere before its verb; any other flag there makes it
//!   a post, which is asked, and so does a word that starts with `-h` or `--help` and holds
//!   whitespace, `=` or `,` (`"-h view"`, `-h,view`). gh and glab take the word after a flag that they do not know as a switch for that
//!   flag's value, so a flag before the verb may hide the noun or the verb (`gh release -t view
//!   create v1` creates a release), and the guard, which reads the words of a command cut at
//!   whitespace, `=` and `,` for its consequences, cannot know where such a value ends (`-t "view
//!   list"`). So `gh pr --repo o/r list` is asked, and `gh pr list --repo o/r` is not.
//! - A path is read when it holds no wildcard, no `..`, no name that ends in a dot or a space, no
//!   colon after the drive, no short name (`~` and a digit), no run of whitespace, and no
//!   character beyond ASCII. It lies under the folder of the pattern that matches it.
//! - A word names a file that grants wherever the name stands in it: after a `/`, an `@` or a
//!   `=`, as the value of a flag, or as the folder above such a file, from which a later word
//!   names the rest of the way.
//! - A pattern answers a part when it matches the part as written and in each reading, and asks
//!   about a part when it matches any of them. A `yes` without patterns answers only the classes
//!   read, browser and delegate.
//!
//! What the guard does not read is the data that a program it lets through reads: a build or a
//! test runs the code of the session, and a program that writes the files that an archive, a
//! patch or a checkout names may write any file. A pattern that names such a program allows that.
//! Nor does it read the settings of git and of the shell, the person's or a repository's: an alias
//! of git or of the shell, a function of the shell's profile, `help.autocorrect`, which runs the
//! command that a mistyped word is nearest to, and `--git-dir` or `-C` that names a repository
//! the session wrote, make a program run what its words do not name.
//! A `yes` with the pattern `*` allows any code: the guard reads the names of programs and not
//! the programs, so a session that copies a shell under another name, or writes a script and runs
//! it, runs what it likes under `*`.

pub use hive_registry::kinds::inbox::{
    Consequence, Form, Pattern, ProjectAt, Reach, Scope, Spelled, SpelledAt, StandingRule,
};

use hive_core::event::tool::ToolClass;
use hive_core::id::ProjectId;
use hive_core::name::RuleName;
use hive_core::needs::NeedsYouKind;
use hive_core::time::Timestamp;

/// The place of "Yes, once" among the options of a permission item, which a rule's yes chooses.
/// The inbox raises a permission with "Yes, once" first and "No" second.
pub const YES: u32 = 0;

/// What the rules are asked about one item, as the daemon reads it from the item, its request and
/// the ways to its asker.
#[derive(Clone, Copy, Debug)]
pub struct Case<'a> {
    /// Its kind.
    pub kind: &'a NeedsYouKind,
    /// When it was raised.
    pub raised_at: Timestamp,
    /// The place of its recommended option, or `None`.
    pub recommended: Option<u32>,
    /// The call it asks about, for a permission.
    pub call: Option<Call<'a>>,
    /// The project of its run and the projects above it, nearest first; empty for an item of no
    /// project.
    pub projects: &'a [ProjectId],
    /// Whether a way other than attaching reaches whoever asked.
    pub reached: bool,
    /// Whether the person put it aside, at the time of the question.
    pub aside: bool,
}

/// The call of a permission, as its request names it.
#[derive(Clone, Copy, Debug)]
pub struct Call<'a> {
    /// The tool, as the harness names it.
    pub tool: &'a str,
    /// Its class, or `None` where the adapter does not know the tool.
    pub class: Option<&'a ToolClass>,
    /// What it asks: the command, the path or the address, where the request gives it.
    pub asked: Option<&'a str>,
}

/// Why no rule answers an item.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Guard {
    /// No rule in force matches it.
    NoRule,
    /// Its kind is one that no rule answers.
    Kind,
    /// The tool has no class.
    NoClass,
    /// The call writes or names a file that grants.
    Grants,
    /// The guard cannot read the call whole.
    Unreadable,
    /// The call publishes, merges or deletes, and no rule that matches it says so in words.
    Consequence(Consequence),
    /// An `ask` rule matches it.
    Ask(RuleName),
    /// No way reaches its asker but attaching.
    NoWay,
    /// The person put it aside.
    Aside,
    /// It has no recommendation to take.
    NoRecommendation,
    /// A rule would answer it, and the session asks in another place than the person confirmed
    /// ([`super::confirm::place`]).
    Place,
}

/// What the rules say of one item.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Decision {
    /// A rule answers it now, with this option.
    Now {
        /// The rule.
        rule: RuleName,
        /// The project that declares it.
        project: Option<ProjectId>,
        /// The option.
        choice: u32,
    },
    /// A rule takes its recommendation at a time, if the person has not answered by then.
    At {
        /// The time.
        at: Timestamp,
        /// The rule.
        rule: RuleName,
        /// The project that declares it.
        project: Option<ProjectId>,
        /// The option.
        choice: u32,
    },
    /// The person answers it.
    Person(Guard),
}

/// What the rules in force say of one item at `now`.
pub fn decide(case: &Case<'_>, rules: &[StandingRule], now: Timestamp) -> Decision {
    let refused = |guard| Decision::Person(guard);
    if !case.kind.rule_may_answer()
        || matches!(
            case.kind,
            NeedsYouKind::Plan {} | NeedsYouKind::Gate { .. } | NeedsYouKind::Done {}
        )
    {
        return refused(Guard::Kind);
    }
    if case.aside {
        return refused(Guard::Aside);
    }
    if !case.reached {
        return refused(Guard::NoWay);
    }
    let holding: Vec<&StandingRule> = rules
        .iter()
        .filter(|rule| holds(rule, case.projects))
        .collect();
    match (case.kind, case.call) {
        (NeedsYouKind::Permission { .. }, Some(call)) => permission(&call, &holding),
        (NeedsYouKind::Permission { .. }, None) => refused(Guard::NoClass),
        (kind, _) => recommended(kind, case, &holding, now),
    }
}

/// Whether a rule holds for an item of these projects.
pub(super) fn holds(rule: &StandingRule, projects: &[ProjectId]) -> bool {
    match &rule.scope {
        Scope::Everywhere => true,
        Scope::Projects(named) => named.iter().any(|project| projects.contains(project)),
        Scope::Only(named) => projects.first().is_some_and(|own| named.contains(own)),
    }
}

/// What the rules say of a permission.
fn permission(call: &Call<'_>, rules: &[&StandingRule]) -> Decision {
    let Some(class) = call.class else {
        return Decision::Person(Guard::NoClass);
    };
    // After the reader, every check reads only the parts that it gives, and never the text that
    // the call asks: a second reading of that text would cut it where the reader does not.
    let Some(parts) = reading(call.tool, class, call.asked.unwrap_or_default()) else {
        return Decision::Person(Guard::Unreadable);
    };
    if grants(call.tool)
        || parts.iter().any(|part| grants(&part.written))
        || parts.iter().flat_map(Part::words).any(|word| grants(word))
        || grants_below(&parts)
        || parts
            .iter()
            .flat_map(|part| &part.readings)
            .any(|words| sets(words))
    {
        return Decision::Person(Guard::Grants);
    }
    let seen = consequences(call.tool, &parts);
    for rule in rules {
        if let Form::Ask {
            classes,
            patterns,
            consequences: asks_about,
        } = &rule.form
            && asks(classes, patterns, asks_about, class, &parts, &seen)
        {
            return Decision::Person(Guard::Ask(rule.name.clone()));
        }
    }
    let mut guard = Guard::NoRule;
    for rule in rules {
        let Form::Yes {
            classes,
            patterns,
            also,
        } = &rule.form
        else {
            continue;
        };
        if !classes.contains(class) || !every_part_matches(class, patterns, &parts) {
            continue;
        }
        match seen.iter().find(|consequence| !also.contains(consequence)) {
            Some(consequence) => guard = Guard::Consequence(*consequence),
            None => {
                return Decision::Now {
                    rule: rule.name.clone(),
                    project: rule.project,
                    choice: YES,
                };
            }
        }
    }
    Decision::Person(guard)
}

/// One part of what a call asks, as the guard reads it.
#[derive(Clone, PartialEq, Eq, Debug)]
struct Part {
    /// As it is written, each run of whitespace one space in a command.
    written: String,
    /// The words that its program receives, as each shell hands them over ([`readings`]). A path
    /// or an address is one word, as it is written.
    readings: Vec<Vec<String>>,
}

impl Part {
    /// A part of one word, as it is written: a path or an address.
    fn whole(text: String) -> Self {
        Self {
            readings: vec![vec![text.clone()]],
            written: text,
        }
    }

    /// Each reading, its words joined by a space, which a pattern matches.
    fn reads(&self) -> impl Iterator<Item = String> + '_ {
        self.readings.iter().map(|words| words.join(" "))
    }

    /// Every word of every reading.
    fn words(&self) -> impl Iterator<Item = &String> {
        self.readings.iter().flatten()
    }
}

/// The tools whose input is a shell command, by the harness's names. A tool of the class execute
/// that is not one of them, such as one whose input is code, is never read.
const SHELL_TOOLS: &[&str] = &["Bash", "PowerShell", "Monitor"];

/// What a call asks, read whole: the parts of a command, or the one part of a path or an address,
/// or `None` where the guard cannot read it whole.
fn reading(tool: &str, class: &ToolClass, asked: &str) -> Option<Vec<Part>> {
    match class {
        ToolClass::Execute if SHELL_TOOLS.contains(&tool) => parts(asked),
        ToolClass::Execute => None,
        ToolClass::Read | ToolClass::Write => {
            plain_path(asked).then(|| vec![Part::whole(asked.to_owned())])
        }
        _ => Some(vec![Part::whole(spaced(asked))]),
    }
}

/// Whether every part matches one of the patterns, as written and in each reading. A yes without
/// patterns matches every call of the classes read, browser and delegate, and no other.
fn every_part_matches(class: &ToolClass, patterns: &[Pattern], parts: &[Part]) -> bool {
    if patterns.is_empty() {
        return matches!(
            class,
            ToolClass::Read | ToolClass::Browser | ToolClass::Delegate
        );
    }
    !parts.is_empty()
        && parts.iter().all(|part| {
            patterns.iter().any(|pattern| {
                matches(pattern, &part.written) && part.reads().all(|read| matches(pattern, &read))
            })
        })
}

/// Whether a pattern matches the whole of a text, each run of whitespace in the pattern one
/// space.
fn matches(pattern: &Pattern, text: &str) -> bool {
    Pattern::new(&spaced(pattern.as_str())).is_some_and(|pattern| pattern.matches(text))
}

/// Whether an `ask` rule matches a call: of one of its classes, or of every class where it names
/// none, and with a part that one of its patterns matches as written or in a reading, or a
/// consequence it asks about, or any call where it names neither.
fn asks(
    classes: &[ToolClass],
    patterns: &[Pattern],
    asks_about: &[Consequence],
    class: &ToolClass,
    parts: &[Part],
    seen: &[Consequence],
) -> bool {
    let of_class = classes.is_empty() || classes.contains(class);
    let by_pattern = parts.iter().any(|part| {
        patterns.iter().any(|pattern| {
            matches(pattern, &part.written) || part.reads().any(|read| matches(pattern, &read))
        })
    });
    let by_consequence = seen
        .iter()
        .any(|consequence| asks_about.contains(consequence));
    of_class && ((patterns.is_empty() && asks_about.is_empty()) || by_pattern || by_consequence)
}

/// What the rules say of an item that is no permission: the earliest take of its recommendation.
fn recommended(
    kind: &NeedsYouKind,
    case: &Case<'_>,
    rules: &[&StandingRule],
    now: Timestamp,
) -> Decision {
    for rule in rules {
        if let Form::Ask {
            classes,
            patterns,
            consequences,
        } = &rule.form
            && classes.is_empty()
            && patterns.is_empty()
            && consequences.is_empty()
        {
            return Decision::Person(Guard::Ask(rule.name.clone()));
        }
    }
    let name = kind_name(kind);
    let takes = rules.iter().filter_map(|rule| match &rule.form {
        Form::Recommended { kinds, after } if kinds.iter().any(|kind| kind == name) => {
            Some((case.raised_at.checked_add(*after)?, *rule))
        }
        _ => None,
    });
    let Some((at, rule)) = takes.min_by_key(|(at, _)| *at) else {
        return Decision::Person(Guard::NoRule);
    };
    let Some(choice) = case.recommended else {
        return Decision::Person(Guard::NoRecommendation);
    };
    let (rule, project) = (rule.name.clone(), rule.project);
    if at <= now {
        Decision::Now {
            rule,
            project,
            choice,
        }
    } else {
        Decision::At {
            at,
            rule,
            project,
            choice,
        }
    }
}

/// The name of a kind as a `recommended` rule names it.
fn kind_name(kind: &NeedsYouKind) -> &'static str {
    match kind {
        NeedsYouKind::Permission { .. } => "permission",
        NeedsYouKind::Question {} => "question",
        NeedsYouKind::Plan {} => "plan",
        NeedsYouKind::Gate { .. } => "gate",
        NeedsYouKind::Done {} => "done",
        NeedsYouKind::Limit { .. } => "limit",
        NeedsYouKind::Budget { .. } => "budget",
        NeedsYouKind::Failure { .. } => "failure",
        NeedsYouKind::Review { .. } => "review",
        NeedsYouKind::Secret { .. } => "secret",
        NeedsYouKind::Firing { .. } => "firing",
        NeedsYouKind::Handle { .. } => "handle",
    }
}

/// Whether a character of a command is one that the guard reads: a letter, a digit, whitespace,
/// a quote, a separator, or one of `-_./=:,+@`.
fn plain(character: char) -> bool {
    character.is_ascii_alphanumeric() || " \t\n\r;&|'\"-_./=:,+@".contains(character)
}

/// The words that join one stream to another, which redirect to no file.
const JOINS: &[&str] = &["2>&1", "1>&2", ">&2"];

/// The characters at which a command is cut into its parts, inside quotes too.
const SEPARATORS: [char; 5] = [';', '&', '|', '\n', '\r'];

/// The parts of a command as the guard reads them, or `None` where it cannot read the command
/// whole. A carriage return that no line feed follows is not read: bash under Cygwin with
/// `igncr` drops it and joins what stands around it, as `r\rm` runs `rm`.
fn parts(command: &str) -> Option<Vec<Part>> {
    let command = without_joins(command);
    if !command.chars().all(plain) || lone_return(&command) {
        return None;
    }
    let mut parts = Vec::new();
    for piece in command.split(SEPARATORS) {
        let written = spaced(piece);
        if written.is_empty() {
            continue;
        }
        let readings = readings(piece)?;
        if !readings.iter().all(|words| readable(words)) {
            return None;
        }
        parts.push(Part { written, readings });
    }
    Some(parts)
}

/// Whether a text holds a carriage return that no line feed follows.
fn lone_return(text: &str) -> bool {
    text.match_indices('\r')
        .any(|(at, _)| !text[at + 1..].starts_with('\n'))
}

/// A run of a word: the characters that one quote holds, or that no quote holds.
#[derive(Clone, Debug)]
struct Run {
    /// Its characters, without the quotes.
    text: String,
    /// The quote that holds it, if one does.
    quote: Option<char>,
}

/// The words of a part, each as its runs, split at whitespace outside quotes, or `None` where a
/// quote is not closed within the part.
fn runs(part: &str) -> Option<Vec<Vec<Run>>> {
    let mut words = Vec::new();
    let mut word: Vec<Run> = Vec::new();
    let mut open: Option<char> = None;
    for character in part.chars() {
        match open {
            Some(quote) if character == quote => open = None,
            Some(_) => word.last_mut()?.text.push(character),
            None if matches!(character, '\'' | '"') => {
                open = Some(character);
                word.push(Run {
                    text: String::new(),
                    quote: open,
                });
            }
            None if character.is_ascii_whitespace() => {
                if !word.is_empty() {
                    words.push(std::mem::take(&mut word));
                }
            }
            None => match word.last_mut() {
                Some(run) if run.quote.is_none() => run.text.push(character),
                _ => word.push(Run {
                    text: character.to_string(),
                    quote: None,
                }),
            },
        }
    }
    if open.is_some() {
        return None;
    }
    if !word.is_empty() {
        words.push(word);
    }
    Some(words)
}

/// The reader of words: the words that the program of a part receives, as each shell hands them
/// over, first as bash reads them and then as PowerShell reads them (see
/// [`powershell_words`]), or `None` where the reader cannot settle a word. It cannot settle a
/// quote that the part does not close, which a separator inside quotes leaves, nor a word that
/// holds a `"`, which a program on Windows reads again by its own rules, as PowerShell 5.1 hands
/// it over unescaped. An empty word stays only where it is the first.
fn readings(part: &str) -> Option<Vec<Vec<String>>> {
    let words = runs(part)?;
    let bash: Vec<String> = words
        .iter()
        .map(|runs| runs.iter().map(|run| run.text.as_str()).collect())
        .collect();
    let powershell: Vec<String> = words
        .iter()
        .enumerate()
        .flat_map(|(at, runs)| powershell_words(runs, at == 0))
        .collect();
    let readings: Vec<Vec<String>> = [bash, powershell]
        .into_iter()
        .map(|words| {
            words
                .into_iter()
                .enumerate()
                .filter(|(at, word)| *at == 0 || !word.is_empty())
                .map(|(_, word)| word)
                .collect()
        })
        .collect();
    (!readings.iter().flatten().any(|word| word.contains('"'))).then_some(readings)
}

/// The words of one word as PowerShell hands them to a program: `''` inside single quotes and
/// `""` inside double quotes are one quote; a word that starts with a quoted run ends after it,
/// and what follows is a word of its own; a word but the first of its part is split at each comma
/// outside quotes, as PowerShell reads `a,b` as two; and a word that starts with a dash outside
/// quotes is split before its first dot, as PowerShell hands `-x./e` over as `-x` and `./e`.
fn powershell_words(runs: &[Run], first: bool) -> Vec<String> {
    let mut joined: Vec<Run> = Vec::new();
    for run in runs {
        match joined.last_mut() {
            Some(last) if run.quote.is_some() && last.quote == run.quote => {
                last.text.extend(run.quote);
                last.text.push_str(&run.text);
            }
            _ => joined.push(run.clone()),
        }
    }
    let mut words: Vec<Vec<(char, bool)>> = Vec::new();
    let mut word = Vec::new();
    for run in &joined {
        let quoted = run.quote.is_some();
        let starts = word.is_empty() && quoted;
        word.extend(run.text.chars().map(|character| (character, quoted)));
        if starts {
            words.push(std::mem::take(&mut word));
        }
    }
    words.push(word);
    let mut out = Vec::new();
    for (at, word) in words.iter().enumerate() {
        let pieces: Vec<&[(char, bool)]> = if first && at == 0 {
            vec![word.as_slice()]
        } else {
            word.split(|&(character, quoted)| character == ',' && !quoted)
                .collect()
        };
        for piece in pieces {
            let cut = match piece.first() {
                Some(('-', false)) => piece.iter().position(|&(character, _)| character == '.'),
                _ => None,
            }
            .unwrap_or(piece.len());
            let (before, after) = piece.split_at(cut);
            for half in [before, after] {
                if !half.is_empty() {
                    out.push(half.iter().map(|&(character, _)| character).collect());
                }
            }
        }
    }
    out
}

/// A command with each word of [`JOINS`] made a space.
fn without_joins(command: &str) -> String {
    let mut out = String::with_capacity(command.len());
    let mut word = String::new();
    for character in command.chars().chain([' ']) {
        if character.is_ascii_whitespace() {
            out.push_str(if JOINS.contains(&word.as_str()) {
                " "
            } else {
                &word
            });
            out.push(character);
            word.clear();
        } else {
            word.push(character);
        }
    }
    out.pop();
    out
}

/// A text with each run of whitespace one space, and none at either end.
fn spaced(text: &str) -> String {
    text.split_ascii_whitespace().collect::<Vec<_>>().join(" ")
}

/// A word with its quotes taken off.
fn unquoted(word: &str) -> String {
    word.chars()
        .filter(|character| !matches!(character, '\'' | '"'))
        .collect()
}

/// Whether the words of a part, in one reading, run only what they say: see the module's "What
/// the guard reads whole".
fn readable(words: &[String]) -> bool {
    let Some(first) = words.first() else {
        return false;
    };
    if first.contains(['=', ',']) {
        return false;
    }
    if programs(first)[0].is_empty() || programs(first).iter().any(|one| runs_another(one)) {
        return false;
    }
    let words = &undashed(words);
    let Some((first, rest)) = words.split_first() else {
        return false;
    };
    let read_as = programs(first);
    let is = |name: &str| read_as.iter().any(|program| program == name);
    let has = |name: &str| rest.iter().any(|word| word == name);
    let launches = LAUNCHERS
        .iter()
        .filter(|(launcher, _)| is(launcher))
        .any(|(_, runs)| {
            rest.iter()
                .any(|word| runs.contains(&word.to_ascii_lowercase().as_str()))
        });
    // `go run` of a module at a version fetches its code and runs it.
    let fetches = is("go") && has("run") && rest.iter().any(|word| word.contains('@'));
    // gh hands the words after `--` to `git clone`, which reads them as its own flags.
    let passed: Vec<String> = match rest.iter().position(|word| word == "--") {
        Some(at) if is("gh") => ["git", "clone"]
            .into_iter()
            .map(str::to_owned)
            .chain(rest[at + 1..].iter().cloned())
            .collect(),
        _ => Vec::new(),
    };
    !launches
        && !fetches
        && (2..passed.len()).all(|at| !gives_code("git", at, &passed))
        && words.iter().enumerate().all(|(at, word)| {
            !word.starts_with('@')
                && !defines(word)
                && !word.to_ascii_lowercase().contains("ext::")
                && !read_as.iter().any(|program| gives_code(program, at, words))
                && !word
                    .split(|character: char| {
                        matches!(character, '/' | '=' | ',' | ':')
                            || character.is_ascii_whitespace()
                    })
                    .any(|name| name == "..")
                && word
                    .split('=')
                    .skip(1)
                    .flat_map(|value| value.split(','))
                    .all(|value| !programs(value).iter().any(|program| runs_another(program)))
        })
}

/// The words of a part with a dashed command of git, as `git-push`, read as git and its
/// subcommand, `git push`, as git runs it.
fn undashed(words: &[String]) -> Vec<String> {
    let Some((first, rest)) = words.split_first() else {
        return Vec::new();
    };
    match program(first).strip_prefix("git-") {
        Some(subcommand) if !subcommand.is_empty() => ["git", subcommand]
            .into_iter()
            .map(str::to_owned)
            .chain(rest.iter().cloned())
            .collect(),
        _ => words.to_vec(),
    }
}

/// Where the subcommand of git stands in the words of a part whose first word is git: the first
/// word after the program that is no flag of git itself nor the value of one, or the length of
/// the words where none stands. None where a flag before it is one that the guard does not know,
/// as it may take the next word for its value: the subcommand is then unknown.
fn git_subcommand(words: &[String]) -> Option<usize> {
    let mut at = 1;
    while let Some(word) = words.get(at) {
        if !word.starts_with('-') {
            return Some(at);
        }
        let valued = matches!(
            word.as_str(),
            "-c" | "-C"
                | "--git-dir"
                | "--work-tree"
                | "--namespace"
                | "--super-prefix"
                | "--config-env"
                | "--attr-source"
        );
        // A flag that takes no value, or one with its value glued to it.
        let whole = listed(GIT_PLAIN_FLAGS, word)
            || (word.starts_with("--") && word.contains('='))
            || ((word.starts_with("-c") || word.starts_with("-C")) && word.len() > 2);
        if !valued && !whole {
            return None;
        }
        at += if valued { 2 } else { 1 };
    }
    Some(words.len())
}

/// The flags of git itself that take no value.
const GIT_PLAIN_FLAGS: &str = "\
    -p -P --paginate --no-pager --bare --no-replace-objects --no-lazy-fetch --no-optional-locks \
    --no-advice --literal-pathspecs --glob-pathspecs --noglob-pathspecs --icase-pathspecs \
    --exec-path --html-path --man-path --info-path --version -v --help -h";

/// The drives of PowerShell through which a word defines what a later word runs: an alias, a
/// function, a variable such as `PATH`, in lower case.
const DEFINING_DRIVES: &[&str] = &["alias:", "function:", "variable:", "env:", "environment:"];

/// Whether a word names a drive of [`DEFINING_DRIVES`].
fn defines(word: &str) -> bool {
    let lower = word.to_ascii_lowercase();
    DEFINING_DRIVES.iter().any(|drive| lower.contains(drive))
}

/// The programs that a word may name: as bash and PowerShell read it, its last name (see
/// [`program`]), and as cmd reads it, the word up to the first `/`, `\`, `+`, `.` or `:`, so
/// that `del/q x` and `cmd.exe/c x` are read as cmd runs them.
fn programs(word: &str) -> [String; 2] {
    let lower = word.to_ascii_lowercase();
    let cmd = lower
        .split(['/', '\\', '+', '.', ':'])
        .next()
        .unwrap_or_default()
        .to_owned();
    [program(word), cmd]
}

/// The program that a word names: its last name, without the ending of a program of Windows and
/// without dots or spaces at its end, in lower case. A path that a quote holds whole is read so
/// too, as `C:/Program Files/Git/bin/bash.exe` names `bash`.
fn program(word: &str) -> String {
    let lower = word.to_ascii_lowercase();
    let last = lower.rsplit(['/', '\\', ':']).next().unwrap_or_default();
    let mut name = last.trim_end_matches(['.', ' ']);
    for ending in [".exe", ".com", ".cmd", ".bat", ".ps1"] {
        if let Some(stripped) = name.strip_suffix(ending) {
            name = stripped.trim_end_matches(['.', ' ']);
            break;
        }
    }
    name.to_owned()
}

/// Whether a list of words separated by whitespace holds `name`.
fn listed(list: &str, name: &str) -> bool {
    list.split_ascii_whitespace().any(|one| one == name)
}

/// Whether a program runs code or another program that its words give, or changes how the words
/// after it run, also with a version after its name, as `php8.2` or `guile-3.0`. A program of no
/// name, such as `.` of bash and PowerShell, which runs a file in the shell, is refused before it
/// is asked.
fn runs_another(program: &str) -> bool {
    let unversioned = program.trim_end_matches(|character: char| {
        character.is_ascii_digit() || matches!(character, '.' | '-')
    });
    listed(RUNNERS, program)
        || (unversioned.len() < program.len() && listed(RUNNERS, unversioned))
        || RUNNER_FAMILIES.split_ascii_whitespace().any(|family| {
            program
                .strip_prefix(family)
                .is_some_and(|after| !after.starts_with('_'))
        })
}

/// The programs that run code or another program that their words give: the shells, the
/// interpreters, the wrappers, the control words, the words that change how later words run, and
/// the programs that start another later or elsewhere. In lower case.
const RUNNERS: &str = "\
    sh ash dash ksh mksh yash csh tcsh fish rc nu xonsh elvish busybox toybox cmd command wsl \
    rbash rksh trace-command trcm pcalua \
    wslhost git-bash mintty conhost wt powershell_ise - noglob nocorrect py ipython deno bun \
    bunx npx uvx pnpx tsx ts-node irb php expect r rscript julia osascript jshell dc m4 \
    java groovy scala kotlin swift guile sbcl clisp racket elixir iex erl escript ghci runghc \
    runhaskell ocaml awk gawk mawk nawk sed gsed vi vim nvim view ex ed emacs man gdb lldb \
    sqlite3 mysql psql mongo mongosh cscript wscript mshta rundll32 regsvr32 msiexec \
    installutil forfiles wmic invoke-expression invoke-command icm invoke-item ii \
    invoke-wmimethod iwmi invoke-cimmethod add-type import-module ipmo foreach-object foreach \
    where-object where env sudo doas su runuser pkexec runas gsudo nohup nice ionice chrt \
    taskset numactl prlimit timeout time builtin exec xargs parallel watch entr watchexec \
    hyperfine stdbuf unbuffer setsid chroot unshare nsenter flock strace ltrace valgrind perf \
    script tmux screen ssh scp sftp rsync mosh docker podman nerdctl fakeroot faketime \
    firejail bwrap proot ccache sccache xcrun arch caffeinate sandbox-exec systemd-run capsh \
    sg newgrp setpriv chpst ld.so ssh-agent dbus-run-session dbus-launch xvfb-run socat nc \
    ncat netcat torsocks proxychains proxychains4 trickle cpulimit eatmydata catchsegv \
    run-parts start-stop-daemon daemonize dtach invoke-history ihy start-threadjob start \
    start-process saps start-job sajb call open xdg-open explorer cygstart schtasks at batch \
    crontab launchctl register-scheduledtask sc new-service fzf husky simple-git-hooks \
    overcommit if then else elif elseif fi case esac for select while until do done in \
    function filter coproc switch try catch finally trap goto source eval alias unalias set \
    setx export declare typeset local readonly unset shopt enable hash bind fc let read \
    mapfile readarray getopts compgen complete zmodload autoload emulate setopt path assoc \
    ftype doskey set-alias sal new-alias nal set-item si set-variable sv new-variable nv \
    import-alias ipal reg regedit regini update-typedata update-formatdata using new-psdrive ndr \
    mount";

/// The beginnings of the names of families of shells and interpreters, as `python3.12` or
/// `tclsh8.6`, but for a name that goes on with `_`, as `node_modules`.
const RUNNER_FAMILIES: &str = "\
    bash zsh pwsh powershell python pypy node perl ruby lua ld-linux tclsh wish";

/// The launchers, each with the subcommands that run a command that their words give.
const LAUNCHERS: &[(&str, &[&str])] = &[
    (
        "npm",
        &["exec", "x", "explore", "create", "init", "config", "set"],
    ),
    ("pnpm", &["exec", "dlx", "x", "create", "config", "set"]),
    ("yarn", &["exec", "dlx", "create", "node", "config", "set"]),
    ("uv", &["run", "tool"]),
    ("poetry", &["run", "shell"]),
    ("pipx", &["run"]),
    ("pdm", &["run"]),
    ("hatch", &["run", "shell"]),
    ("rye", &["run"]),
    ("conda", &["run"]),
    ("mamba", &["run"]),
    ("micromamba", &["run"]),
    ("bundle", &["exec"]),
    ("rustup", &["run", "link"]),
    ("mise", &["exec", "x", "trust"]),
    ("asdf", &["exec"]),
    ("direnv", &["exec", "allow"]),
    ("nix", &["run", "shell", "develop"]),
    ("kubectl", &["exec", "run", "debug"]),
    ("dotnet", &["exec"]),
    ("cargo", &["watch"]),
    ("pre-commit", &["install"]),
    ("lefthook", &["install", "add"]),
    ("corepack", &["enable", "install"]),
    ("bitsadmin", &["/setnotifycmdline"]),
    ("gh", &["alias", "extension", "ext", "config"]),
    (
        "systemctl",
        &[
            "link",
            "enable",
            "edit",
            "set-environment",
            "import-environment",
        ],
    ),
    (
        "git",
        &[
            "config",
            "foreach",
            "bisect",
            "filter-branch",
            "filter-repo",
            "difftool",
            "mergetool",
            "hook",
            "daemon",
            "instaweb",
            "credential",
            "credential-store",
            "credential-cache",
            "credential-manager",
            "credential-manager-core",
            "credential-osxkeychain",
            "credential-wincred",
            "credential-libsecret",
            "install",
            "send-email",
        ],
    ),
];

/// The flags that give code or a program to run, for any program, by their names.
const CODE_FLAGS: &str = "\
    --eval --exec --exec-path --execute -exec -execdir -ok -okdir --command --config \
    --config-env --call -toolexec --toolexec -vettool --vettool -extld --extld -extldflags \
    --extldflags --hostname-bin --upload-pack \
    --receive-pack --extcmd --open-files-in-pager --script-shell --node-options --shell --rcfile \
    --init-file --to-command --use-compress-program --compress-program --checkpoint-action \
    --rsh-command --info-script --new-volume-script --template --pager --pre --preview \
    --use-askpass --smtp-server --sendmail-cmd --to-cmd --cc-cmd --header-cmd --unzip-command \
    --diff-program --exec-batch --editor --browser --userconfig --globalconfig --kubeconfig \
    --install-extension -wrapper";

/// The flags of one program that give code or a program to run, beyond [`CODE_FLAGS`]: its short
/// flags, which it reads in a group after one dash, each with its value glued or not (`-qxcalc`);
/// the flags that it reads with a value glued to them (`-P./x.cmake`); and its long flags, which
/// a program of [`CUTS`] also takes cut short (`--exe` for `--exec`).
const PROGRAM_FLAGS: &[(&str, &str, &str, &str)] = &[
    (
        "git",
        "O",
        "",
        "--exec --upload-pack --receive-pack --open-files-in-pager --extcmd --config \
         --template --sendmail-cmd",
    ),
    ("tar", "IF", "", TAR_FLAGS),
    ("bsdtar", "IF", "", TAR_FLAGS),
    ("npm", "c", "", NPM_FLAGS),
    ("pnpm", "c", "", NPM_FLAGS),
    ("yarn", "c", "", ""),
    ("zip", "", "-TT", "--unzip-command"),
    ("wget", "e", "", "--execute --use-askpass"),
    ("curl", "K", "", ""),
    ("cmake", "", "-E -P -C", ""),
    ("make", "E", "", "--eval"),
    ("gmake", "E", "", "--eval"),
    ("sort", "", "", "--compress-program"),
    ("printf", "v", "", ""),
    ("fd", "xX", "", ""),
    ("fdfind", "xX", "", ""),
    ("split", "", "", "--filter"),
    ("sdiff", "", "", "--diff-program"),
    ("diff3", "", "", "--diff-program"),
];

/// The long flags of npm and pnpm that give code, a program or settings that name one.
const NPM_FLAGS: &str = "--script-shell --node-options --call --userconfig --globalconfig \
    --editor --browser --shell --git";

/// The long flags of tar that give a program to run.
const TAR_FLAGS: &str = "--to-command --use-compress-program --checkpoint-action --rsh-command \
    --info-script --new-volume-script";

/// Whether the word at `at` of a part is a flag that gives code or a program to run, in any form
/// that a shell or the program takes it: see the module's "What the guard reads whole". A flag of
/// [`CODE_FLAGS`] is read in each piece of the word between `=`, `,` and whitespace, as a program
/// such as Go splits the value of `-ldflags` at whitespace and reads the flags in it; and the
/// flags of the program itself in the word and in each piece after a `,`, which PowerShell hands
/// over as a word of its own.
fn gives_code(program: &str, at: usize, words: &[String]) -> bool {
    let word = words[at].as_str();
    let named = word
        .split(|character: char| matches!(character, '=' | ',') || character.is_ascii_whitespace())
        .filter(|piece| piece.starts_with('-'))
        .any(|piece| listed(CODE_FLAGS, flag_name(piece)));
    named
        || std::iter::once(word)
            .chain(word.split(',').skip(1))
            .any(|piece| program_gives_code(program, piece, at, words))
}

/// Whether a word at `at`, or a piece of one, gives code by a flag of `program` itself, beyond
/// [`CODE_FLAGS`]. Git reads its short flags where it reads them (see [`git_gives_code`]); for gh,
/// `-u` beside `clone` and `ls-remote` is asked as git's.
fn program_gives_code(program: &str, word: &str, at: usize, words: &[String]) -> bool {
    let group = short_group(word);
    let beside = |subcommands: &[&str]| words.iter().any(|one| subcommands.contains(&one.as_str()));
    let old_style_key = !word.starts_with('-')
        && !word.is_empty()
        && word.chars().all(|letter| letter.is_ascii_alphabetic())
        && word.contains(['I', 'F']);
    (program == "gh" && group.contains('u') && beside(&["clone", "ls-remote"]))
        || (program == "git" && git_gives_code(word, at, words))
        || (matches!(program, "tar" | "bsdtar") && old_style_key)
        || PROGRAM_FLAGS
            .iter()
            .filter(|(one, ..)| *one == program)
            .any(|(_, letters, glued, long)| {
                group.chars().any(|letter| letters.contains(letter))
                    || glued
                        .split_ascii_whitespace()
                        .any(|flag| word.starts_with(flag))
                    || long
                        .split_ascii_whitespace()
                        .any(|flag| long_flag(program, word, flag))
            })
}

/// Whether a word at `at` of a part of git, or a piece of one, gives code by a short flag of git,
/// read where git reads it: `-c` with a value before the subcommand, where it sets a setting for
/// the call, and after `clone`, where it sets one in the new repository; `-x` after `rebase`,
/// where it runs a command after each commit; and `-u` after `clone` and `ls-remote`, where it
/// names the program of the other side. So `git switch -c topic` and `git cherry-pick -x` are no
/// code. Where the subcommand is unknown, behind a flag of git that the guard does not know, each
/// of the three is read wherever it stands.
fn git_gives_code(word: &str, at: usize, words: &[String]) -> bool {
    let group = short_group(word);
    let setting = group.contains('c') && (group.ends_with('c') || word.contains('='));
    let uploads = |named: &[&str]| {
        group.contains('u')
            && named
                .iter()
                .any(|one| matches!(*one, "clone" | "ls-remote"))
    };
    let Some(subcommand) = git_subcommand(words) else {
        let all: Vec<&str> = words.iter().map(String::as_str).collect();
        return setting || group.contains('x') || uploads(&all);
    };
    let named = words.get(subcommand).map_or("", String::as_str);
    (setting && (at < subcommand || named == "clone"))
        || (group.contains('x') && named == "rebase")
        || uploads(&[named])
}

// The reader of flags, through which every check reads a flag: see the module's "What the guard
// reads whole".

/// The name of a flag with its dashes: the word up to the first character that no name of a flag
/// holds, such as `=` or `:`, or `.`, at which PowerShell cuts `-toolexec./x` into two words.
fn flag_name(word: &str) -> &str {
    let end = word
        .find(|character: char| {
            !(character.is_ascii_alphanumeric() || matches!(character, '-' | '_'))
        })
        .unwrap_or(word.len());
    &word[..end]
}

/// The short flags of a word that starts with one dash, as a group: its letters and digits up to
/// the first other character. Each is read as a flag, as a value glued to an earlier one may
/// start at any of them. Empty for any other word.
fn short_group(word: &str) -> &str {
    match word.strip_prefix('-') {
        Some(rest) if !rest.starts_with('-') => {
            let end = rest
                .find(|character: char| !character.is_ascii_alphanumeric())
                .unwrap_or(rest.len());
            &rest[..end]
        }
        _ => "",
    }
}

/// Whether a word names a flag whole after one dash or two, as the programs of Go, `find` and
/// PowerShell read a long name after one dash: `-delete`, `--w`, `-destroy=true`.
fn names_flag(word: &str, name: &str) -> bool {
    word.starts_with('-') && flag_name(word).trim_start_matches('-') == name
}

/// The programs that take a long flag cut short, as git and the programs of GNU take `--exe` for
/// `--exec`, each with its whole long names that begin another long flag that the guard reads for
/// it. A word that names one of those whole is never read as the other cut short: `tar
/// --checkpoint` is no `--checkpoint-action`, `npm --global` no `--globalconfig`, `npm --ca` no
/// `--call`, and `git --force` no `--force-with-lease`.
const CUTS: &[(&str, &str)] = &[
    ("git", "--force"),
    ("tar", "--checkpoint"),
    ("bsdtar", "--checkpoint"),
    ("npm", "--global --ca"),
    ("pnpm", "--global --ca"),
    ("zip", ""),
    ("wget", ""),
    ("make", ""),
    ("gmake", ""),
    ("sort", ""),
    ("split", ""),
    ("sdiff", ""),
    ("diff3", ""),
];

/// Whether a word gives the long flag `long` as `program` reads it: by its whole name, or by a
/// beginning of it where the program takes a long flag cut short and the word names no other of
/// its flags whole (see [`CUTS`]).
fn long_flag(program: &str, word: &str, long: &str) -> bool {
    let name = flag_name(word);
    name.starts_with("--")
        && (name == long
            || (name.len() > 2
                && long.starts_with(name)
                && CUTS
                    .iter()
                    .any(|(one, whole)| *one == program && !listed(whole, name))))
}

/// Whether a word gives a flag as `program` reads it: its letter in a group of short flags, or its
/// long name, also cut short where the program takes it so.
fn gives_flag(program: &str, word: &str, letter: char, long: &str) -> bool {
    short_group(word).contains(letter) || long_flag(program, word, long)
}

/// The values that a word may glue to its flags: what follows the name of a long flag, without
/// an `=`, and what follows the dash and each letter of a group of short flags, as `-t.claude`
/// gives `.claude` and `-oDocuments/x` gives `Documents/x`.
fn glued_values(word: &str) -> Vec<&str> {
    if word.starts_with("--") {
        let value = &word[flag_name(word).len()..];
        vec![value.strip_prefix('=').unwrap_or(value)]
    } else if word.starts_with('-') {
        (0..=short_group(word).len())
            .map(|at| &word[1 + at..])
            .collect()
    } else {
        Vec::new()
    }
}

/// The subcommands that write the settings of a program, which make a later call run code that
/// it does not name, each with the word or the flag that writes them: `go env -w
/// GOFLAGS=-toolexec=x`, `aws configure set` of a `credential_process`, and `kubectl config
/// set-credentials` of an `exec` plugin.
const SETTERS: &[(&str, &str, &str)] = &[
    ("go", "env", "-w"),
    ("go", "env", "-u"),
    ("aws", "configure", "set"),
    ("aws", "configure", "import"),
    ("kubectl", "config", "set-credentials"),
    ("kubectl", "config", "set"),
];

/// Whether the words of a part, in one reading, write the settings of a program by one of
/// [`SETTERS`]. Go reads a flag after one dash or two.
fn sets(words: &[String]) -> bool {
    let Some((first, rest)) = words.split_first() else {
        return false;
    };
    let read_as = programs(first);
    SETTERS.iter().any(|(program, subcommand, writes)| {
        read_as.iter().any(|one| one == program)
            && rest.iter().any(|word| word == subcommand)
            && rest.iter().any(|word| match writes.strip_prefix('-') {
                Some(flag) => names_flag(word, flag),
                None => word == writes,
            })
    })
}

/// The programs that delete, or that wipe a disk. A program that makes a file system, whose name
/// starts with `mk` and ends with `fs` as `mkfs`, is read apart.
const DELETERS: &str = "\
    rm rmdir del erase rd remove-item ri unlink shred rimraf trash srm wipe clc cli truncate \
    mkswap wipefs fdisk sfdisk parted sgdisk format-volume initialize-disk diskpart";

/// The programs that stop or restart the machine, or end every session of its user, which ends
/// the work of every session on it, and so is read as a delete: also as the words of systemctl,
/// as `systemctl kexec`.
const STOPPERS: &str = "\
    shutdown reboot poweroff halt stop-computer restart-computer kexec soft-reboot logoff \
    psshutdown";

/// The words of systemctl that stop the work of the sessions, as their targets, which systemctl
/// names with `.target` after them.
const SYSTEMCTL_STOPS: &str = "rescue emergency";

/// The first words of init and telinit that stop or restart the machine, or take it to one user.
const RUNLEVEL_STOPS: &str = "0 6 1 s";

/// The programs that list the items of a drive of PowerShell, which print the environment where
/// they list `env:`.
const LISTERS: &str = "get-childitem gci dir ls get-item gi";

/// The tools of the package managers that publish with the word `publish`, `upload` or `push`.
const PUBLISHERS: &str = "\
    npm pnpm yarn cargo twine gem dotnet nuget poetry docker podman helm uv flit hatch pdm";

/// The words of other programs that publish, merge or delete, or that print a secret, which
/// publishes it: `kubectl delete`, `svn commit`, `gcloud auth print-access-token`. A change of
/// what runs on a cluster or in a cloud (`kubectl apply`, `terraform apply`, `helm install`)
/// publishes, and a stop of the machine deletes.
const SUBCOMMANDS: &[(&str, &str, Consequence)] = &[
    ("kubectl", "delete", Consequence::Deletes),
    ("kubectl", "apply", Consequence::Publishes),
    ("kubectl", "patch", Consequence::Publishes),
    ("kubectl", "replace", Consequence::Publishes),
    ("kubectl", "scale", Consequence::Publishes),
    ("kubectl", "rollout", Consequence::Publishes),
    ("kubectl", "create", Consequence::Publishes),
    ("kubectl", "edit", Consequence::Publishes),
    ("kubectl", "label", Consequence::Publishes),
    ("kubectl", "annotate", Consequence::Publishes),
    ("terraform", "apply", Consequence::Publishes),
    ("terraform", "import", Consequence::Publishes),
    ("tofu", "apply", Consequence::Publishes),
    ("tofu", "import", Consequence::Publishes),
    ("helm", "install", Consequence::Publishes),
    ("helm", "upgrade", Consequence::Publishes),
    ("terraform", "destroy", Consequence::Deletes),
    ("terraform", "-destroy", Consequence::Deletes),
    ("tofu", "destroy", Consequence::Deletes),
    ("tofu", "-destroy", Consequence::Deletes),
    ("svn", "commit", Consequence::Publishes),
    ("svn", "ci", Consequence::Publishes),
    ("svn", "import", Consequence::Publishes),
    ("svn", "delete", Consequence::Deletes),
    ("svn", "remove", Consequence::Deletes),
    ("svn", "revert", Consequence::Deletes),
    ("hg", "push", Consequence::Publishes),
    ("hg", "merge", Consequence::Merges),
    ("hg", "strip", Consequence::Deletes),
    ("hg", "purge", Consequence::Deletes),
    ("hg", "revert", Consequence::Deletes),
    ("gcloud", "print-access-token", Consequence::Publishes),
    ("gcloud", "print-identity-token", Consequence::Publishes),
    ("az", "get-access-token", Consequence::Publishes),
    ("aws", "export-credentials", Consequence::Publishes),
    ("security", "find-generic-password", Consequence::Publishes),
    ("security", "find-internet-password", Consequence::Publishes),
    ("security", "dump-keychain", Consequence::Publishes),
    ("secret-tool", "lookup", Consequence::Publishes),
];

/// The consequences that Hive sees in a call: in the name of its tool, or in the words that the
/// reader of words gives for its parts, the same words that every other check reads, in each
/// reading and in lower case. Each word is also cut into its pieces at `=` and `,` and at
/// whitespace inside quotes, as a value that a program hands to a shell names a program too
/// (`make CC=rm`). The quotes that a word still holds are taken off, and the one word of a path,
/// an address or the input of another tool, which may name commands, is read as the commands it
/// names ([`commands_in`]). Each piece is read as a program, as bash and PowerShell read its last
/// name and as cmd reads its first, with the pieces after it, whose flags the reader of flags
/// reads.
fn consequences(tool: &str, parts: &[Part]) -> Vec<Consequence> {
    let mut seen = Vec::new();
    let shell = SHELL_TOOLS.contains(&tool);
    let tool = tool.to_lowercase();
    for (word, consequence) in [
        ("publish", Consequence::Publishes),
        ("push", Consequence::Publishes),
        ("release", Consequence::Publishes),
        ("merge", Consequence::Merges),
        ("delete", Consequence::Deletes),
        ("remove", Consequence::Deletes),
    ] {
        if tool.contains(word) {
            seen.push(consequence);
        }
    }

    for words in parts.iter().flat_map(|part| commands_in(shell, part)) {
        // The pieces as written, for the flags of curl, where `-F` posts a form and `-f` only
        // fails, and of gh and glab, where `-H` is no `-h`, and each in lower case for every
        // other reading. A piece is whole where it is the whole of its word as the shell hands it
        // over, as gh and glab read a `-h` before their verb only where it is a whole word.
        let written: Vec<String> = words.iter().map(|word| unquoted(word)).collect();
        let mut cased: Vec<&str> = Vec::new();
        let mut whole: Vec<bool> = Vec::new();
        for word in &written {
            let split: Vec<&str> = word
                .split(|character: char| {
                    matches!(character, '=' | ',') || character.is_ascii_whitespace()
                })
                .filter(|piece| !piece.is_empty())
                .collect();
            whole.resize(whole.len() + split.len(), split.len() == 1);
            cased.extend(split);
        }
        let lower: Vec<String> = cased.iter().map(|piece| piece.to_lowercase()).collect();
        let pieces: Vec<&str> = lower.iter().map(String::as_str).collect();
        for (at, piece) in pieces.iter().enumerate() {
            for program in programs(piece) {
                read_consequences(&program, &pieces[at + 1..], at == 0, &mut seen);
                if program == "curl" && curl_posts(&cased[at + 1..]) {
                    seen.push(Consequence::Publishes);
                }
                if matches!(program.as_str(), "gh" | "glab") {
                    let after = at + 1;
                    forge_consequences(
                        &program,
                        &pieces[after..],
                        &cased[after..],
                        &whole[after..],
                        &mut seen,
                    );
                }
            }
        }
    }
    seen.sort_unstable();
    seen.dedup();
    seen
}

/// The commands that a part may hold, each as its words in one reading. A part of a shell tool
/// is one command, in the readings of the reader of words. The one word of a path, an address or
/// the input of another tool may name commands: it is cut at `;`, `&` and `|` (its line breaks
/// are spaces by then), and each piece is read by the reader of words, as bash and as PowerShell
/// hand it over, or, where that reader cannot settle a word, as a quote left open by prose, in two
/// readings: its words between whitespace with their quotes taken off, and its words cut at
/// whitespace and at each quote, as `"main"-f` gives `-f` to PowerShell. Each piece is also read
/// in one more reading, its words cut at whitespace, at each quote and at each character that the
/// guard does not read in a command ([`plain`]), as prose names a command in backticks, brackets,
/// `$( )` or typographic quotes (``Run `git push --force` now``), and a shell runs what
/// backticks, `$( )` and `( )` hold. A reading only adds consequences.
fn commands_in(shell: bool, part: &Part) -> Vec<Vec<String>> {
    fn cut(command: &str, at: fn(char) -> bool) -> Vec<String> {
        command
            .split(|character: char| {
                character.is_ascii_whitespace() || matches!(character, '\'' | '"') || at(character)
            })
            .filter(|word| !word.is_empty())
            .map(str::to_owned)
            .collect()
    }
    if shell {
        return part.readings.clone();
    }
    part.written
        .split(SEPARATORS)
        .flat_map(|command| {
            let mut read = readings(&without_joins(command)).unwrap_or_else(|| {
                vec![
                    command.split_ascii_whitespace().map(unquoted).collect(),
                    cut(command, |_| false),
                ]
            });
            read.push(cut(command, |character| !plain(character)));
            read
        })
        .collect()
}

/// The consequences of one program with the pieces after it, `first` where it is the program of
/// its part. A subcommand is a word; a flag is read by the reader of flags.
fn read_consequences(program: &str, rest: &[&str], first: bool, seen: &mut Vec<Consequence>) {
    let has = |word: &str| rest.contains(&word);
    let names = |name: &str| rest.iter().any(|one| names_flag(one, name));
    if listed(DELETERS, program)
        || program.starts_with("remove-")
        || program.starts_with("clear-")
        || (program == "find" && names("delete"))
        || (program == "dd" && has("of"))
        || (program.starts_with("mk") && program.ends_with("fs"))
        || (program == "format" && first)
    {
        seen.push(Consequence::Deletes);
    }
    for (named, word, consequence) in SUBCOMMANDS {
        let given = match word.strip_prefix('-') {
            Some(flag) => names(flag),
            None => has(word),
        };
        // `terraform apply -destroy` destroys and publishes nothing.
        let destroys = *word == "apply" && names("destroy");
        if *named == program && given && !destroys {
            seen.push(*consequence);
        }
    }
    if program == "printenv"
        || program == "environ"
        || (first
            && matches!(program, "env" | "set")
            && rest.iter().all(|one| one.starts_with('-')))
        || (listed(LISTERS, program) && rest.iter().any(|one| one.starts_with("env:")))
        || (matches!(program, "jq" | "gojq" | "jaq") && rest.iter().any(|one| jq_reads_env(one)))
        || (program == "ps"
            && rest.first().is_some_and(|one| {
                one.contains('e') && one.chars().all(|letter| letter.is_ascii_alphabetic())
            }))
    {
        seen.push(Consequence::Publishes);
    }
    if listed(STOPPERS, program)
        || (program == "systemctl"
            && rest
                .iter()
                .any(|one| listed(SYSTEMCTL_STOPS, one.split('.').next().unwrap_or_default())))
        || (matches!(program, "init" | "telinit")
            && rest.first().is_some_and(|one| listed(RUNLEVEL_STOPS, one)))
        || (program == "robocopy"
            && ["/mir", "/purge", "/mov", "/move"]
                .iter()
                .any(|one| has(one)))
    {
        seen.push(Consequence::Deletes);
    }
    if listed(WEB_CALLS, program) && powershell_posts(rest) {
        seen.push(Consequence::Publishes);
    }
    match program {
        "git" => git_consequences(rest, seen),
        _ if program.starts_with("git-") => {
            let words: Vec<&str> = std::iter::once(&program[4..])
                .chain(rest.iter().copied())
                .collect();
            git_consequences(&words, seen);
        }
        "gh" => {
            if has("auth")
                && (has("token")
                    || has("git-credential")
                    || rest
                        .iter()
                        .any(|one| gives_flag("gh", one, 't', "--show-token")))
            {
                seen.push(Consequence::Publishes);
            }
            if has("api") {
                match gh_method(rest) {
                    "get" | "head" => {}
                    "delete" => seen.push(Consequence::Deletes),
                    _ => seen.push(Consequence::Publishes),
                }
                if gh_method(rest) != "get" && rest.iter().any(|word| word.contains("merge")) {
                    seen.push(Consequence::Merges);
                }
            }
        }
        _ if listed(PUBLISHERS, program) => {
            // npm and pnpm take a subcommand cut short, as `npm pub` for `npm publish`.
            let cut = |whole: &str, least: usize| {
                matches!(program, "npm" | "pnpm")
                    && rest
                        .iter()
                        .any(|one| one.len() >= least && whole.starts_with(one))
            };
            if has("publish") || has("upload") || has("push") || cut("publish", 2) {
                seen.push(Consequence::Publishes);
            }
            if has("unpublish")
                || has("yank")
                || has("clean")
                || has("uninstall")
                || has("prune")
                || cut("unpublish", 3)
            {
                seen.push(Consequence::Deletes);
            }
        }
        _ => {}
    }
}

/// The nouns of the command lines of the forges, gh and glab, whose verbs post to the forge but
/// those of [`FORGE_READS`].
const FORGE_NOUNS: &str = "\
    pr mr issue release gist repo workflow secret variable label run cache project snippet ci \
    schedule";

/// The verbs of the forges that only read, or that change only the files of the session. A merge
/// is read as a merge alone, so that a rule that names merges answers it.
const FORGE_READS: &str = "\
    view list ls status diff checks checkout download watch verify trace lint get merge accept";

/// The consequences of gh or glab with the pieces after it, in lower case in `rest` and as written
/// in `written`: a call of one of [`FORGE_NOUNS`] publishes unless it only reads; a merge, which
/// glab also names `accept`, merges; and a merge that deletes its branch, a delete and `repo
/// sync`, which may reset a branch to another, delete. The noun is the first piece that names
/// one, and the verb the next piece after it that is no flag. A call only reads where its verb is
/// one of [`FORGE_READS`], or `clone` of a repository or a gist, and no flag but `-h` or
/// `--help`, as written, stands anywhere before its verb. `-h` and `--help` count only where they
/// are a whole word, which `whole` marks for each piece, as `"-h view"`, `-h,view` and
/// `--help=view` are one word each and no help to gh. gh and glab take the word after a flag
/// that they do not know as a switch for that flag's value, so a flag before the verb may hide
/// the noun or the verb, as `gh release -t view create v1` creates, and the pieces, cut at
/// whitespace, `=` and `,`, do not show where a value ends (`-t "view list"`, `-t view=list`).
/// So a call with such a flag before its verb is asked, also where gh reads the verb that the
/// guard sees, as in `gh pr --repo o/r list`, and `gh pr list --repo o/r` is not. `-H` is no
/// `-h`: it is `--head` of `gh pr create`.
fn forge_consequences(
    program: &str,
    rest: &[&str],
    written: &[&str],
    whole: &[bool],
    seen: &mut Vec<Consequence>,
) {
    let has = |word: &str| rest.contains(&word);
    if let Some(at) = rest.iter().position(|one| listed(FORGE_NOUNS, one)) {
        let noun = rest[at];
        let reads = |verb: &str| {
            listed(FORGE_READS, verb) || (verb == "clone" && matches!(noun, "repo" | "gist"))
        };
        let verb = (at + 1..rest.len()).find(|&index| !rest[index].starts_with('-'));
        let reads_only = verb.is_none_or(|verb| {
            written[..verb].iter().zip(whole).all(|(one, whole)| {
                !one.starts_with('-') || (*whole && matches!(*one, "-h" | "--help"))
            }) && reads(rest[verb])
        });
        if !reads_only {
            seen.push(Consequence::Publishes);
        }
    }
    if has("merge") || (program == "glab" && has("accept")) {
        seen.push(Consequence::Merges);
        if rest.iter().any(|one| {
            gives_flag(program, one, 'd', "--delete-branch")
                || long_flag(program, one, "--remove-source-branch")
        }) {
            seen.push(Consequence::Deletes);
        }
    }
    if has("delete") || (has("repo") && has("sync")) {
        seen.push(Consequence::Deletes);
    }
}

/// The commands of PowerShell that call an address of the web.
const WEB_CALLS: &str = "invoke-restmethod irm invoke-webrequest iwr";

/// Whether the pieces after a web call of PowerShell send data: a body, a file, a form, or a
/// method other than GET or HEAD, each by its whole name or a beginning of it that PowerShell may
/// take for it, down to the least that the guard reads (`-b` for `-Body`), or by `-CM`, the other
/// name of `-CustomMethod`. PowerShell reads a name in any case.
fn powershell_posts(rest: &[&str]) -> bool {
    let names = |one: &str, whole: &str, least: usize| {
        one.get(..least)
            .zip(whole.get(..least))
            .is_some_and(|(start, cut)| start.eq_ignore_ascii_case(cut))
    };
    rest.iter().enumerate().any(|(at, one)| {
        let next = rest.get(at + 1).copied().unwrap_or_default();
        let method = |value: &str| !value.is_empty() && !matches!(value, "get" | "head");
        [
            ("-Body", 2),
            ("-InFile", 4),
            ("-Form", 3),
            ("-CustomMethod", 3),
            ("-CM", 3),
        ]
        .iter()
        .any(|&(whole, least)| names(one, whole, least))
            || (names(one, "-Method", 3)
                && method(one.split_once(':').map_or(next, |(_, value)| value)))
    })
}

/// Whether a piece of a filter of jq reads the environment: names `env` or `$ENV`, in lower case.
fn jq_reads_env(piece: &str) -> bool {
    piece
        .split(|character: char| {
            !(character.is_ascii_alphanumeric() || matches!(character, '_' | '$'))
        })
        .any(|token| matches!(token, "env" | "$env"))
}

/// Whether the words after curl, as written, send data: `-d`, `-F` or `-T` in a group of short
/// flags, a long flag of data, a form, JSON or an upload, by a name that curl may take cut short
/// to its first four characters (`--da` for `--data`), or a method other than GET or HEAD after
/// `-X` or `--request`. The letters after `-X` in its group are its value.
fn curl_posts(rest: &[&str]) -> bool {
    let method = |value: &str| {
        !value.is_empty() && !matches!(value.to_ascii_lowercase().as_str(), "get" | "head")
    };
    rest.iter().enumerate().any(|(at, one)| {
        let next = rest.get(at + 1).copied().unwrap_or_default();
        let group = short_group(one);
        let (flags, request) = match group.find('X') {
            Some(x) => {
                let glued = &one[2 + x..];
                (
                    &group[..x],
                    method(if glued.is_empty() { next } else { glued }),
                )
            }
            None => (group, false),
        };
        request
            || flags.contains(['d', 'F', 'T'])
            || ["--data", "--form", "--json", "--upload-file"]
                .iter()
                .any(|whole| one.get(..4) == whole.get(..4))
            || (one.get(..5) == "--request".get(..5) && method(next))
    })
}

/// The consequences of git with the pieces after it. Its subcommands are words, and its flags are
/// read by the reader of flags, in a group (`-fu`, `-qd`, `-dr`) or cut short (`--del`, `--mir`,
/// `--force-w`, `--ha`, `--disc`).
fn git_consequences(rest: &[&str], seen: &mut Vec<Consequence>) {
    let has = |word: &str| rest.contains(&word);
    let gives =
        |letter: char, long: &str| rest.iter().any(|one| gives_flag("git", one, letter, long));
    let long = |long: &str| rest.iter().any(|one| long_flag("git", one, long));
    let forced = gives('f', "--force");
    let deletes = gives('d', "--delete");
    if has("push") {
        seen.push(Consequence::Publishes);
        if forced
            || deletes
            || long("--force-with-lease")
            || long("--mirror")
            || long("--prune")
            || rest
                .iter()
                .any(|word| word.starts_with(':') || word.starts_with('+'))
        {
            seen.push(Consequence::Deletes);
        }
    }
    if has("merge") || has("pull") {
        seen.push(Consequence::Merges);
    }
    if has("clean")
        || has("rm")
        || has("restore")
        || has("prune")
        || long("--prune")
        || ((has("branch") || has("tag") || has("update-ref")) && deletes)
        || (has("reset") && long("--hard"))
        || (has("checkout") && (has("--") || has(".") || has("./") || has(":/") || forced))
        || (has("switch") && (forced || long("--discard-changes")))
        || (has("stash") && (has("drop") || has("clear")))
        || (has("worktree") && has("remove"))
        || (has("reflog") && (has("expire") || has("delete")))
    {
        seen.push(Consequence::Deletes);
    }
}

/// The method of a call of `gh api`, in lower case: the value of `-X` or `--method`, glued to the
/// flag or not, or `post` where the call gives a field or an input and no method, as gh does.
fn gh_method<'a>(rest: &[&'a str]) -> &'a str {
    let mut fields = false;
    for (at, &word) in rest.iter().enumerate() {
        let next = rest.get(at + 1).copied().unwrap_or_default();
        if long_flag("gh", word, "--method") {
            return next;
        }
        if ["--field", "--raw-field", "--input"]
            .iter()
            .any(|long| long_flag("gh", word, long))
        {
            fields = true;
        }
        // A short flag that takes no value (`-i`, `-h`) may stand before another in its group,
        // and the first that takes one takes the rest of the group, or else the next word.
        let group = short_group(word).trim_start_matches(['i', 'h']);
        match group.chars().next() {
            Some('x') if group.len() > 1 => return &group[1..],
            Some('x') => return next,
            Some('f') => fields = true,
            _ => {}
        }
    }
    if fields { "post" } else { "get" }
}

/// Whether a path is one the guard reads: no wildcard or character beyond ASCII, no run of
/// whitespace, no `..`, no name that ends in a dot or a space, no colon after the drive, and no
/// short name.
fn plain_path(path: &str) -> bool {
    if path.chars().any(|character| {
        !character.is_ascii()
            || character.is_ascii_control()
            || matches!(character, '*' | '?' | '"' | '<' | '>' | '|')
    }) || path.contains("  ")
    {
        return false;
    }
    let path = path.replace('\\', "/");
    let below_drive = match path.as_bytes() {
        [drive, b':', ..] if drive.is_ascii_alphabetic() => &path[2..],
        _ => &path[..],
    };
    !below_drive.contains(':')
        && below_drive.split('/').all(|name| {
            name == "."
                || (name != ".."
                    && !name.ends_with(['.', ' '])
                    && !name
                        .as_bytes()
                        .windows(2)
                        .any(|pair| pair[0] == b'~' && pair[1].is_ascii_digit()))
        })
}

/// The files and folders that grant what a session may do, or that make a later call run code
/// that it does not name, as a path names them with `/`, in lower case: the settings, hooks,
/// credentials and definitions of the harnesses and of Hive, the servers of MCP, the folder and the
/// settings of git, the profiles of the shells, the keys of the registry of Windows, the folders
/// that start a program at logon, the folders of programs that a user may write, the settings of
/// tools that run a program they name later, and the credentials of other tools. A folder ends
/// with `/`.
const GRANTING: &str = "\
    /.claude/ /.claude.json /.codex/ /.gemini/ /.mcp.json /.hive/ /.git/ /.gitconfig \
    /.config/git/ /.git-credentials /.husky/ /.ssh/ /.netrc /.npmrc /.yarnrc /.bashrc \
    /.bash_profile /.bash_login /.bash_logout /.bash_aliases /.profile /.zshrc /.zshenv \
    /.zprofile /.zlogin /.zlogout /.config/fish/ profile.ps1 /windowspowershell/ \
    /documents/powershell/ /hkcu/ /hklm/ /hkey_ /startup/ /launchagents/ /.config/autostart/ \
    /.config/systemd/ /.config/environment.d/ /.pam_environment /.xprofile /.xinitrc \
    /.local/bin/ /.cargo/bin/ /usr/local/bin/ /windowsapps/ /.cargo/config /.cargo/credentials \
    /opt/homebrew/bin/ \
    /.vscode/ /.config/go/ /appdata/roaming/go/ /.config/gh/ /.aws/ \
    /.docker/config.json /.kube/ /.pypirc /.gnupg/ /.config/gcloud/ /.azure/";

/// The entries of [`GRANTING`] whose names hold a space, which a list split at whitespace cannot
/// hold: the folder of the settings and the logins of GitHub's command line on Windows.
const GRANTING_SPACED: [&str; 1] = ["/github cli/"];

/// Whether a text writes or names a file that grants: each of its words, and each run of it
/// between two separators so that a name with a space is read whole, with quotes taken off, `\`
/// and `:` read as `/`, and the dots and spaces at the end of each name taken off as Windows takes
/// them off. A word is cut at `=`, `,`, `@` and `+` as well, and each value that the reader of
/// flags finds glued to a flag is read too, as `-t.claude` or `-o.mcp.json`. The guard reads a
/// whole text so, a tool's name, a path or an address, and each word of a command in each reading.
fn grants(text: &str) -> bool {
    let text = unquoted(&text.to_lowercase()).replace(['\\', ':'], "/");
    let cuts = ['=', ',', ';', '&', '|', '<', '>', '@', '+', '\n', '\r'];
    let words =
        text.split(|character: char| character.is_whitespace() || cuts.contains(&character));
    words
        .chain(text.split(cuts))
        .any(|word| names_grant(word) || glued_values(word).into_iter().any(names_grant))
}

/// Whether a word names a file that grants, or the folder above one, as `/home/x/.cargo` lies
/// above `.cargo/bin/`: from there a later word names the rest of the way, after a `cd`, a link or
/// a flag such as `--parents`. A word of one name is a folder above one only where its name starts
/// with a dot, as `.cargo`, so that the words `gh` and `documents` stay plain.
fn names_grant(word: &str) -> bool {
    let names: Vec<&str> = word
        .split('/')
        .map(|name| name.trim_end_matches(['.', ' ']))
        .filter(|name| !name.is_empty())
        .collect();
    let path = format!("/{}/", names.join("/"));
    let a_folder = word.contains('/') || names.first().is_some_and(|name| name.starts_with('.'));
    GRANTING
        .split_ascii_whitespace()
        .chain(GRANTING_SPACED)
        .any(|granting| path.contains(granting) || (a_folder && above(granting, &path)))
}

/// Whether a path, `/` around its names, ends at a folder above the file or folder `granting`:
/// `/home/x/.cargo/` above `/.cargo/bin/`, `/usr/` and `/usr/local/` above `/usr/local/bin/`.
fn above(granting: &str, path: &str) -> bool {
    granting.starts_with('/')
        && granting
            .match_indices('/')
            .skip(1)
            .any(|(at, _)| at + 1 < granting.len() && path.ends_with(&granting[..=at]))
}

/// The programs that change the folder of the shell, after which a word of a later part names a
/// path below that folder.
const CHANGERS: &str = "cd chdir pushd set-location sl push-location";

/// Whether a command goes to a folder above a file that grants, or names one below the folder it
/// went to, in each reading of the reader of words: `cd /home/x; cd .cargo` or
/// `cd /home/x/.config && cp x git/config`. A later word names a path by itself, after an `=`, or
/// as the value of a flag (`-oDocuments/PowerShell/x`).
fn grants_below(parts: &[Part]) -> bool {
    let most = parts.iter().map(|part| part.readings.len()).max();
    (0..most.unwrap_or_default()).any(|reading| {
        let mut folder = String::new();
        for words in parts.iter().filter_map(|part| part.readings.get(reading)) {
            let Some((first, rest)) = words.split_first() else {
                continue;
            };
            if programs(first)
                .iter()
                .any(|program| listed(CHANGERS, program))
            {
                let target: Vec<&str> = rest
                    .iter()
                    .map(String::as_str)
                    .filter(|word| !word.starts_with('-'))
                    .collect();
                let target = target.join(" ");
                let absolute =
                    target.starts_with(['/', '\\']) || target.as_bytes().get(1) == Some(&b':');
                folder = if absolute || folder.is_empty() {
                    target
                } else {
                    format!("{folder}/{target}")
                };
                if grants(&format!("{folder}/")) {
                    return true;
                }
            } else if !folder.is_empty()
                && words.iter().any(|word| {
                    std::iter::once(word.as_str())
                        .chain(word.split('=').skip(1))
                        .chain(glued_values(word))
                        .any(|path| grants(&format!("{folder}/{path}")))
                })
            {
                return true;
            }
        }
        false
    })
}

/// The rules in force that answered or will answer one of `items`, for the list of the rules: each
/// rule with the items whose decision names it.
pub fn answered_by<'a, T>(
    rules: &'a [StandingRule],
    items: impl IntoIterator<Item = (T, &'a Decision)>,
) -> Vec<(&'a RuleName, Vec<T>)> {
    let mut by_rule: Vec<(&RuleName, Vec<T>)> =
        rules.iter().map(|rule| (&rule.name, Vec::new())).collect();
    for (item, decision) in items {
        let named = match decision {
            Decision::Now { rule, project, .. } | Decision::At { rule, project, .. } => rules
                .iter()
                .position(|one| one.name == *rule && one.project == *project),
            Decision::Person(_) => None,
        };
        if let Some(at) = named {
            by_rule[at].1.push(item);
        }
    }
    by_rule
}

#[cfg(test)]
mod tests;
