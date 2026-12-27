//! The commands of a text that a shell reads. They are looked at where a command stands, so a text
//! that only holds the words of one is none.
//!
//! The text is read once, as far as the question needs it: into the simple commands that a shell
//! makes of it, each a list of words without their quotes, which `words.rs` judges. A command
//! stands at the beginning, after what ends the command before it (`;`, `&`, `|`, the end of a
//! line, a parenthesis), and within a substitution. A comment, the target of a redirection, the
//! elements of an array, a text in quotes and the body of a here-document are no command, but what
//! a substitution runs within the last three is one, and so is a body that a shell reads.
//!
//! What one text holds within another is read `NESTED_MOST` texts deep, each a bounded number of times,
//! so the time grows with the size of the text, and an input of which more than [`READ_MOST`] bytes count is not
//! read. The body of a here-document that no shell reads does not count (`bodies.rs`).
//! A command that an alias, a script or an encoding names is not found, nor one that a program runs which
//! is no shell.

use std::cell::RefCell;

use serde_json::Value;
use serde_json::value::RawValue;

use super::bodies::{
    Body, Budget, Kept, changes_the_reading, is_a_plain_end, is_a_plain_variable, is_plain,
    sets_the_reading,
};
pub use super::bodies::{READ_MOST, WHOLE_MOST};
use super::words::{
    Input, Variables, assigns, is_kept, judged, keeps_its_input, named, program_of, starts,
};
use crate::guard::halves::made_whole;

/// How deep a text within a text is read: a substitution, a command given to a shell, the body of
/// a here-document.
pub(super) const NESTED_MOST: u8 = 8;

/// A simple command, as a judge is told of it.
#[derive(Clone, Copy, Default, Debug)]
pub struct Simple<'a> {
    /// The program that it runs in the end. It is empty where files are read or written and no program is named:
    /// `$(<file)`, which a shell puts the text of the file in place of, and a group, `{ cat; } <file` and
    /// `{ date; } >file`.
    pub program: &'a str,
    /// The words that the program is given.
    pub words: &'a [&'a str],
    /// The word that names the program, as the text has it.
    pub word: &'a str,
    /// How that word is quoted, where PowerShell takes it for a value and runs nothing: `'set'`, and not `& 'set'`.
    pub value: Option<Quote>,
    pub around: Around<'a>,
}

/// The quotes of a string.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Quote {
    /// It stands as it is written, `'...'`.
    Literal,
    /// The variables in it give way to their values, `"..."`.
    Expands,
}

/// Where a command of PowerShell stands, which says whether what it gives is printed.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum Place {
    /// The text is none of PowerShell.
    #[default]
    Untold,
    /// It begins a statement or stands behind a pipe, and PowerShell prints what that gives.
    Statement,
    /// In a parenthesis or a `$( )` whose value is printed: one with which a statement begins, or one that is given
    /// to a command which prints it ([`Judge::prints`]).
    Printed,
    /// It is no command: behind a parenthesis it goes on with what is printed.
    Given,
    /// A variable takes what it gives.
    Kept,
    /// Something else takes what it gives: a condition, another command.
    Elsewhere,
}

/// What stands around the words of a simple command. What is given to a group, to a shell, to `eval`, to `done`
/// or to `fi`, or is written by one, is told of none of the commands within it.
#[derive(Clone, Copy, Default, Debug)]
pub struct Around<'a> {
    /// The files behind `<`, whatever the number before the sign.
    pub reads: &'a [&'a str],
    /// The texts behind `<<<`.
    pub given: &'a [&'a str],
    /// The files into which it writes what it prints: those behind `>` and `>>`, and not behind `2>`.
    pub writes: &'a [&'a str],
    /// The text that is not read yet, with the sign that ends the command: `| sort`, `; ls`. It is empty at the
    /// end of the text, and where the command is no text.
    pub behind: &'a str,
    /// Whether PowerShell keeps what it says in a variable: `$said = date`.
    pub kept: bool,
    /// Where it stands in a text of PowerShell.
    pub place: Place,
    /// How many texts hold the one in which it stands. A substitution counts as one: `$(date)`.
    pub depth: u8,
}

/// What is asked about the commands of a text. One yes ends the reading of it.
pub trait Judge {
    /// Whether `command` is what is asked about. A command may be told more than once, and a text that may be a
    /// command is told as one.
    fn command(&self, command: &Simple<'_>) -> bool;

    /// Whether what is asked about can stand among the words of `program` and in a text that it is
    /// given, where it runs none of them. It is empty where the words name none, as an assignment alone.
    fn is_open_to(&self, program: &str) -> bool;

    /// Whether what is asked about can stand in a text that `program`, given `words`, reads from its standard
    /// input, where it is no shell.
    fn is_open_to_the_input_of(&self, program: &str, _words: &[&str]) -> bool {
        self.is_open_to(program)
    }

    /// Whether `text`, a word or a text that is given to a program and is no command, is what is asked
    /// about.
    fn text(&self, text: &str) -> bool;

    /// Whether `program` prints the words that it is given, which says where a parenthesis among them stands
    /// ([`Place`]).
    fn prints(&self, _program: &str) -> bool {
        false
    }
}

/// The shells that take a command with `-c`, as the standard of POSIX says it.
const POSIX_SHELLS: [&str; 6] = ["sh", "bash", "zsh", "dash", "ksh", "fish"];

/// How a text is read: which signs quote and which one takes the meaning from the next.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Dialect {
    /// A shell of POSIX: `'` and `"` quote, and `\` takes the meaning from the next sign.
    Posix,
    /// PowerShell: `'` and `"` quote, and a grave accent takes the meaning from the next sign.
    PowerShell,
    /// The command line of Windows: `"` quotes, and `^` takes the meaning from the next sign.
    Cmd,
}

impl Dialect {
    /// How a tool of the class `execute` reads its input, by its name.
    pub fn of_the_tool(tool: &str) -> Self {
        if tool.eq_ignore_ascii_case("powershell") {
            Self::PowerShell
        } else {
            Self::Posix
        }
    }

    /// The dialect of the shell `program`, or `None` where it is no shell.
    pub(super) fn of_the_shell(program: &str) -> Option<Self> {
        match program {
            "pwsh" | "powershell" => Some(Self::PowerShell),
            "cmd" => Some(Self::Cmd),
            _ => POSIX_SHELLS.contains(&program).then_some(Self::Posix),
        }
    }

    /// The sign that takes the meaning from the next one.
    fn escape(self) -> char {
        match self {
            Self::Posix => '\\',
            Self::PowerShell => '`',
            Self::Cmd => '^',
        }
    }
}

/// The field of a call's input that describes the call to the person and is run by nobody.
pub(super) const DESCRIPTION: &str = "description";

/// What a look at the input of a call gave.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Looked {
    /// It holds a command that was asked about.
    Found,
    /// It holds none that the reader knows.
    Nothing,
    /// It was not read to its end: more than [`READ_MOST`] bytes of it count, or it is nested deeper than the
    /// reader of JSON goes, which no input is that a harness gives a tool.
    NotRead,
}

/// Whether the input of a call that runs what it is given holds a command that `judge` asks about: its
/// texts are read as `dialect` reads them, and a list of texts is the words of one command.
///
/// Each text is read as commands, whatever its field, but for `description`. [`Looked::Nothing`] says
/// that the reader found none and not that there is none. It passes over in silence what stands deeper than
/// `NESTED_MOST` texts, and a here-string of PowerShell that is given to a shell, which it takes with its
/// opening quote.
///
/// Of an input of more than [`READ_MOST`] bytes the bodies of here-documents that no shell reads do not count
/// (`bodies.rs`), and a command that is found before the bound is found. The command line of Windows and PowerShell
/// have no such bodies, so there the whole input counts.
pub fn in_input(input: &RawValue, dialect: Dialect, judge: &dyn Judge) -> Looked {
    let text = input.get();
    let budget = if text.len() <= READ_MOST {
        None
    } else {
        match Budget::of(text) {
            Some(budget) if dialect == Dialect::Posix => Some(budget),
            _ => return Looked::NotRead,
        }
    };
    let Some(value) = read(text) else {
        return Looked::NotRead;
    };
    let is_ended = in_value(&value, dialect, judge, budget.as_ref());
    // The budget ends the reading as a yes of the judge does.
    let is_used_up = budget.as_ref().is_some_and(Budget::is_used_up);
    if is_ended && !is_used_up {
        Looked::Found
    } else if budget.is_some_and(|budget| budget.is_over()) {
        Looked::NotRead
    } else {
        Looked::Nothing
    }
}

/// The input of a call as a value, or `None` where it has more than [`READ_MOST`] bytes or is nested too deep. It is
/// for what looks for no command, so each of its bytes counts.
pub(in crate::guard) fn parsed(input: &RawValue) -> Option<Value> {
    let text = input.get();
    (text.len() <= READ_MOST).then(|| read(text)).flatten()
}

/// `text`, which is JSON, as a value, or `None` where it is nested deeper than the reader of JSON goes.
fn read(text: &str) -> Option<Value> {
    serde_json::from_str(&made_whole(text)).ok()
}

/// Whether `input` holds a command that `judge` asks about, or more than `budget` lets the reader read. That is no
/// more than its bound where there is none.
pub(super) fn in_value(
    input: &Value,
    dialect: Dialect,
    judge: &dyn Judge,
    budget: Option<&Budget>,
) -> bool {
    match input {
        Value::String(text) => {
            let mut reader = Reader::new(text, dialect, 0, judge);
            reader.is_bound_by(budget);
            reader.commands(false)
        }
        Value::Array(values) => {
            let words: Option<Vec<&str>> = values.iter().map(Value::as_str).collect();
            match words {
                Some(words) => {
                    // The words of one command are read each as a whole, so they count whole.
                    if budget.is_some_and(|budget| !budget.takes(&words)) {
                        return true;
                    }
                    let words = Words::of(&words);
                    judged(words, dialect, 0, &Variables::default(), judge)
                }
                None => {
                    let mut values = values.iter();
                    values.any(|value| in_value(value, dialect, judge, budget))
                }
            }
        }
        Value::Object(fields) => fields
            .iter()
            .any(|(field, value)| field != DESCRIPTION && in_value(value, dialect, judge, budget)),
        Value::Null | Value::Bool(_) | Value::Number(_) => false,
    }
}

/// What the next word of a command is.
#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum Next {
    /// A word of the command.
    #[default]
    Word,
    /// The target of a redirection that takes nothing that the command prints, but its errors, or no file.
    Target,
    /// The file that takes what the command prints, `>`.
    Write,
    /// The same, or the number of an output that is open already, `>&`.
    Joined,
    /// The file that the command reads as its standard input, `<`.
    Read,
    /// A text that the command reads from its standard input, `<<<`.
    Given,
    /// The word that ends a here-document, whose sign ends at the byte `at`, and whose lines may begin with tabs
    /// where it says so.
    Document { at: usize, tabs: bool },
}

/// A here-document whose body begins after the end of the line.
struct Document {
    /// The byte behind its sign.
    at: usize,
    /// The line that ends it.
    end: String,
    /// Whether the tabs before the line that ends it are passed over.
    tabs: bool,
    /// Whether its end was quoted, so that nothing in it is substituted.
    literal: bool,
    /// What its command does with it.
    input: Input,
    /// Where it goes, where its command is known to give it to no shell ([`keeps_its_input`]).
    kept: Option<Kept>,
}

/// The words of a simple command, with what stands around them.
#[derive(Clone, Copy, Default)]
pub(super) struct Words<'w> {
    pub(super) words: &'w [&'w str],
    /// Of each of them the byte at which its first quotes begin, and which they are.
    pub(super) quotes: &'w [Option<(usize, Quote)>],
    /// Whether PowerShell runs what the first of them names, also where it is quoted: `& 'set'`.
    pub(super) called: bool,
    pub(super) around: Around<'w>,
}

impl<'w> Words<'w> {
    /// Words that no text gives, with nothing around them.
    pub(super) fn of(words: &'w [&'w str]) -> Self {
        Self {
            words,
            ..Self::default()
        }
    }
}

/// The words of PowerShell behind which a command can stand, whose value they take.
const RETURNS: [&str; 3] = ["exit", "return", "throw"];

/// A simple command as far as it is read.
#[derive(Default)]
struct Line {
    words: Vec<String>,
    /// The first quotes of each of them ([`Words::quotes`]).
    quotes: Vec<Option<(usize, Quote)>>,
    /// Whether an `&` of PowerShell stands before them.
    called: bool,
    /// The word that is read now.
    word: Option<String>,
    /// The first quotes of that word.
    quoted: Option<(usize, Quote)>,
    next: Next,
    /// The files read with `<`.
    reads: Vec<String>,
    /// The files written with `>`.
    writes: Vec<String>,
    /// The texts given with `<<<`.
    given: Vec<String>,
    /// Its here-documents.
    documents: Vec<Document>,
    /// Whether an output of it goes where another one does: `>&2`, `&>file`.
    is_joined: bool,
    /// Whether its words are known to be those of `Start-Process`, which no word after them changes.
    starts: bool,
}

impl Line {
    /// Whether this is a command of `Start-Process`, whose lists in parentheses are words. The words are
    /// looked at until one names the program and another stands behind it, so that a command of many lists
    /// is read once. The name alone settles nothing: with a `=` behind it, `$x/start` is a variable.
    fn starts(&mut self) -> bool {
        let now = self.starts || starts(&self.words);
        let named = |(_, before): (&String, &[String])| starts(before);
        self.starts = now && (self.starts || self.words.split_last().is_some_and(named));
        now
    }

    fn push(&mut self, c: char) {
        self.word.get_or_insert_default().push(c);
    }

    /// Begins a word, or goes on with it, for a part in these quotes, which may be empty.
    fn quote(&mut self, quote: Quote) {
        let at = self.word.get_or_insert_default().len();
        self.quoted.get_or_insert((at, quote));
    }

    /// Whether no word stands in it, but for a string with which it begins and that is read now, or the sign of a
    /// list, `@(`.
    fn begins(&self) -> bool {
        let is_a_string = matches!(self.quoted, Some((0, _)));
        let is_open = |word: &str| is_a_string || word == "@";
        self.words.is_empty() && self.word.as_deref().is_none_or(is_open)
    }

    /// Whether it begins with a string.
    fn is_a_string(&self) -> bool {
        let first = self.quotes.first().unwrap_or(&self.quoted);
        matches!(first, Some((0, _)))
    }

    /// Whether a variable takes what these words of PowerShell give. A string assigns nothing, whatever it holds:
    /// `"$name = $value"`.
    fn is_kept(&self) -> bool {
        !self.is_a_string() && is_kept(&self.first_words())
    }

    /// Whether an `&` of PowerShell behind these words calls what comes next, since a command is still to come there:
    /// behind `$name =`, `return` and the `in` of a `foreach`. Behind a command it ends that one, which goes on beside.
    fn calls(&self) -> bool {
        let mut words = self.words.iter().chain(&self.word);
        let Some(first) = words.next() else {
            return true;
        };
        let last = words.last();
        let is_returned =
            last.is_none() && RETURNS.iter().any(|word| first.eq_ignore_ascii_case(word));
        let last = last.unwrap_or(first);
        let is_open = last.ends_with('=') || last.eq_ignore_ascii_case("in");
        !self.is_a_string() && (is_returned || is_open && !names_a_command(first))
    }

    /// The first of its words, which say what it runs. They are asked for at each `$( )`, so they are few.
    fn first_words(&self) -> Vec<&str> {
        let words = self.words.iter().chain(&self.word);
        words.take(16).map(String::as_str).collect()
    }

    /// Marks in the word that a substitution stood there.
    fn substituted(&mut self) {
        self.word.get_or_insert_default().push_str("$()");
    }

    fn end_word(&mut self) {
        let Some(word) = self.word.take() else {
            return;
        };
        let quoted = self.quoted.take();
        match std::mem::take(&mut self.next) {
            Next::Word => {
                self.words.push(word);
                self.quotes.push(quoted);
            }
            Next::Target => {}
            Next::Joined => {
                self.is_joined = true;
                if !is_open_already(&word) {
                    self.writes.push(word);
                }
            }
            Next::Write => self.writes.push(word),
            Next::Read => self.reads.push(word),
            Next::Given => self.given.push(word),
            Next::Document { at, tabs } => self.documents.push(Document {
                at,
                end: word,
                tabs,
                literal: quoted.is_some(),
                input: Input::Other,
                kept: None,
            }),
        }
    }
}

/// A text as it is read, from its beginning to its end.
struct Reader<'a> {
    text: &'a str,
    /// The byte that is read next.
    at: usize,
    /// The byte up to which it is read: its end, or as far as the budget of a long call goes.
    limit: usize,
    budget: Option<&'a Budget>,
    /// Whether something stood in it that a shell can read in another way, so that a here-document from here on may
    /// be none to the shell.
    is_doubtful: bool,
    dialect: Dialect,
    /// How many texts hold this one.
    depth: u8,
    /// The here-documents whose bodies begin after the end of this line.
    documents: Vec<Document>,
    /// The variables that the text gave the name of Hive's program so far.
    variables: Variables,
    /// Where the next command stands, and where one does that begins a statement.
    here: Place,
    begins: Place,
    /// For each parenthesis and brace of PowerShell that is open: where a statement around it begins, and where
    /// what follows it stands.
    around: Vec<(Place, Place)>,
    judge: &'a dyn Judge,
}

impl<'a> Reader<'a> {
    fn new(text: &'a str, dialect: Dialect, depth: u8, judge: &'a dyn Judge) -> Self {
        let place = match dialect {
            Dialect::PowerShell => Place::Statement,
            Dialect::Posix | Dialect::Cmd => Place::Untold,
        };
        Self {
            text,
            at: 0,
            limit: text.len(),
            budget: None,
            is_doubtful: false,
            dialect,
            depth,
            documents: Vec::new(),
            variables: Variables::default(),
            here: place,
            begins: place,
            around: Vec::new(),
            judge,
        }
    }

    /// Has it read no further than `budget` lets it.
    fn is_bound_by(&mut self, budget: Option<&'a Budget>) {
        self.budget = budget;
        if let Some(budget) = budget {
            self.limit = budget.reach(self.text, 0);
            // A shell leaves the sign out, and joins what stands around it.
            self.is_doubtful = self.text.contains('\0');
        }
    }

    /// Whether the budget ends the reading here, before the end of the text. Nobody is asked about what is read by
    /// halves.
    fn is_used_up(&self) -> bool {
        let is_used_up = self.at >= self.limit && self.limit < self.text.len();
        if is_used_up && let Some(budget) = self.budget {
            budget.use_up();
        }
        is_used_up
    }

    fn rest(&self) -> &'a str {
        &self.text[self.at..self.limit]
    }

    fn peek(&self) -> Option<char> {
        self.rest().chars().next()
    }

    fn take(&mut self) -> Option<char> {
        let c = self.peek()?;
        self.at += c.len_utf8();
        Some(c)
    }

    /// Takes `sign` where it stands next, and says whether it did.
    fn taken(&mut self, sign: &str) -> bool {
        let there = self.rest().starts_with(sign);
        if there {
            self.at += sign.len();
        }
        there
    }

    /// Takes the text up to `end`, and `end` itself, or all that is left where it does not stand.
    fn up_to(&mut self, end: &str) -> &'a str {
        let rest = self.rest();
        let (text, taken) = rest
            .find(end)
            .map_or((rest, rest.len()), |at| (&rest[..at], at + end.len()));
        self.at += taken;
        text
    }

    /// Whether a command from here on answers an item, up to the end of the text or, where
    /// `within` a substitution, up to the parenthesis that closes it.
    fn commands(&mut self, within: bool) -> bool {
        let start = self.at;
        let mut line = Line::default();
        let mut open = 0_usize;
        // The parenthesis that began the arithmetic that is read, in which `<<` is a shift.
        let mut arithmetic = None;
        while let Some(c) = self.take() {
            let from = self.at - c.len_utf8();
            let found = match c {
                '\n' => self.ends(&mut line, from) || self.bodies(),
                ' ' | '\t' | '\r' => {
                    // A shell reads a carriage return as a letter of the word.
                    self.is_doubtful |= c == '\r';
                    line.end_word();
                    false
                }
                '#' if line.word.is_none() && self.dialect != Dialect::Cmd => {
                    let comment = self.rest();
                    self.at += comment.find('\n').unwrap_or(comment.len());
                    false
                }
                '&' if self.dialect == Dialect::Posix && self.peek() == Some('>') => {
                    line.is_joined = true;
                    line.end_word();
                    false
                }
                '&' if self.dialect == Dialect::PowerShell && !self.taken("&") => {
                    // Where a variable takes what is called, that is not told: it stands as any other does.
                    let called = line.calls();
                    let found = self.ends(&mut line, from);
                    line.called = called;
                    found
                }
                '|' if self.is_kept(&line) => {
                    let found = self.ends(&mut line, from);
                    self.here = Place::Kept;
                    found
                }
                ';' | '&' | '|' => self.ends(&mut line, from),
                '{' if self.dialect == Dialect::PowerShell => {
                    // A table takes what stands behind a name of it: `@{ name = $value }`.
                    let is_a_table = line.word.as_deref().is_some_and(|word| word.ends_with('@'));
                    let (within, behind) = self.within(&line);
                    let block = match within {
                        Place::Kept => Place::Kept,
                        _ if is_a_table => Place::Elsewhere,
                        _ => Place::Statement,
                    };
                    self.opens(&mut line, from, (block, behind))
                }
                '}' if self.dialect == Dialect::PowerShell => self.closes(&mut line, from),
                '(' if self.dialect == Dialect::Posix
                    && line.quoted.is_none()
                    && line
                        .word
                        .as_ref()
                        .is_some_and(|word| word.ends_with('=') && assigns(word)) =>
                {
                    self.is_doubtful = true;
                    self.array()
                }
                '(' if self.dialect == Dialect::PowerShell && line.starts() => self.list(&mut line),
                '(' => {
                    // It opens a function, arithmetic, a pattern or commands.
                    self.is_doubtful = true;
                    open += 1;
                    let first = within && self.at == start + 1;
                    if self.dialect == Dialect::Posix && (first || self.peek() == Some('(')) {
                        arithmetic.get_or_insert(open);
                    }
                    let places = self.within(&line);
                    self.opens(&mut line, from, places)
                }
                ')' => {
                    let found = self.closes(&mut line, from);
                    if open == 0 && within {
                        return found;
                    }
                    self.is_doubtful |= open == 0;
                    arithmetic = arithmetic.filter(|began| *began != open);
                    open = open.saturating_sub(1);
                    found
                }
                '<' if self.dialect == Dialect::PowerShell && self.taken("#") => {
                    self.up_to("#>");
                    false
                }
                '<' if arithmetic.is_some() && self.taken("<") => {
                    line.end_word();
                    false
                }
                '<' | '>' => self.redirection(c, &mut line),
                c => self.part(c, &mut line),
            };
            if found {
                return true;
            }
        }
        self.is_used_up() || self.finish(&mut line, self.at)
    }

    /// Ends the command `line` before the byte `from`, and the statement with it.
    fn ends(&mut self, line: &mut Line, from: usize) -> bool {
        let found = self.finish(line, from);
        self.here = self.begins;
        found
    }

    /// Ends the command `line` at a parenthesis or a brace that opens at the byte `from`: what stands within it and
    /// what follows it stand at `places`.
    fn opens(&mut self, line: &mut Line, from: usize, places: (Place, Place)) -> bool {
        let found = self.finish(line, from);
        self.around.push((self.begins, places.1));
        (self.begins, self.here) = (places.0, places.0);
        found
    }

    /// Ends the command `line` at a parenthesis or a brace that closes at the byte `from`.
    fn closes(&mut self, line: &mut Line, from: usize) -> bool {
        let found = self.finish(line, from);
        if let Some(places) = self.around.pop() {
            (self.begins, self.here) = places;
        }
        found
    }

    /// Whether a variable takes what the statement of `line` gives.
    fn is_kept(&self, line: &Line) -> bool {
        self.here == Place::Kept || self.dialect == Dialect::PowerShell && line.is_kept()
    }

    /// Where what stands in a parenthesis or a `$( )` that opens behind `line` stands, and what follows it.
    fn within(&self, line: &Line) -> (Place, Place) {
        if self.here == Place::Untold {
            return (Place::Untold, Place::Untold);
        }
        if self.is_kept(line) {
            return (Place::Kept, Place::Kept);
        }
        let printed = (Place::Printed, Place::Given);
        let elsewhere = (Place::Elsewhere, Place::Elsewhere);
        if line.begins() {
            return match self.here {
                Place::Statement => (Place::Printed, Place::Elsewhere),
                Place::Printed | Place::Given => printed,
                _ => elsewhere,
            };
        }
        let words = line.first_words();
        let is_quoted = !line.called && line.quotes.first().copied().flatten().is_some();
        let is_printed = match self.here {
            Place::Given => true,
            // What is no command is a value of which this is a part: `("a" + ($b))`.
            Place::Printed if is_quoted || !names_a_command(words[0]) => true,
            _ => program_of(&words, self.dialect, &self.variables)
                .is_some_and(|program| self.judge.prints(&program)),
        };
        if is_printed { printed } else { elsewhere }
    }

    /// Reads the part of a word that begins with `c`, and says whether a substitution in it answers
    /// an item.
    fn part(&mut self, c: char, line: &mut Line) -> bool {
        match c {
            '"' => {
                line.quote(Quote::Expands);
                self.quoted(line, true)
            }
            '\'' if self.dialect != Dialect::Cmd => {
                line.quote(Quote::Literal);
                let text = self.up_to("'");
                line.word.get_or_insert_default().push_str(text);
                false
            }
            '@' if self.dialect == Dialect::PowerShell && line.word.is_none() => {
                self.here_string(line)
            }
            '$' if self.dialect != Dialect::Cmd => {
                self.is_doubtful |= !is_a_plain_variable(self.rest());
                self.dollar(line)
            }
            '`' if self.dialect == Dialect::Posix => {
                self.is_doubtful = true;
                self.accents(line)
            }
            c if c == self.dialect.escape() => {
                let before = &self.text[..self.at - c.len_utf8()];
                // An escaped end of a line joins the two lines.
                self.is_doubtful |= self.taken("\r");
                match self.take() {
                    // It joins a sign to the next one as well: `<` and `<`.
                    Some('\n') => self.is_doubtful |= !before.ends_with([' ', '\t']),
                    Some(next) => line.push(next),
                    None => {}
                }
                false
            }
            c => {
                // A bracket within a word can hold blanks and quotes: `a[...]=`.
                self.is_doubtful |= !is_plain(c) || c == '[' && line.word.is_some();
                line.push(c);
                false
            }
        }
    }

    /// Reads the elements of an array after its parenthesis, which are words and no command. It
    /// says whether a substitution among them answers an item, or one of them names the route.
    fn array(&mut self) -> bool {
        let mut elements = Line::default();
        while let Some(c) = self.take().filter(|c| *c != ')') {
            let found = match c {
                ' ' | '\t' | '\r' | '\n' => {
                    elements.end_word();
                    false
                }
                '#' if elements.word.is_none() => {
                    self.up_to("\n");
                    false
                }
                c => self.part(c, &mut elements),
            };
            if found {
                return true;
            }
        }
        if self.is_used_up() {
            return true;
        }
        elements.end_word();
        elements.words.iter().any(|word| self.judge.text(word))
    }

    /// Reads a list in parentheses among the words of `Start-Process`, after the first of them, as
    /// one word with a comma between its elements. PowerShell runs what stands in parentheses as
    /// well, so it is read as a command too, and the result says whether that answers an item.
    fn list(&mut self, line: &mut Line) -> bool {
        if line.word.as_deref() == Some("@") {
            line.word = None;
        }
        let from = self.at;
        let mut to = self.text.len();
        let mut open = 1_usize;
        let mut elements = Line::default();
        while open > 0
            && let Some(c) = self.take()
        {
            match c {
                '(' => {
                    open += 1;
                    elements.end_word();
                }
                ')' => {
                    open -= 1;
                    to = self.at - 1;
                    elements.end_word();
                }
                ' ' | '\t' | '\r' | '\n' | ',' => elements.end_word(),
                c => {
                    if self.part(c, &mut elements) {
                        return true;
                    }
                }
            }
        }
        elements.end_word();
        let text = &self.text[from..to.max(from)];
        line.word
            .get_or_insert_default()
            .push_str(&elements.words.join(","));
        let mut reader = Reader::new(text, self.dialect, self.depth + 1, self.judge);
        (reader.here, reader.begins) = (Place::Elsewhere, Place::Elsewhere);
        self.depth < NESTED_MOST && reader.commands(false)
    }

    /// Ends the command `line` before the byte `behind` and begins the next, and says whether the one that ended
    /// answers an item.
    fn finish(&mut self, line: &mut Line, behind: usize) -> bool {
        line.end_word();
        let mut line = std::mem::take(line);
        // `. 'set'` runs what it names as `& 'set'` does.
        if self.dialect == Dialect::PowerShell
            && line.words.len() > 1
            && (line.words[0].as_str(), line.quotes[0]) == (".", None)
        {
            line.words.remove(0);
            line.quotes.remove(0);
            line.called = true;
        }
        let words = refs(&line.words);
        let around = Around {
            reads: &refs(&line.reads),
            given: &refs(&line.given),
            writes: &refs(&line.writes),
            behind: &self.text[behind..],
            kept: self.here == Place::Kept,
            place: self.here,
            depth: self.depth,
        };
        let found = judged(
            Words {
                words: &words,
                quotes: &line.quotes,
                called: line.called,
                around,
            },
            self.dialect,
            self.depth,
            &self.variables,
            self.judge,
        );
        if found {
            return true;
        }
        self.variables.take(&words, self.dialect);
        if self.budget.is_some() && !self.is_doubtful {
            self.is_doubtful = words.iter().any(|word| changes_the_reading(word))
                || named(&words).is_some_and(|(program, given)| {
                    program.contains(['$', '{']) || program == "set" && sets_the_reading(given)
                });
        }
        if line.given.is_empty() && line.documents.is_empty() {
            return false;
        }
        let input = Input::of(&words, self.dialect, &self.variables, self.judge);
        let is_alone = !line.is_joined && line.given.is_empty() && line.reads.is_empty();
        let kept = (self.budget.is_some() && is_alone)
            .then(|| keeps_its_input(&words, around.writes, around.behind))
            .flatten();
        self.documents
            .extend(line.documents.into_iter().map(|document| Document {
                input,
                kept,
                ..document
            }));
        line.given.iter().any(|text| match input {
            Input::Run(dialect) => nested(text, dialect, self.depth, self.judge),
            Input::Text => false,
            Input::Other => self.judge.text(text),
        })
    }

    /// Passes over the bodies of the here-documents of the line that ended, and says whether one
    /// of them answers an item: as the commands of a shell, in a substitution, or by the route that
    /// it names to a program.
    fn bodies(&mut self) -> bool {
        let documents = std::mem::take(&mut self.documents);
        // What goes over several lines between the sign and the body, as a string does, may take the body with it.
        let line = documents
            .first()
            .map_or("", |document| &self.text[document.at..self.at - 1]);
        // Where the line ends within a substitution, a shell may first read the rest of that, which holds commands.
        self.is_doubtful |= self.depth > 0 || line.contains('\n');
        for document in documents {
            let from = self.at;
            let Body {
                to,
                behind,
                is_ended,
            } = Body::of(&self.text[from..], &document.end, document.tabs);
            let (to, behind) = (from + to, from + behind);
            let body = &self.text[from..to];
            // Where the end is not quoted, a shell joins the line of the end to one that ends with a backslash.
            self.is_doubtful |= !is_ended || !document.literal && body.contains("\\\n");
            if let Some(budget) = self.budget
                && !self.is_doubtful
                && document.literal
                && let Some(kept) = document.kept
            {
                self.limit = budget.free(self.text, (from, to), kept, self.limit);
            }
            if behind > self.limit {
                self.at = self.limit;
                return self.is_used_up();
            }
            self.at = behind;
            let found = match document.input {
                Input::Run(dialect) => nested(body, dialect, self.depth, self.judge),
                input => {
                    input == Input::Other && self.judge.text(body)
                        || !document.literal
                            && substituted(
                                body,
                                self.dialect,
                                self.depth,
                                Place::Untold,
                                self.judge,
                            )
                }
            };
            if found {
                return true;
            }
        }
        false
    }

    /// Reads the sign of a redirection that begins with `sign`, so that the word after it is its
    /// target and no word of the command.
    fn redirection(&mut self, sign: char, line: &mut Line) -> bool {
        let is_number = |word: &String| word.chars().all(|c| c.is_ascii_digit());
        let number = (line.word).take_if(|word| line.quoted.is_none() && is_number(word));
        // `{name}<<` opens another input than the first, as a number does, and it stays open behind the command.
        let is_named = line.word.as_ref().is_some_and(|word| word.starts_with('{'));
        line.end_word();
        if self.taken("(") {
            self.is_doubtful = true;
            return self.substitution(line);
        }
        let given = sign == '<' && self.dialect == Dialect::Posix;
        line.next = if given && self.taken("<<") {
            Next::Given
        } else if given && self.taken("<") {
            let tabs = self.taken("-");
            // Within a substitution a shell ends it at its parenthesis as well.
            self.is_doubtful |=
                self.depth > 0 || is_named || number.is_some() || !is_a_plain_end(self.rest());
            Next::Document { at: self.at, tabs }
        } else if sign == '<'
            && self.dialect != Dialect::PowerShell
            && !matches!(self.peek(), Some('&' | '|'))
        {
            // `<>` opens the file for both.
            let _ = self.taken(">");
            Next::Read
        } else {
            let _ = self.taken(">") || self.taken("|");
            let joins = self.taken("&");
            if sign == '<' || number.is_some_and(|number| number != "1") {
                Next::Target
            } else if joins {
                Next::Joined
            } else {
                Next::Write
            }
        };
        false
    }

    /// Reads a text in double quotes, after the first, up to the one that closes it where `closed`
    /// says that one does, and else to the end. It says whether a substitution in it answers an
    /// item.
    fn quoted(&mut self, line: &mut Line, closed: bool) -> bool {
        while let Some(c) = self.take() {
            let found = match c {
                // Two of them within the quotes are one in PowerShell and on Windows. A shell of
                // POSIX ends the text at the first and begins one at the second.
                '"' if closed => {
                    if self.dialect == Dialect::Posix || !self.taken("\"") {
                        return false;
                    }
                    line.push('"');
                    false
                }
                '$' if self.dialect != Dialect::Cmd && self.taken("(") => self.substitution(line),
                '$' if !is_a_plain_variable(self.rest()) => {
                    self.is_doubtful = true;
                    line.push('$');
                    false
                }
                '`' if self.dialect == Dialect::Posix => {
                    self.is_doubtful = true;
                    self.accents(line)
                }
                '\\' if self.dialect == Dialect::Posix => {
                    match self.take() {
                        Some(next @ ('"' | '\\' | '$' | '`')) => line.push(next),
                        // It joins `$` to a parenthesis as well.
                        Some('\n') => self.is_doubtful = true,
                        None => {}
                        Some(next) => {
                            line.push('\\');
                            line.push(next);
                        }
                    }
                    false
                }
                '`' if self.dialect == Dialect::PowerShell => {
                    if let Some(next) = self.take() {
                        line.push(next);
                    }
                    false
                }
                c => {
                    line.push(c);
                    false
                }
            };
            if found {
                return true;
            }
        }
        false
    }

    /// Reads what stands after a `$` outside quotes.
    fn dollar(&mut self, line: &mut Line) -> bool {
        if self.taken("(") {
            return self.substitution(line);
        }
        if self.taken("{") {
            let name = self.up_to("}");
            let word = line.word.get_or_insert_default();
            word.push_str("${");
            word.push_str(name);
            word.push('}');
        } else if self.dialect == Dialect::Posix && self.taken("'") {
            line.quote(Quote::Literal);
            while let Some(c) = self.take().filter(|c| *c != '\'') {
                let c = if c == '\\' { self.take() } else { Some(c) };
                line.word.get_or_insert_default().extend(c);
            }
        } else if !(self.dialect == Dialect::Posix && self.peek() == Some('"')) {
            line.push('$');
        }
        false
    }

    /// Reads a substitution after its first parenthesis. Deeper than [`NESTED_MOST`] it is passed
    /// over as text.
    fn substitution(&mut self, line: &mut Line) -> bool {
        let (place, _) = self.within(line);
        line.substituted();
        if self.depth >= NESTED_MOST {
            return false;
        }
        let places = (self.here, self.begins, std::mem::take(&mut self.around));
        (self.here, self.begins) = (place, place);
        self.depth += 1;
        let found = self.commands(true);
        self.depth -= 1;
        (self.here, self.begins, self.around) = places;
        found
    }

    /// Reads a substitution between grave accents, after the first.
    fn accents(&mut self, line: &mut Line) -> bool {
        line.substituted();
        let mut text = String::new();
        while let Some(c) = self.take().filter(|c| *c != '`') {
            match c {
                '\\' => match self.take() {
                    Some(next @ ('`' | '\\' | '$')) => text.push(next),
                    Some(next) => {
                        text.push('\\');
                        text.push(next);
                    }
                    None => {}
                },
                c => text.push(c),
            }
        }
        self.is_used_up() || nested(&text, self.dialect, self.depth, self.judge)
    }

    /// Reads a here-string of PowerShell after its `@`, or the `@` alone where none begins.
    fn here_string(&mut self, line: &mut Line) -> bool {
        let rest = self.rest();
        let begins = |quote: char| {
            rest.strip_prefix(quote)
                .is_some_and(|rest| rest.trim_start_matches([' ', '\t', '\r']).starts_with('\n'))
        };
        let (end, quote) = if begins('\'') {
            ("\n'@", Quote::Literal)
        } else if begins('"') {
            ("\n\"@", Quote::Expands)
        } else {
            line.push('@');
            return false;
        };
        line.quote(quote);
        let text = self.up_to(end);
        line.word.get_or_insert_default().push_str(text);
        let (place, _) = self.within(line);
        quote == Quote::Expands
            && substituted(&text[1..], self.dialect, self.depth, place, self.judge)
    }
}

/// Whether `word`, which stands behind `>&`, names an output that is open already and no file: `2`, `-`, `$fd`.
fn is_open_already(word: &str) -> bool {
    let is_a_number = |word: &str| word.bytes().all(|sign| sign.is_ascii_digit());
    word.starts_with('$') || is_a_number(word.trim_end_matches('-'))
}

fn refs(words: &[String]) -> Vec<&str> {
    words.iter().map(String::as_str).collect()
}

/// The program that the first command of `text` runs in the end, as a judge is told of it: `tee` of
/// `sudo tee -a "$(date).log"`. What stands in a `$( )` or in grave accents among its words is passed over. It is empty
/// where that command names none.
pub fn first_program(text: &str, dialect: Dialect) -> String {
    /// Says yes to the first command that it is told of, and to none within a substitution.
    #[derive(Default)]
    struct First(RefCell<String>);
    impl Judge for First {
        fn command(&self, command: &Simple<'_>) -> bool {
            let is_it = command.around.depth == 0;
            if is_it {
                command.program.clone_into(&mut self.0.borrow_mut());
            }
            is_it
        }
        fn is_open_to(&self, _: &str) -> bool {
            false
        }
        fn text(&self, _: &str) -> bool {
            false
        }
    }
    let first = First::default();
    Reader::new(text, dialect, 0, &first).commands(false);
    first.0.into_inner()
}

/// Whether a text within a text at `depth` holds a command that `judge` asks about.
pub(super) fn nested(text: &str, dialect: Dialect, depth: u8, judge: &dyn Judge) -> bool {
    depth < NESTED_MOST && Reader::new(text, dialect, depth + 1, judge).commands(false)
}

/// Whether a substitution in a text at `depth` that is no command itself holds one. What it gives stands at `place`.
fn substituted(text: &str, dialect: Dialect, depth: u8, place: Place, judge: &dyn Judge) -> bool {
    let mut reader = Reader::new(text, dialect, depth + 1, judge);
    reader.here = place;
    depth < NESTED_MOST && reader.quoted(&mut Line::default(), false)
}

/// Whether `word`, which is not quoted, names a command of PowerShell and is no value: `$name`, `[int]`, `-not`, `3`.
pub fn names_a_command(word: &str) -> bool {
    word.starts_with(|sign: char| {
        sign.is_alphabetic() || matches!(sign, '_' | '~' | '/' | '\\' | '%' | '?')
    }) || word.starts_with("./")
        || word.starts_with(".\\")
}
