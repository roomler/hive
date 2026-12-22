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
//! What one text holds within another is read [`NESTED_MOST`] texts deep, so the time is linear in
//! the size of the text. A command that an alias, a script or an encoding names is not found, nor
//! one that a program runs which is no shell.

use super::names_the_route;
use super::words::{Input, Variables, answers, assigns, routed, starts};

/// How deep a text within a text is read: a substitution, a command given to a shell, the body of
/// a here-document.
pub(super) const NESTED_MOST: u8 = 8;

/// The shells that take a command with `-c`, as the standard of POSIX says it.
const POSIX_SHELLS: [&str; 6] = ["sh", "bash", "zsh", "dash", "ksh", "fish"];

/// How a text is read: which signs quote and which one takes the meaning from the next.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Dialect {
    /// A shell of POSIX: `'` and `"` quote, and `\` takes the meaning from the next sign.
    Posix,
    /// PowerShell: `'` and `"` quote, and a grave accent takes the meaning from the next sign.
    PowerShell,
    /// The command line of Windows: `"` quotes, and `^` takes the meaning from the next sign.
    Cmd,
}

impl Dialect {
    /// How a tool of the class `execute` reads its input, by its name.
    pub(super) fn of_the_tool(tool: &str) -> Self {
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

/// Whether `text`, read as `dialect` reads it, runs `hive answer` or names the route of an item's
/// answer in a command.
pub(super) fn in_text(text: &str, dialect: Dialect) -> bool {
    Reader::new(text, dialect, 0).commands(false)
}

/// Whether the command whose words are `words` does.
pub(super) fn in_words(words: &[&str], dialect: Dialect) -> bool {
    answers(words, dialect, 0, &Variables::default())
}

/// What the next word of a command is.
#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum Next {
    /// A word of the command.
    #[default]
    Word,
    /// The target of a redirection.
    Target,
    /// A text that the command reads from its standard input, `<<<`.
    Given,
    /// The word that ends a here-document, whose lines may begin with tabs where it says so.
    Document { tabs: bool },
}

/// A here-document whose body begins after the end of the line.
struct Document {
    /// The line that ends it.
    end: String,
    /// Whether the tabs before the line that ends it are passed over.
    tabs: bool,
    /// Whether its end was quoted, so that nothing in it is substituted.
    literal: bool,
    /// What its command does with it.
    input: Input,
}

/// A simple command as far as it is read.
#[derive(Default)]
struct Line {
    words: Vec<String>,
    /// The word that is read now.
    word: Option<String>,
    /// Whether a part of that word was quoted.
    quoted: bool,
    next: Next,
    /// The texts given with `<<<`.
    given: Vec<String>,
    /// Its here-documents.
    documents: Vec<Document>,
}

impl Line {
    fn push(&mut self, c: char) {
        self.word.get_or_insert_default().push(c);
    }

    /// Begins a word, or goes on with it, for a part in quotes, which may be empty.
    fn quote(&mut self) {
        self.word.get_or_insert_default();
        self.quoted = true;
    }

    /// Marks in the word that a substitution stood there.
    fn substituted(&mut self) {
        self.word.get_or_insert_default().push_str("$()");
    }

    fn end_word(&mut self) {
        let Some(word) = self.word.take() else {
            return;
        };
        let literal = std::mem::take(&mut self.quoted);
        match std::mem::take(&mut self.next) {
            Next::Word => self.words.push(word),
            Next::Target => {}
            Next::Given => self.given.push(word),
            Next::Document { tabs } => self.documents.push(Document {
                end: word,
                tabs,
                literal,
                input: Input::Other,
            }),
        }
    }
}

/// A text as it is read, from its beginning to its end.
struct Reader<'a> {
    text: &'a str,
    /// The byte that is read next.
    at: usize,
    dialect: Dialect,
    /// How many texts hold this one.
    depth: u8,
    /// The here-documents whose bodies begin after the end of this line.
    documents: Vec<Document>,
    /// The variables that the text gave the name of Hive's program so far.
    variables: Variables,
}

impl<'a> Reader<'a> {
    fn new(text: &'a str, dialect: Dialect, depth: u8) -> Self {
        Self {
            text,
            at: 0,
            dialect,
            depth,
            documents: Vec::new(),
            variables: Variables::default(),
        }
    }

    fn rest(&self) -> &'a str {
        &self.text[self.at..]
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
            let found = match c {
                '\n' => self.finish(&mut line) || self.bodies(),
                ' ' | '\t' | '\r' => {
                    line.end_word();
                    false
                }
                '#' if line.word.is_none() && self.dialect != Dialect::Cmd => {
                    let comment = self.rest();
                    self.at += comment.find('\n').unwrap_or(comment.len());
                    false
                }
                '&' if self.dialect == Dialect::Posix && self.peek() == Some('>') => {
                    line.end_word();
                    false
                }
                ';' | '&' | '|' => self.finish(&mut line),
                '{' | '}' if self.dialect == Dialect::PowerShell => self.finish(&mut line),
                '(' if self.dialect == Dialect::Posix
                    && !line.quoted
                    && line
                        .word
                        .as_ref()
                        .is_some_and(|word| word.ends_with('=') && assigns(word)) =>
                {
                    self.array()
                }
                '(' if self.dialect == Dialect::PowerShell && starts(&line.words) => {
                    self.list(&mut line)
                }
                '(' => {
                    open += 1;
                    let first = within && self.at == start + 1;
                    if self.dialect == Dialect::Posix && (first || self.peek() == Some('(')) {
                        arithmetic.get_or_insert(open);
                    }
                    self.finish(&mut line)
                }
                ')' => {
                    let found = self.finish(&mut line);
                    if open == 0 && within {
                        return found;
                    }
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
        self.finish(&mut line)
    }

    /// Reads the part of a word that begins with `c`, and says whether a substitution in it answers
    /// an item.
    fn part(&mut self, c: char, line: &mut Line) -> bool {
        match c {
            '"' => {
                line.quote();
                self.quoted(line, true)
            }
            '\'' if self.dialect != Dialect::Cmd => {
                line.quote();
                let text = self.up_to("'");
                line.word.get_or_insert_default().push_str(text);
                false
            }
            '@' if self.dialect == Dialect::PowerShell && line.word.is_none() => {
                self.here_string(line)
            }
            '$' if self.dialect != Dialect::Cmd => self.dollar(line),
            '`' if self.dialect == Dialect::Posix => self.accents(line),
            c if c == self.dialect.escape() => {
                // An escaped end of a line joins the two lines.
                self.taken("\r");
                if let Some(next) = self.take().filter(|next| *next != '\n') {
                    line.push(next);
                }
                false
            }
            c => {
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
        elements.end_word();
        let words: Vec<&str> = elements.words.iter().map(String::as_str).collect();
        routed(&words)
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
        nested(text, self.dialect, self.depth)
    }

    /// Ends the command `line` and begins the next, and says whether the one that ended answers an
    /// item.
    fn finish(&mut self, line: &mut Line) -> bool {
        line.end_word();
        let line = std::mem::take(line);
        let words: Vec<&str> = line.words.iter().map(String::as_str).collect();
        if answers(&words, self.dialect, self.depth, &self.variables) {
            return true;
        }
        self.variables.take(&words, self.dialect);
        if line.given.is_empty() && line.documents.is_empty() {
            return false;
        }
        let input = Input::of(&words, self.dialect, &self.variables);
        self.documents.extend(
            line.documents
                .into_iter()
                .map(|document| Document { input, ..document }),
        );
        line.given.iter().any(|text| match input {
            Input::Run(dialect) => nested(text, dialect, self.depth),
            Input::Text => false,
            Input::Other => names_the_route(text),
        })
    }

    /// Passes over the bodies of the here-documents of the line that ended, and says whether one
    /// of them answers an item: as the commands of a shell, in a substitution, or by the route that
    /// it names to a program.
    fn bodies(&mut self) -> bool {
        for document in std::mem::take(&mut self.documents) {
            let from = self.at;
            let mut to = self.at;
            while !self.rest().is_empty() {
                to = self.at;
                let line = self.up_to("\n");
                let line = line.strip_suffix('\r').unwrap_or(line);
                let line = if document.tabs {
                    line.trim_start_matches('\t')
                } else {
                    line
                };
                if line == document.end {
                    break;
                }
                to = self.at;
            }
            let body = &self.text[from..to];
            let found = match document.input {
                Input::Run(dialect) => nested(body, dialect, self.depth),
                input => {
                    input == Input::Other && names_the_route(body)
                        || !document.literal && substituted(body, self.dialect, self.depth)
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
        let numbered = !line.quoted
            && line
                .word
                .as_ref()
                .is_some_and(|word| word.chars().all(|c| c.is_ascii_digit()));
        if numbered {
            line.word = None;
        } else {
            line.end_word();
        }
        if self.taken("(") {
            return self.substitution(line);
        }
        let given = sign == '<' && self.dialect == Dialect::Posix;
        line.next = if given && self.taken("<<") {
            Next::Given
        } else if given && self.taken("<") {
            Next::Document {
                tabs: self.taken("-"),
            }
        } else {
            let _ = self.taken(">") || self.taken("&") || self.taken("|");
            Next::Target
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
                '`' if self.dialect == Dialect::Posix => self.accents(line),
                '\\' if self.dialect == Dialect::Posix => {
                    match self.take() {
                        Some(next @ ('"' | '\\' | '$' | '`')) => line.push(next),
                        Some('\n') | None => {}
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
            line.quote();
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
        line.substituted();
        if self.depth >= NESTED_MOST {
            return false;
        }
        self.depth += 1;
        let found = self.commands(true);
        self.depth -= 1;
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
        nested(&text, self.dialect, self.depth)
    }

    /// Reads a here-string of PowerShell after its `@`, or the `@` alone where none begins.
    fn here_string(&mut self, line: &mut Line) -> bool {
        let rest = self.rest();
        let begins = |quote: char| {
            rest.strip_prefix(quote)
                .is_some_and(|rest| rest.trim_start_matches([' ', '\t', '\r']).starts_with('\n'))
        };
        let end = if begins('\'') {
            "\n'@"
        } else if begins('"') {
            "\n\"@"
        } else {
            line.push('@');
            return false;
        };
        line.quote();
        let text = self.up_to(end);
        line.word.get_or_insert_default().push_str(text);
        end == "\n\"@" && substituted(&text[1..], self.dialect, self.depth)
    }
}

/// Whether a text within a text at `depth` answers an item.
pub(super) fn nested(text: &str, dialect: Dialect, depth: u8) -> bool {
    depth < NESTED_MOST && Reader::new(text, dialect, depth + 1).commands(false)
}

/// Whether a substitution in a text at `depth` that is no command itself answers an item.
fn substituted(text: &str, dialect: Dialect, depth: u8) -> bool {
    depth < NESTED_MOST && Reader::new(text, dialect, depth + 1).quoted(&mut Line::default(), false)
}
