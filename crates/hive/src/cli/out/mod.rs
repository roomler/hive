//! What a command prints, and how.
//!
//! - **One width.** Text is laid out for [`text::WIDTH`], 80 columns, on a terminal of any width
//!   and in a pipe alike. The command line never asks a terminal for its width, so a width that
//!   is not known changes nothing, and the text that a person sees is the text of the snapshot.
//!   A cell that does not fit is cut at a column, never inside a character, and `~` marks the cut.
//!   JSON is never cut.
//! - **Colour only for a person.** Three marks may be coloured: an item that needs the person, a
//!   session that waits for them, and a limit past 75 % or 95 %. Each is also written in words,
//!   so nothing depends on the colour. Colour is written only where the standard output is a
//!   terminal, `NO_COLOR` is unset or empty, and `TERM` is not `dumb` ([`Style::of`]); on Windows
//!   also only where the console takes the sequences of colour once asked to.
//! - **UTF-8 everywhere.** The command line writes through the standard output and error of std
//!   and through nothing else. On a console of Windows they write UTF-16, whatever the code page
//!   of the console, so a name beyond ASCII shows as it is; in a pipe and a file they write the
//!   bytes of UTF-8, with no mark of order. The words of the command line are ASCII but for the
//!   separator `·` of a head line, which is that of the cockpit.
//! - **JSON is ASCII.** Every character past `~` is written as its escape ([`json::ascii`]), so a
//!   script reads the JSON right whatever code page reads the pipe, and no character of a name
//!   moves a terminal.
//! - **Nothing that moves a terminal.** A text of the API that a command prints holds no control
//!   character, no character of format and no separator of lines or paragraphs: each is written
//!   as its escape ([`text::printable`]), as `hive check` writes them (B11's D19).
//! - **A pipe that closes ends the command well.** Where the reader of the standard output has
//!   gone, a write gives [`Gone::Closed`], and the command ends with the code 0 and writes nothing
//!   more, on the standard error neither: the reader took what it wanted.

pub mod figure;
pub mod json;
pub mod text;

use std::ffi::OsStr;
use std::io::{self, Write};

use hive_core::account::Share;
use serde_json::Value;

use super::code::Code;

/// How the standard output is written.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Style {
    /// Whether it is a terminal.
    pub terminal: bool,
    /// Whether the marks are coloured.
    pub colour: bool,
}

impl Style {
    /// The style of an output that is a terminal or not, with the values of `NO_COLOR` and `TERM`:
    /// colour where the output is a terminal, neither asks for none, and the console takes the
    /// sequences of colour ([`console_takes_colour`]), which is asked last, and only then.
    pub fn of(terminal: bool, no_color: Option<&OsStr>, term: Option<&OsStr>) -> Self {
        Self::given(terminal, no_color, term, console_takes_colour)
    }

    /// [`Style::of`], with the question to the console given.
    pub fn given(
        terminal: bool,
        no_color: Option<&OsStr>,
        term: Option<&OsStr>,
        takes_colour: fn() -> bool,
    ) -> Self {
        let asked_plain = no_color.is_some_and(|value| !value.is_empty())
            || term.is_some_and(|value| value == "dumb");
        Self {
            terminal,
            colour: terminal && !asked_plain && takes_colour(),
        }
    }

    /// The style of a text that is no terminal: a pipe, a file, a test.
    pub const PLAIN: Self = Self {
        terminal: false,
        colour: false,
    };
}

/// Whether the console of the standard output takes the sequences of colour, asked of an output
/// that is a terminal.
///
/// A terminal of Linux and macOS takes them. A console of Windows takes them once it is asked to
/// with its mode of virtual terminal (D3). The terminal cockpit's own library asks it, the
/// `crossterm` that `ratatui` gives the cockpit, with no code of the command line that is unsafe:
/// `ansi_support::supports_ansi` switches the mode on once a process and says whether the console
/// took it. A console that does not take it gets no colour, which loses nothing, since every mark
/// is also written in words.
pub fn console_takes_colour() -> bool {
    #[cfg(windows)]
    {
        ratatui::crossterm::ansi_support::supports_ansi()
    }
    #[cfg(not(windows))]
    {
        true
    }
}

/// A mark that a person's eye is drawn to.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mark {
    /// Items that need the person.
    NeedsYou,
    /// A session that waits for the person.
    Waiting,
    /// A limit past 75 %.
    Warn,
    /// A limit past 95 %.
    Alarm,
}

/// Why a write did not go out.
#[derive(Debug)]
pub enum Gone {
    /// The reader of the output has gone: the command ends with 0.
    Closed,
    /// Any other failure of a write: the command ends with 1.
    Broken(io::Error),
}

impl From<io::Error> for Gone {
    /// A pipe whose reader has gone: `EPIPE` on Linux and macOS, where the standard library leaves
    /// `SIGPIPE` aside, and `ERROR_NO_DATA` or `ERROR_BROKEN_PIPE` on Windows. The standard library
    /// names each `BrokenPipe`, and the numbers of Windows are named here too.
    fn from(error: io::Error) -> Self {
        /// `ERROR_BROKEN_PIPE` and `ERROR_NO_DATA` of Windows.
        const CLOSED_ON_WINDOWS: [i32; 2] = [109, 232];
        let closed = error.kind() == io::ErrorKind::BrokenPipe
            || (cfg!(windows)
                && error
                    .raw_os_error()
                    .is_some_and(|code| CLOSED_ON_WINDOWS.contains(&code)));
        if closed {
            Self::Closed
        } else {
            Self::Broken(error)
        }
    }
}

impl Gone {
    /// The code that the command ends with: 0 where the reader has gone, since it took what it
    /// wanted, and 1 for any other failure of a write.
    pub fn code(&self) -> Code {
        match self {
            Self::Closed => Code::Done,
            Self::Broken(_) => Code::Failed,
        }
    }
}

/// The code of what a command wrote: 0 where it went out, or where the reader has gone.
pub fn shown(written: Result<(), Gone>) -> Code {
    written.map_or_else(|gone| gone.code(), |()| Code::Done)
}

/// The standard output of a command.
pub struct Out<'o> {
    sink: &'o mut dyn Write,
    /// Its style.
    pub style: Style,
}

impl<'o> Out<'o> {
    /// The output that writes to `sink` in `style`.
    pub fn new(sink: &'o mut dyn Write, style: Style) -> Self {
        Self { sink, style }
    }

    /// Writes a text, which ends with a line feed.
    pub fn text(&mut self, text: &str) -> Result<(), Gone> {
        self.sink.write_all(text.as_bytes())?;
        Ok(())
    }

    /// Writes one value as one line of ASCII JSON.
    pub fn json(&mut self, value: &Value) -> Result<(), Gone> {
        let mut line = json::ascii(value);
        line.push('\n');
        self.text(&line)
    }

    /// Writes what was written so far: a follower calls it after each line.
    pub fn flush(&mut self) -> Result<(), Gone> {
        self.sink.flush()?;
        Ok(())
    }

    /// `text` with its mark, coloured where the style colours.
    pub fn marked(&self, mark: Mark, text: &str) -> String {
        self.style.marked(mark, text)
    }
}

impl Style {
    /// `text` with its mark, coloured where this style colours. A render lays its text out first
    /// and colours it last, so that a sequence of colour takes no column.
    pub fn marked(self, mark: Mark, text: &str) -> String {
        if !self.colour {
            return text.to_owned();
        }
        let ink = match mark {
            Mark::NeedsYou | Mark::Alarm => "31",
            Mark::Waiting | Mark::Warn => "33",
        };
        format!("\u{1b}[{ink}m{text}\u{1b}[0m")
    }
}

impl Mark {
    /// The mark of a limit that is used this much: the cockpit's ([`figure::limit_mark`]), past
    /// 75 % or past 95 %.
    pub fn of_used(used: Share) -> Option<Self> {
        figure::limit_mark(used).map(|mark| match mark {
            figure::LimitMark::Warn => Self::Warn,
            figure::LimitMark::Alarm => Self::Alarm,
        })
    }
}

/// The folders and files of the command line that block B15 writes, from `src/cli`: the scans of
/// the output read these, and not the folders of other blocks, which own their own output.
#[cfg(test)]
pub(crate) const OWN: &[&str] = &[
    "mod.rs",
    "code.rs",
    "client",
    "look",
    "out",
    "words",
    "status",
    "inbox",
    "runs",
    "tree",
    "sessions",
    "events",
    "cost",
    "accounts",
    "cache",
    "completions",
];

/// Every source of [`OWN`], by its path from `src/cli`, with its text up to its module of
/// tests, which names what a scan looks for.
#[cfg(test)]
pub(crate) fn own_sources() -> Vec<(String, String)> {
    sources_of(OWN)
}

/// Every source under these folders and files of `src/cli`, read as [`own_sources`] reads them.
/// A scan names a source of another block by it; a name that is no source fails the scan.
#[cfg(test)]
pub(crate) fn sources_of(roots: &[&str]) -> Vec<(String, String)> {
    let cli = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/cli");
    let mut paths: Vec<std::path::PathBuf> = roots.iter().map(|root| cli.join(root)).collect();
    let mut sources = Vec::new();
    while let Some(path) = paths.pop() {
        if path.is_dir() {
            for entry in std::fs::read_dir(&path).expect("a folder of the sources") {
                paths.push(entry.expect("an entry").path());
            }
        } else if path.extension().is_some_and(|ending| ending == "rs") {
            let mut text = std::fs::read_to_string(&path).expect("a source");
            if let Some(at) = text.find("\n#[cfg(test)]\nmod tests") {
                text.truncate(at);
            }
            let name = path
                .strip_prefix(&cli)
                .unwrap_or(&path)
                .to_string_lossy()
                .replace('\\', "/");
            sources.push((name, text));
        }
    }
    sources.sort();
    sources
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A sink whose reader has gone.
    struct Closed;

    impl Write for Closed {
        fn write(&mut self, _: &[u8]) -> io::Result<usize> {
            Err(io::ErrorKind::BrokenPipe.into())
        }

        fn flush(&mut self) -> io::Result<()> {
            Err(io::ErrorKind::BrokenPipe.into())
        }
    }

    #[test]
    fn nothing_is_coloured_in_a_pipe() {
        let pipe = Style::given(false, None, Some(OsStr::new("xterm")), || true);
        assert_eq!(pipe, Style::PLAIN);
        let mut sink = Vec::new();
        let mut out = Out::new(&mut sink, pipe);
        for mark in [Mark::NeedsYou, Mark::Waiting, Mark::Warn, Mark::Alarm] {
            assert_eq!(out.marked(mark, "WAITING"), "WAITING", "{mark:?}");
        }
        let marked = out.marked(Mark::Alarm, "used up");
        out.text(&format!("{marked}\n")).expect("it is written");
        assert!(!sink.contains(&0x1b), "no escape goes into a pipe");
        let terminal = Style::given(true, None, Some(OsStr::new("xterm")), || true);
        assert!(terminal.colour, "a terminal that takes colour gets it");
        let out = Out::new(&mut sink, terminal);
        assert_eq!(
            out.marked(Mark::Alarm, "used up"),
            "\u{1b}[31mused up\u{1b}[0m",
            "the mark is coloured, and its words stay"
        );
    }

    #[test]
    fn no_color_and_a_dumb_term_take_the_colour_away() {
        fn asked() -> bool {
            panic!("the console is asked only where the colour could be had")
        }
        let cases: [(Option<&str>, Option<&str>, bool); 6] = [
            (None, None, true),
            (Some(""), Some("xterm-256color"), true),
            (Some("1"), Some("xterm"), false),
            (Some("anything"), None, false),
            (None, Some("dumb"), false),
            (Some(""), Some("dumb"), false),
        ];
        for (no_color, term, colour) in cases {
            let style = Style::given(true, no_color.map(OsStr::new), term.map(OsStr::new), || {
                true
            });
            assert_eq!(style.colour, colour, "NO_COLOR {no_color:?}, TERM {term:?}");
            if !colour {
                let _ = Style::given(true, no_color.map(OsStr::new), term.map(OsStr::new), asked);
            }
        }
        assert!(
            !Style::given(true, None, None, || false).colour,
            "a console that takes no colour gets none"
        );
        let _ = Style::given(false, None, None, asked);
    }

    #[test]
    fn a_closed_reader_is_gone_and_ends_with_0() {
        let mut sink = Closed;
        let mut out = Out::new(&mut sink, Style::PLAIN);
        let written = out.text("a line\n");
        assert!(matches!(written, Err(Gone::Closed)), "{written:?}");
        assert_eq!(shown(written), Code::Done);
        assert_eq!(
            shown(Err(Gone::Broken(io::Error::other("a disk is full")))),
            Code::Failed
        );
        if cfg!(windows) {
            assert!(
                matches!(Gone::from(io::Error::from_raw_os_error(232)), Gone::Closed),
                "ERROR_NO_DATA: the pipe is being closed"
            );
        }
    }

    #[test]
    fn text_goes_out_through_the_standard_streams_of_std_alone() {
        // Only the entry of the command line takes the streams of std. A console of Windows then
        // gets UTF-16 from std whatever its code page, and nothing writes beside them.
        let writers = [
            "print!(",
            "println!(",
            "eprint!(",
            "eprintln!(",
            "stdout()",
            "stderr()",
            "WriteConsole",
            "File::create",
            "OpenOptions",
            "LineWriter",
        ];
        let mut found = Vec::new();
        for (name, text) in own_sources() {
            for writer in writers {
                let allowed = name == "mod.rs" && ["stdout()", "stderr()"].contains(&writer);
                if text.contains(writer) && !allowed {
                    found.push(format!("{name}: {writer}"));
                }
            }
        }
        assert_eq!(found, Vec::<String>::new());
        let (_, entry) = own_sources()
            .into_iter()
            .find(|(name, _)| name == "mod.rs")
            .expect("the entry of the command line");
        assert_eq!(
            entry.matches("std::io::stdout()").count(),
            2,
            "the entry takes the standard output once to write, and once to ask whether it is a terminal"
        );
    }
}
