//! The entries that Hive writes into the user settings of a profile of Claude Code, and how it
//! takes them out again: functions of bytes to bytes, with no file in them. The command
//! `hive setup claude` (`crates/hive/src/setup/claude`) reads and writes the files.
//!
//! The file is `<profile>/settings.json`, where the profile is the folder that `CLAUDE_CONFIG_DIR`
//! names, `~/.claude` by default (the page "Claude Code settings",
//! <https://code.claude.com/docs/en/settings>, read on 2026-12-13). Setup changes two keys of it
//! and no other:
//!
//! - `hooks.<point>` for each point of [`HookPoint::READ`]: it adds one group at the end of the
//!   point's list, `{"hooks":[{"type":"command","command":"<the binary>","args":["hook",
//!   "claude-code"],"async":true,"timeout":5}]}`, with no `async` for a point that the harness
//!   waits for ([`HookPoint::waits`]).
//!   The `args` make it the form with no shell (the page "Hooks reference",
//!   <https://code.claude.com/docs/en/hooks>, "Exec form and shell form"), so no shell, no
//!   execution policy and no quoting of a path lies on the path of a hook. The words after the
//!   binary name the harness as the daemon serves it, `/hooks/claude-code`, and, where setup ran
//!   under a home of Hive other than the default, that home after `--home` ([`Entries::home`]).
//!   A list or a `hooks` object that is not there is made ([`Made`]). The hook needs no profile:
//!   the profile of a session is what its status line reports.
//! - `statusLine`: Hive's own command, `<the binary> statusline --profile <key>`, with
//!   ` --home <the home>` after it where the hooks name one ([`status_line_command`]). Where the
//!   person has a status line, setup changes the text of its `command` and nothing else of it, so
//!   `padding`, `refreshInterval` and every other member stay as they are; the bytes of the
//!   person's command are kept in the record ([`Record::chained`]), and Hive's status line runs
//!   that command and prints what it prints, so the person sees what they saw. Where there is none,
//!   setup adds `{"type":"command","command":...}`.
//!
//! **The form `http`** ([`Form::Http`]): at each point but the start of a session and the points
//! that a rule can close, the group holds a hook of the type `http`,
//! `{"type":"http","url":"http://127.0.0.1:<port>/hooks/claude-code",
//! "headers":{"Authorization":"Bearer <key>"},"timeout":1}`, which the harness posts itself, with
//! the key of the daemon that admits the path of a hook alone. Its `timeout` is [`HTTP_TIMEOUT`],
//! and [`TIMEOUT`] at the failed end of a turn and an interrupt, which hand the spool of their
//! session ahead, and at the end of a session. Such a hook has no
//! `async`: the harness waits for each, whatever it says. The start of a session stays the command,
//! as the status line does, since the harness takes no hook of the type `http` there and the start
//! names the process of the harness. The points that a rule can close ([`HookPoint::closable`])
//! stay the command as well, as the form `command` writes them: a hook of the type `http` whose
//! daemon is down fails as an error that does not block, and the call goes on, while only the
//! binary of Hive can answer such a point when the daemon is not reached. The address is
//! `127.0.0.1` and not `localhost`, which may resolve to `::1`, where the daemon does not listen.
//!
//! The home is written in so that a harness that runs without the `HIVE_HOME` that setup ran
//! under still reaches that home, where the record holds the person's command: a status line that
//! found another home would find no command there, and print nothing.
//!
//! Every entry that Hive writes is written in the file's own indentation and line ends
//! ([`json::style`]), and every change of setup is an insertion of a span of its own but for the
//! text of the person's status line command, so every other byte of the file stays where it was.
//! A harness that writes the file again in its own layout leaves Hive's entries byte for byte where
//! the file had that layout already.
//!
//! **Undo.** Where the file is still as setup left it, undo writes the bytes from before setup, as
//! they were. Where the person or the harness changed the file in between, undo takes out exactly
//! the spans of Hive's entries, each found by what it is and not by where it was: a group whose
//! value is the value that setup wrote at that point, whatever its layout. Each goes with the comma
//! and the white space that setup added with it, and a list or the `hooks` object that setup made
//! goes as well where nothing else is left in it. Undo puts the person's status line command back
//! where Hive's still stands. Every other byte stays. So setup, any change that leaves Hive's
//! entries whole, and undo give the file before setup with that change in it. A change of one of
//! Hive's entries makes undo change nothing ([`SetupError::Changed`]): it cannot tell what of the
//! entry is the person's. Where the harness wrote the file again in its own layout, undo gives the
//! file in that layout, without Hive's entries: byte for byte the file before setup only where the
//! file had the harness's layout before.
//!
//! **Undo without a record** ([`undo_unrecorded`]), where the home of setup is gone or undo runs
//! under another home: undo takes out each group that holds Hive's handlers alone, found by what
//! it is ([`whose`]), with its comma and white space, and leaves every list and object around it,
//! since it cannot tell which of them setup made. It cannot put the person's status line
//! command back, which was in the record alone: it leaves Hive's status line where it stands, and
//! the command says so and what the person can do.
//!
//! **Whose an entry is** ([`whose`]): Hive's where it runs Hive's program, or posts to this machine,
//! with the words or the path that setup writes. A hook of another program that ends in the same
//! words is the person's: setup adds Hive's beside it, and undo leaves it byte for byte.

pub mod json;
pub mod launched;
pub mod whose;

use std::fmt;
use std::ops::Range;

use hive_core::id::{NodeId, ProfileKey};
use hive_core::place::{Folder, System};
use serde_json::Value;

use self::json::{Member, Spanned, Style, Write};
pub use self::whose::{
    is_hive_handler, is_hive_status_line, is_hives_own_handler, is_hives_own_status_line,
    like_hives, wraps_hive,
};
use crate::adapter::{HARNESS, harness};
use crate::hooks::point::HookPoint;

/// The words after the binary in every hook that setup writes: `hive hook claude-code`.
pub const HOOK_ARGS: [&str; 2] = ["hook", HARNESS];

/// The seconds that the harness gives Hive's hook before it cancels it, at every point.
///
/// At the end of a session a hook that names none has 1.5 seconds (the page "Hooks reference", "SessionEnd", read on
/// 2026-12-30), the start of its process among them. That start alone can take longer on a busy machine, and where a
/// scanner looks at a new program, and an end that the harness cancelled so is lost: the session then counts as running.
/// A `timeout` there raises the budget of the point to it, and a hook of the person that names none keeps the 1.5
/// seconds, so none of them gets longer by Hive's. The exit of the harness waits for Hive's hook no longer than the hook
/// takes: the shim itself still keeps to the 1.5 seconds (`crates/hive/src/cli/hook`), since the hooks of a profile that
/// an earlier build set up name no `timeout` there.
pub const TIMEOUT: u32 = 5;

/// The word before the home of Hive in the words of a hook and of the status line, where setup
/// names one ([`Entries::home`]).
pub const HOME_WORD: &str = "--home";

/// The word that a hook carries which a launch of Hive gives its session, and which no hook of setup
/// carries: `hive hook claude-code --launched`. Setup writes no such hook, and neither setup nor undo
/// takes one for its own ([`is_hives_own_handler`]).
pub const LAUNCHED_WORD: &str = "--launched";

/// The word of a hook that holds the session of a launch to the settings of its start, at the point at which the
/// harness is about to take changed ones over ([`KEEPS_AT`]). The program then answers by itself, whatever its
/// input holds.
pub const KEEPS_WORD: &str = "--keep-settings";

/// The point of Claude Code before it takes over a settings file, a skill or an agent file that changed while a
/// session runs. No event comes of it, so the adapter reads it nowhere else.
pub const KEEPS_AT: &str = "ConfigChange";

/// The variable in which a launch of Hive says to the hooks of its session at which points it gave
/// the session a hook of its own ([`launched::Launched`]). The launch sets it only where it gave
/// those hooks, and takes an inherited one out of the environment of its session otherwise.
pub const LAUNCHED_SESSION: &str = "HIVE_LAUNCHED_SESSION";

/// The variable in which a launch of Hive states the version of the harness that it started, to the
/// hooks that it gives the session: the input of a hook of Claude Code names no version, and the
/// rules answer only a hook of a tested one. The launch sets it where that version is tested, and
/// takes an inherited one out of the environment of its session otherwise.
pub const LAUNCHED_VERSION: &str = "HIVE_HARNESS_VERSION";

/// The key of the hooks in a settings file.
pub const HOOKS: &str = "hooks";

/// The key of the status line in a settings file.
pub const STATUS_LINE: &str = "statusLine";

/// The words that end the command of Hive's status line, before the key of the profile.
pub const STATUS_WORDS: &str = " statusline --profile ";

/// The path on which the daemon takes the hooks of this harness.
const HOOK_PATH: &str = "/hooks/claude-code";

/// The seconds that the harness gives a hook of the form `http` before it cancels it, at every
/// point but the ends of a turn and of a session and an interrupt, which take [`TIMEOUT`]
/// (the module doc, The form `http`). It bounds the wait of the person for a
/// daemon that takes the connection and never answers, and for a connect that Windows refuses
/// only after its tries.
pub const HTTP_TIMEOUT: u32 = 1;

/// The address that a hook of the form `http` posts to, for the daemon at `port`.
pub fn hook_url(port: u16) -> String {
    format!("http://127.0.0.1:{port}{HOOK_PATH}")
}

/// What setup writes for one profile.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Entries {
    /// The binary that the hooks run, as an absolute path: the `command` of each hook.
    pub binary: String,
    /// The command of Hive's status line, as the shell of the harness reads it
    /// ([`status_line_command`]).
    pub status_line: String,
    /// The home of Hive that setup ran under, where it is not the default home: each hook names it
    /// after [`HOME_WORD`], as the status line does. `None` for the default home, which the hook
    /// finds where the harness sets no `HIVE_HOME`.
    pub home: Option<String>,
    /// How the hook reaches the daemon.
    pub form: Form,
}

/// How the hook reaches the daemon.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Form {
    /// A command hook that runs the binary: the default.
    Command,
    /// A hook of the type `http`, which the harness posts itself, at every point but the start of a
    /// session and the points that a rule can close, which stay the command (the module doc, The
    /// form `http`).
    Http {
        /// The address that the harness posts to ([`hook_url`]).
        url: String,
        /// The key of the daemon that admits the path of a hook alone, which each such hook names
        /// in its header `Authorization`.
        key: String,
    },
}

/// The record that setup keeps in Hive's home for one profile, and that undo reads.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Record {
    /// The file before setup, byte for byte, or `None` where there was no file.
    pub before: Option<Vec<u8>>,
    /// The file as setup left it.
    pub after: Vec<u8>,
    /// The value of the person's status line command before setup, as the bytes of its JSON
    /// string in the file, or `None` where the file had no status line and setup added one.
    pub chained: Option<Vec<u8>>,
    /// What setup made that was not there: the `hooks` object, and the list of each point.
    pub made: Made,
}

/// The containers that setup made, which undo takes out where they are empty again.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Made {
    /// Setup made the `hooks` object.
    pub hooks: bool,
    /// The points whose list setup made.
    pub points: Vec<String>,
}

/// What setup would write, before it writes it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Planned {
    /// The file as it will be.
    pub after: Vec<u8>,
    /// The record that undo will read.
    pub record: Record,
}

/// Why setup or undo leaves a file as it is.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum SetupError {
    /// The file is no JSON, as strict JSON reads: setup cannot add an entry without guessing.
    NotJson {
        /// The byte where the reading stopped.
        at: usize,
    },
    /// The file is JSON, but no object, so no entry can be added to it without guessing.
    NotAnObject,
    /// The file holds Hive's entries already: setup ran for this profile and was not undone, or
    /// someone wrote a hook of Hive into the file by hand.
    AlreadySet,
    /// The status line runs `hive statusline` in a form that setup does not write
    /// ([`whose::runs_hives_line`]): as the person's own command, which Hive's status line runs, it
    /// would start itself without end.
    Wrapped,
    /// `hooks`, the list of a point, or `statusLine` is of another type than the harness reads.
    Shape {
        /// The key, as `hooks.<point>` below `hooks`.
        key: String,
    },
    /// A key that setup reads stands twice in one object, and the harness reads only one of them.
    Twice {
        /// The key, as `hooks.<point>` below `hooks`.
        key: String,
    },
    /// Hive's entries are not in the file any more: undo found nothing that it can take out, and
    /// changes nothing.
    NotFound,
    /// One of Hive's entries was changed: undo cannot tell what of it is the person's, and changes
    /// nothing.
    Changed {
        /// Where it stands, as `hooks.<point>` or `statusLine`.
        key: String,
    },
}

impl fmt::Display for SetupError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotJson { at } => write!(
                f,
                "the file is not strict JSON (it stops reading at byte {at}), and setup does not guess"
            ),
            Self::NotAnObject => f.write_str("the file holds no JSON object"),
            Self::AlreadySet => f.write_str(
                "the file holds a hook or the status line of Hive already: run setup with --undo first",
            ),
            Self::Wrapped => f.write_str(
                "`statusLine` runs `hive statusline` in a form that setup does not write, and Hive's status line would start itself with it: take `statusLine` out, or write your own command there, and run setup again",
            ),
            Self::Shape { key } => write!(f, "`{key}` is of a type that the harness does not read"),
            Self::Twice { key } => write!(
                f,
                "`{key}` stands twice, and the harness reads only one of them"
            ),
            Self::NotFound => f.write_str("the file holds none of Hive's entries"),
            Self::Changed { key } => write!(
                f,
                "Hive's entry at `{key}` was changed: put it back as setup wrote it, or take it out by hand"
            ),
        }
    }
}

impl std::error::Error for SetupError {}

/// The key of a profile on a node: [`ProfileKey::derive`] of the node, this harness and the folder
/// of the profile as the file system of the node resolves it, through every link, and spelled by
/// the rules of its system (`hive_core::place`). The command resolves the folder; this function
/// only names the harness.
pub fn profile_key(node: NodeId, folder: &Folder) -> ProfileKey {
    ProfileKey::derive(node, &harness(), folder)
}

/// The shell in which the harness runs the command of a status line: `sh` on macOS and Linux, and
/// on Windows Git Bash, or PowerShell where Git Bash is not there (the page "Customize your status
/// line", <https://code.claude.com/docs/en/statusline>, "Windows configuration").
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Shell {
    /// `sh`, or Git Bash on Windows.
    Posix,
    /// PowerShell, on Windows where Git Bash is not there.
    PowerShell,
}

/// The command of Hive's status line for the binary at `binary`, its absolute path, the profile
/// `key` and the home `home` where setup names one ([`Entries::home`]), as the shell of the
/// harness reads it on `system`: `<binary> statusline --profile <key>`, and ` --home <home>` after
/// it where there is a home.
///
/// On Windows each path is written with forward slashes, which Git Bash and PowerShell both read,
/// where a backslash would be taken by Git Bash as an escape. A path of letters, digits and
/// `_ . / : -` alone stands bare, and reads alike in either shell, so where the binary lies in such
/// a folder the command does not depend on which shell the harness finds. Any other path is quoted
/// for `shell`: in single quotes for a POSIX shell, and in single quotes for PowerShell, after `&`
/// where it is the binary.
pub fn status_line_command(
    binary: &str,
    key: &ProfileKey,
    home: Option<&str>,
    system: System,
    shell: Shell,
) -> String {
    let mut command = format!(
        "{}{STATUS_WORDS}{}",
        shell_word(binary, system, shell, true),
        key.as_str()
    );
    if let Some(home) = home {
        command.push(' ');
        command.push_str(HOME_WORD);
        command.push(' ');
        command.push_str(&shell_word(home, system, shell, false));
    }
    command
}

/// A path as one word of a command line of `shell` on `system` ([`status_line_command`]): bare
/// where it is plain, and quoted otherwise. PowerShell runs a quoted program after `&`, so the
/// binary, `first`, is written after it there.
fn shell_word(path: &str, system: System, shell: Shell, first: bool) -> String {
    let path = if system == System::Windows {
        path.replace('\\', "/")
    } else {
        path.to_owned()
    };
    let plain = !path.starts_with('-')
        && !path.is_empty()
        && path
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"_./:-".contains(&byte));
    if plain {
        return path;
    }
    match shell {
        Shell::Posix => format!("'{}'", path.replace('\'', "'\\''")),
        Shell::PowerShell if first => format!("& '{}'", path.replace('\'', "''")),
        Shell::PowerShell => format!("'{}'", path.replace('\'', "''")),
    }
}

/// Where each of Hive's hooks of the type `http` in a settings file posts, and the value of its
/// header `Authorization`, the empty text where it has none: the address and the key that the file
/// names, whatever else it holds. `None` where the file does not read as JSON.
pub fn http_named(text: &[u8]) -> Option<std::collections::BTreeSet<(String, String)>> {
    let root: Value = serde_json::from_slice(text).ok()?;
    let mut named = std::collections::BTreeSet::new();
    let points = root.get(HOOKS).and_then(Value::as_object);
    let groups = points
        .into_iter()
        .flat_map(|points| points.values())
        .filter_map(Value::as_array)
        .flatten();
    let handlers = groups
        .filter_map(|group| group.get("hooks").and_then(Value::as_array))
        .flatten();
    for handler in handlers {
        if handler.get("type").and_then(Value::as_str) == Some("http")
            && is_hives_own_handler(handler, &[])
        {
            let text = |value: Option<&Value>| {
                value.and_then(Value::as_str).unwrap_or_default().to_owned()
            };
            named.insert((
                text(handler.get("url")),
                text(
                    handler
                        .get("headers")
                        .and_then(|headers| headers.get("Authorization")),
                ),
            ));
        }
    }
    Some(named)
}

/// The points that a rule can close ([`HookPoint::closable`]) at which a settings file holds one of
/// Hive's hooks of the type `http`, as a setup of the form `http` wrote them before such points
/// stayed the command. A hook of that type whose daemon is down lets the call go on, so setup
/// writes such a profile again. `None` where the file does not read as JSON. It takes the wide look
/// ([`is_hive_handler`]), for a caller that says where a rule closes nothing.
pub fn http_closable(text: &[u8]) -> Option<std::collections::BTreeSet<HookPoint>> {
    closable_of(text, is_hive_handler)
}

/// [`http_closable`] for the hooks that are Hive's own, which setup writes again.
pub fn own_http_closable(text: &[u8]) -> Option<std::collections::BTreeSet<HookPoint>> {
    closable_of(text, |handler| is_hives_own_handler(handler, &[]))
}

/// The points that a rule can close at which the file holds a hook of the type `http` that `ours`
/// takes.
fn closable_of(
    text: &[u8],
    ours: impl Fn(&Value) -> bool,
) -> Option<std::collections::BTreeSet<HookPoint>> {
    let root: Value = serde_json::from_slice(text).ok()?;
    let mut closable = std::collections::BTreeSet::new();
    let points = root.get(HOOKS).and_then(Value::as_object);
    for (name, groups) in points.into_iter().flatten() {
        let Some(point) = HookPoint::named(name).filter(|point| point.closable()) else {
            continue;
        };
        let mut handlers = groups
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|group| group.get("hooks").and_then(Value::as_array))
            .flatten();
        if handlers.any(|handler| {
            handler.get("type").and_then(Value::as_str) == Some("http") && ours(handler)
        }) {
            closable.insert(point);
        }
    }
    Some(closable)
}

/// Whether a group of a point's list holds a handler of Hive's.
fn holds_hive_handler(group: &Value, programs: &[&str]) -> bool {
    group
        .get("hooks")
        .and_then(Value::as_array)
        .is_some_and(|handlers| {
            handlers
                .iter()
                .any(|handler| is_hives_own_handler(handler, programs))
        })
}

/// The handler that setup writes at a point.
fn handler(point: HookPoint, entries: &Entries) -> Write {
    let text = |text: &str| Write::String(text.to_owned());
    let mut members = match &entries.form {
        Form::Http { url, key } if point != HookPoint::SessionStart && !point.closable() => {
            let mut members = vec![
                ("type".to_owned(), text("http")),
                ("url".to_owned(), text(url)),
                (
                    "headers".to_owned(),
                    Write::Object(vec![(
                        "Authorization".to_owned(),
                        text(&format!("Bearer {key}")),
                    )]),
                ),
            ];
            let timeout = if point.waits() { TIMEOUT } else { HTTP_TIMEOUT };
            members.push(("timeout".to_owned(), Write::Plain(timeout.to_string())));
            return Write::Object(members);
        }
        Form::Command | Form::Http { .. } => {
            let mut args: Vec<Write> = HOOK_ARGS.iter().map(|word| text(word)).collect();
            if let Some(home) = &entries.home {
                args.extend([text(HOME_WORD), text(home)]);
            }
            let mut members = vec![
                ("type".to_owned(), text("command")),
                ("command".to_owned(), text(&entries.binary)),
                ("args".to_owned(), Write::Array(args)),
            ];
            if !point.waits() {
                members.push(("async".to_owned(), Write::Plain("true".to_owned())));
            }
            members
        }
    };
    members.push(("timeout".to_owned(), Write::Plain(TIMEOUT.to_string())));
    Write::Object(members)
}

/// The group that setup adds to the list of a point: one handler, and no matcher.
pub fn group(point: HookPoint, entries: &Entries) -> Write {
    Write::Object(vec![(
        "hooks".to_owned(),
        Write::Array(vec![handler(point, entries)]),
    )])
}

/// The status line that setup adds where the file has none.
fn status_line(entries: &Entries) -> Write {
    Write::Object(vec![
        ("type".to_owned(), Write::String("command".to_owned())),
        (
            "command".to_owned(),
            Write::String(entries.status_line.clone()),
        ),
    ])
}

/// A change of a text: the bytes of a span, written as others.
type Edit = (Range<usize>, Vec<u8>);

/// The text with each edit made. The edits do not overlap.
fn edited(text: &[u8], mut edits: Vec<Edit>) -> Vec<u8> {
    edits.sort_by_key(|(span, _)| (span.start, span.end));
    let mut out = Vec::with_capacity(text.len());
    let mut at = 0;
    for (span, with) in edits {
        out.extend_from_slice(&text[at..span.start]);
        out.extend_from_slice(&with);
        at = span.end;
    }
    out.extend_from_slice(&text[at..]);
    out
}

/// The span of each item of a container: of each member, from its key to the end of its value, or
/// of each value of an array.
fn item_spans(container: &Spanned) -> Vec<Range<usize>> {
    match &container.value {
        json::Shape::Object(members) => members.iter().map(|member| member.span.clone()).collect(),
        json::Shape::Array(items) => items.iter().map(|item| item.span.clone()).collect(),
        _ => Vec::new(),
    }
}

/// The edit that adds items at the end of a container, in the layout of its last item.
///
/// After a last item that starts a line of its own, each new item starts a line of its own at the
/// same indentation, after a comma. After a last item on the line of the item or the bracket
/// before it, each new item follows on the same line, after a comma and the white space that
/// stands before the last item. In an empty container the items replace the white space between
/// the brackets: one to a line, a step deeper than the line of the opening bracket, where the file
/// breaks its lines, and on the line of the brackets where it does not. Undo takes each new item
/// out with the comma and the white space before it, and puts the white space of an empty container
/// back from the file before setup.
fn append(text: &[u8], style: &Style, container: &Spanned, new: &[(Option<&str>, Write)]) -> Edit {
    let spans = item_spans(container);
    let pretty = |base: &str| {
        let mut out = String::new();
        for (index, (key, value)) in new.iter().enumerate() {
            if index > 0 || !spans.is_empty() {
                out.push(',');
            }
            out.push_str(style.newline);
            out.push_str(base);
            if let Some(key) = key {
                out.push_str(&json::quote(key));
                out.push_str(": ");
            }
            out.push_str(&value.render(style, base));
        }
        out
    };
    let inline = |gap: &str, spaced: bool| {
        let one = Style {
            lines: false,
            ..style.clone()
        };
        let mut out = String::new();
        for (index, (key, value)) in new.iter().enumerate() {
            if index > 0 || !spans.is_empty() {
                out.push(',');
                out.push_str(gap);
            }
            if let Some(key) = key {
                out.push_str(&json::quote(key));
                out.push_str(if spaced { ": " } else { ":" });
            }
            let rendered = value.render(&one, "");
            out.push_str(&if spaced {
                spaced_out(&rendered)
            } else {
                rendered
            });
        }
        out
    };
    let Some(last) = spans.last() else {
        let open = container.span.start + 1;
        let close = container.span.end - 1;
        let base =
            String::from_utf8_lossy(json::line_indent(text, container.span.start)).into_owned();
        let inner = if style.lines {
            let mut inner = pretty(&format!("{base}{}", style.indent));
            inner.push_str(style.newline);
            inner.push_str(&base);
            inner
        } else {
            inline("", false)
        };
        return (open..close, inner.into_bytes());
    };
    let before_last = match spans.len() {
        1 => container.span.start + 1,
        many => {
            let previous_end = spans[many - 2].end;
            // The comma between the two, which the reading found.
            previous_end
                + text[previous_end..last.start]
                    .iter()
                    .position(|&byte| byte == b',')
                    .map_or(0, |comma| comma + 1)
        }
    };
    let gap = &text[before_last..last.start];
    let inserted = if gap.contains(&b'\n') {
        pretty(&String::from_utf8_lossy(json::line_indent(
            text, last.start,
        )))
    } else if spans.len() == 1 {
        inline(if style.lines { " " } else { "" }, style.lines)
    } else {
        inline(&String::from_utf8_lossy(gap), style.lines)
    };
    (last.end..last.end, inserted.into_bytes())
}

/// A text of JSON on one line, with a space after each colon and comma that stands outside a
/// string, as a person writes a list on one line of a file that breaks its other lines.
fn spaced_out(compact: &str) -> String {
    let mut out = String::with_capacity(compact.len() + compact.len() / 4);
    let mut in_string = false;
    let mut escaped = false;
    for c in compact.chars() {
        out.push(c);
        if in_string {
            match c {
                _ if escaped => escaped = false,
                '\\' => escaped = true,
                '"' => in_string = false,
                _ => {}
            }
        } else {
            match c {
                '"' => in_string = true,
                ':' | ',' => out.push(' '),
                _ => {}
            }
        }
    }
    out
}

/// The members of an object that have a key, where it has one at most.
fn one<'a>(
    object: &'a Spanned,
    key: &'a str,
    path: &str,
) -> Result<Option<&'a Member>, SetupError> {
    let mut named = object.named(key);
    let first = named.next();
    if named.next().is_some() {
        return Err(SetupError::Twice {
            key: path.to_owned(),
        });
    }
    Ok(first)
}

/// Reads a file as the object of a settings file.
fn object(text: &[u8]) -> Result<Spanned, SetupError> {
    let root = json::read(text).map_err(|why| SetupError::NotJson { at: why.at })?;
    if root.members().is_none() {
        return Err(SetupError::NotAnObject);
    }
    Ok(root)
}

/// Whether a settings file holds a hook or the status line of Hive, where Hive's program may also be
/// one of `programs`. A file that does not read holds none.
pub fn holds_entries(text: &[u8], programs: &[&str]) -> bool {
    object(text).is_ok_and(|root| already_set(text, &root, programs))
}

/// Whether the file holds a hook or the status line of Hive already, anywhere that the harness
/// reads one.
fn already_set(text: &[u8], root: &Spanned, programs: &[&str]) -> bool {
    let hooked = root.named(HOOKS).any(|hooks| {
        hooks
            .value
            .members()
            .unwrap_or_default()
            .iter()
            .any(|point| {
                point.value.items().unwrap_or_default().iter().any(|group| {
                    json::value_at(text, &group.span)
                        .is_some_and(|group| holds_hive_handler(&group, programs))
                })
            })
    });
    let status = root.named(STATUS_LINE).any(|status| {
        status.value.named("command").any(|command| {
            command
                .value
                .text()
                .is_some_and(|line| is_hives_own_status_line(line, programs))
        })
    });
    hooked || status
}

/// Plans setup on the bytes of the file, or on no file. A file of white space alone is read as an
/// empty object, and its bytes are kept as the bytes before.
pub fn plan(before: Option<&[u8]>, entries: &Entries) -> Result<Planned, SetupError> {
    let blank = before.is_none_or(|text| text.iter().all(u8::is_ascii_whitespace));
    if blank {
        let style = Style {
            indent: "  ".to_owned(),
            newline: "\n",
            lines: true,
        };
        let fresh = Write::Object(vec![
            (HOOKS.to_owned(), hooks_object(entries)),
            (STATUS_LINE.to_owned(), status_line(entries)),
        ]);
        let mut after = fresh.render(&style, "");
        after.push_str(style.newline);
        let after = after.into_bytes();
        return Ok(Planned {
            after: after.clone(),
            record: Record {
                before: before.map(<[u8]>::to_vec),
                after,
                chained: None,
                made: Made {
                    hooks: true,
                    points: HookPoint::READ
                        .iter()
                        .map(|point| point.name().to_owned())
                        .collect(),
                },
            },
        });
    }
    let text = before.unwrap_or_default();
    let root = object(text)?;
    let style = json::style(text);
    let programs = [entries.binary.as_str()];
    if already_set(text, &root, &programs) {
        return Err(SetupError::AlreadySet);
    }
    let mut edits = Vec::new();
    let mut made = Made::default();
    let mut chained = None;
    let mut at_root: Vec<(Option<&str>, Write)> = Vec::new();
    match one(&root, HOOKS, HOOKS)? {
        None => {
            made.hooks = true;
            made.points = HookPoint::READ
                .iter()
                .map(|point| point.name().to_owned())
                .collect();
            at_root.push((Some(HOOKS), hooks_object(entries)));
        }
        Some(hooks) if hooks.value.members().is_some() => {
            let mut new_points = Vec::new();
            for point in HookPoint::READ {
                let path = format!("{HOOKS}.{}", point.name());
                match one(&hooks.value, point.name(), &path)? {
                    None => {
                        made.points.push(point.name().to_owned());
                        new_points.push((
                            Some(point.name()),
                            Write::Array(vec![group(*point, entries)]),
                        ));
                    }
                    Some(list) if list.value.items().is_some() => edits.push(append(
                        text,
                        &style,
                        &list.value,
                        &[(None, group(*point, entries))],
                    )),
                    Some(_) => return Err(SetupError::Shape { key: path }),
                }
            }
            if !new_points.is_empty() {
                edits.push(append(text, &style, &hooks.value, &new_points));
            }
        }
        Some(_) => {
            return Err(SetupError::Shape {
                key: HOOKS.to_owned(),
            });
        }
    }
    match one(&root, STATUS_LINE, STATUS_LINE)? {
        None => at_root.push((Some(STATUS_LINE), status_line(entries))),
        Some(status) => {
            let commands: Vec<&Member> = status.value.named("command").collect();
            match commands.as_slice() {
                [command]
                    if command.value.text().is_some_and(|line| {
                        whose::runs_hives_line(line, &programs)
                            || whose::names_profile(line, &entries.status_line)
                    }) =>
                {
                    return Err(SetupError::Wrapped);
                }
                [command] if command.value.text().is_some() => {
                    chained = Some(text[command.value.span.clone()].to_vec());
                    edits.push((
                        command.value.span.clone(),
                        json::quote(&entries.status_line).into_bytes(),
                    ));
                }
                _ => {
                    return Err(SetupError::Shape {
                        key: STATUS_LINE.to_owned(),
                    });
                }
            }
        }
    }
    if !at_root.is_empty() {
        edits.push(append(text, &style, &root, &at_root));
    }
    let after = edited(text, edits);
    Ok(Planned {
        after: after.clone(),
        record: Record {
            before: Some(text.to_vec()),
            after,
            chained,
            made,
        },
    })
}

/// The `hooks` object that setup writes where the file has none: a list of one group for each
/// point.
fn hooks_object(entries: &Entries) -> Write {
    Write::Object(
        HookPoint::READ
            .iter()
            .map(|point| {
                (
                    point.name().to_owned(),
                    Write::Array(vec![group(*point, entries)]),
                )
            })
            .collect(),
    )
}

/// What setup wrote, read from the file as setup left it: the value of each group of Hive's, by
/// its point, and the command of Hive's status line.
struct Ours {
    groups: Vec<(String, Value)>,
    status: Option<String>,
}

impl Ours {
    fn of(after: &[u8], programs: &[&str]) -> Result<Self, SetupError> {
        let root = object(after)?;
        let mut groups = Vec::new();
        for hooks in root.named(HOOKS) {
            for point in hooks.value.members().unwrap_or_default() {
                for item in point.value.items().unwrap_or_default() {
                    if let Some(value) = json::value_at(after, &item.span)
                        && holds_hive_handler(&value, programs)
                    {
                        groups.push((point.key.clone(), value));
                    }
                }
            }
        }
        let status = root
            .named(STATUS_LINE)
            .flat_map(|status| status.value.named("command"))
            .find_map(|command| command.value.text().map(str::to_owned));
        Ok(Self { groups, status })
    }

    fn is_ours(&self, point: &str, group: &Value) -> bool {
        self.groups
            .iter()
            .any(|(ours, value)| ours == point && value == group)
    }
}

/// The white space between the brackets of a container of the file before setup, where that
/// container is there, empty: the root object for no key, `hooks` for one, the list of a point for
/// two.
fn inner_before(before: Option<&[u8]>, path: &[&str]) -> Option<Vec<u8>> {
    let text = before?;
    let mut container = json::read(text).ok()?;
    for key in path {
        let named: Vec<&Member> = container.named(key).collect();
        let [member] = named.as_slice() else {
            return None;
        };
        let next = member.value.clone();
        container = next;
    }
    let empty = match &container.value {
        json::Shape::Object(members) => members.is_empty(),
        json::Shape::Array(items) => items.is_empty(),
        _ => false,
    };
    empty.then(|| text[container.span.start + 1..container.span.end - 1].to_vec())
}

/// The edits that take items out of a container, each with the comma and the white space that
/// separate it from the item before it, or, for items at the start, from the item after them. Where
/// every item goes, the space between the brackets becomes `inner`.
fn take_out(container: &Spanned, gone: &[usize], inner: Option<Vec<u8>>) -> Vec<Edit> {
    let spans = item_spans(container);
    if gone.len() == spans.len() {
        return vec![(
            container.span.start + 1..container.span.end - 1,
            inner.unwrap_or_default(),
        )];
    }
    let first_kept = (0..spans.len())
        .find(|index| !gone.contains(index))
        .unwrap_or(spans.len());
    let mut edits: Vec<Edit> = gone
        .iter()
        .filter(|&&index| index > first_kept)
        .map(|&index| (spans[index - 1].end..spans[index].end, Vec::new()))
        .collect();
    if first_kept > 0 {
        edits.push((spans[0].start..spans[first_kept].start, Vec::new()));
    }
    edits
}

/// The file after undo, from the file as it is now and the record: the bytes from before setup
/// where the file is as setup left it, and otherwise the file now without Hive's entries. `None`
/// means that the file should not be there, because there was none before setup and the file is
/// as setup left it.
pub fn undo(now: &[u8], record: &Record) -> Result<Option<Vec<u8>>, SetupError> {
    if now == record.after.as_slice() {
        return Ok(record.before.clone());
    }
    let programs = record.programs();
    let programs: Vec<&str> = programs.iter().map(String::as_str).collect();
    let ours = Ours::of(&record.after, &programs)?;
    let root = object(now)?;
    let root_members = root.members().unwrap_or_default();
    let mut edits = Vec::new();
    let mut found = false;
    let mut root_gone = Vec::new();
    if let Some(hooks) = one(&root, HOOKS, HOOKS)? {
        let taken = hooks_taken_out(
            now,
            &hooks.value,
            &|point, group| ours.is_ours(point, group),
            &programs,
            &record.made,
            record.before.as_deref(),
        )?;
        found |= taken.found;
        if taken.whole {
            root_gone.push(
                root_members
                    .iter()
                    .position(|member| member.span == hooks.span)
                    .unwrap_or_default(),
            );
        } else {
            edits.extend(taken.edits);
        }
    }
    if let Some(status) = one(&root, STATUS_LINE, STATUS_LINE)? {
        let commands: Vec<&Member> = status.value.named("command").collect();
        let stands = matches!(commands.as_slice(), [command]
            if command.value.text().is_some() && command.value.text() == ours.status.as_deref());
        if stands {
            found = true;
            match &record.chained {
                Some(bytes) => edits.push((commands[0].value.span.clone(), bytes.clone())),
                None => root_gone.push(
                    root_members
                        .iter()
                        .position(|member| member.span == status.span)
                        .unwrap_or_default(),
                ),
            }
        } else if commands.iter().any(|command| {
            command.value.text().is_some_and(|line| {
                // Also with something of the person's around it: their own command is in the
                // record alone, which goes with undo.
                whose::runs_hives_line(line, &programs)
                    || ours
                        .status
                        .as_deref()
                        .is_some_and(|own| whose::names_profile(line, own))
            })
        }) {
            return Err(SetupError::Changed {
                key: STATUS_LINE.to_owned(),
            });
        }
    }
    if !found {
        return Err(SetupError::NotFound);
    }
    if !root_gone.is_empty() {
        root_gone.sort_unstable();
        edits.extend(take_out(
            &root,
            &root_gone,
            inner_before(record.before.as_deref(), &[]),
        ));
    }
    Ok(Some(edited(now, edits)))
}

/// What undo takes out of the `hooks` object of the file.
struct Taken {
    /// The edits inside the object.
    edits: Vec<Edit>,
    /// Whether any of Hive's groups stands in it.
    found: bool,
    /// Whether the object goes whole: setup made it, and every list in it goes.
    whole: bool,
}

/// Hive's groups taken out of the `hooks` object of the file: each group that `ours` holds to be
/// one that setup wrote at its point. A list that setup made (`made`) goes where nothing else is
/// left in it, and the object goes where setup made it and every list in it goes; the white space
/// of a container that goes empty is that of the file `before` setup. A group that holds a handler
/// of Hive's and is not one that setup wrote, or a handler of Hive's where the harness reads no
/// list, is a change that undo does not guess at.
fn hooks_taken_out(
    now: &[u8],
    hooks: &Spanned,
    ours: &dyn Fn(&str, &Value) -> bool,
    programs: &[&str],
    made: &Made,
    before: Option<&[u8]>,
) -> Result<Taken, SetupError> {
    let mut taken = Taken {
        edits: Vec::new(),
        found: false,
        whole: false,
    };
    let Some(points) = hooks.members() else {
        return match json::value_at(now, &hooks.span) {
            Some(value) if contains_hive(&value, programs) => Err(SetupError::Changed {
                key: HOOKS.to_owned(),
            }),
            _ => Ok(taken),
        };
    };
    let mut points_gone = Vec::new();
    for (index, point) in points.iter().enumerate() {
        let path = format!("{HOOKS}.{}", point.key);
        let Some(items) = point.value.items() else {
            if json::value_at(now, &point.value.span)
                .is_some_and(|value| contains_hive(&value, programs))
            {
                return Err(SetupError::Changed { key: path });
            }
            continue;
        };
        let mut gone = Vec::new();
        for (item_index, item) in items.iter().enumerate() {
            let Some(value) = json::value_at(now, &item.span) else {
                continue;
            };
            if ours(&point.key, &value) {
                gone.push(item_index);
            } else if contains_hive(&value, programs) {
                return Err(SetupError::Changed { key: path });
            }
        }
        if gone.is_empty() {
            continue;
        }
        taken.found = true;
        if gone.len() == items.len() && made.points.contains(&point.key) {
            points_gone.push(index);
        } else {
            taken.edits.extend(take_out(
                &point.value,
                &gone,
                inner_before(before, &[HOOKS, &point.key]),
            ));
        }
    }
    if !points_gone.is_empty() && points_gone.len() == points.len() && made.hooks {
        taken.whole = true;
    } else if !points_gone.is_empty() {
        taken.edits.extend(take_out(
            hooks,
            &points_gone,
            inner_before(before, &[HOOKS]),
        ));
    }
    Ok(taken)
}

/// What undo without a record does to a file ([`undo_unrecorded`]).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Unrecorded {
    /// The file without Hive's groups, or `None` where it holds none of them.
    pub after: Option<Vec<u8>>,
    /// The command of Hive's status line where one stands in the file: undo leaves it, since the
    /// person's command was in the record alone.
    pub status_line: Option<String>,
}

/// Undo without a record (the module doc): the file without each group that holds Hive's handlers
/// and nothing else, every list and object around it left, and the command of Hive's status line
/// where it still stands. A group that holds a handler of Hive's beside another member or handler
/// was changed, and undo changes nothing ([`SetupError::Changed`]); a file with none of Hive's
/// entries is [`SetupError::NotFound`]. Hive's program may also be one of `programs`: the binary that
/// runs undo, whatever its name.
pub fn undo_unrecorded(now: &[u8], programs: &[&str]) -> Result<Unrecorded, SetupError> {
    let root = object(now)?;
    let alone = |_: &str, group: &Value| {
        group.as_object().is_some_and(|members| members.len() == 1)
            && group
                .get("hooks")
                .and_then(Value::as_array)
                .is_some_and(|handlers| {
                    !handlers.is_empty()
                        && handlers
                            .iter()
                            .all(|handler| is_hives_own_handler(handler, programs))
                })
    };
    let after = match one(&root, HOOKS, HOOKS)? {
        Some(hooks) => {
            let taken =
                hooks_taken_out(now, &hooks.value, &alone, programs, &Made::default(), None)?;
            taken.found.then(|| edited(now, taken.edits))
        }
        None => None,
    };
    let status_line = match one(&root, STATUS_LINE, STATUS_LINE)? {
        Some(status) => status
            .value
            .named("command")
            .filter_map(|command| command.value.text())
            .find(|command| is_hives_own_status_line(command, programs))
            .map(str::to_owned),
        None => None,
    };
    if after.is_none() && status_line.is_none() {
        return Err(SetupError::NotFound);
    }
    Ok(Unrecorded { after, status_line })
}

/// Whether a value holds a handler of Hive's anywhere in it.
fn contains_hive(value: &Value, programs: &[&str]) -> bool {
    match value {
        Value::Object(members) => {
            is_hives_own_handler(value, programs)
                || members.values().any(|value| contains_hive(value, programs))
        }
        Value::Array(items) => items.iter().any(|value| contains_hive(value, programs)),
        _ => false,
    }
}

/// The person's status line command from the record, as text: what Hive's status line runs, and
/// what undo puts back. `None` where the file had no status line before setup.
pub fn chained_command(record: &Record) -> Option<String> {
    let bytes = record.chained.as_deref()?;
    json::read(bytes).ok()?.text().map(str::to_owned)
}

/// A unified diff of two files, for the dry run, with the path that it names: the lines that
/// differ, with three lines around each change. A file that ends without a line end says so after
/// its last line, as `diff` does.
pub fn diff(path: &str, before: &[u8], after: &[u8]) -> String {
    let old = lines(before);
    let new = lines(after);
    let mut out = format!("--- {path}\n+++ {path}\n");
    for hunk in hunks(&script(&old, &new), CONTEXT) {
        let (old_start, old_count, new_start, new_count) = hunk.counts();
        out.push_str(&format!(
            "@@ -{} +{} @@\n",
            range(old_start, old_count),
            range(new_start, new_count)
        ));
        for &(op, index) in &hunk.ops {
            let (mark, line) = match op {
                Op::Same => (' ', &old[index]),
                Op::Gone => ('-', &old[index]),
                Op::Added => ('+', &new[index]),
            };
            out.push(mark);
            out.push_str(&String::from_utf8_lossy(line.text));
            out.push('\n');
            if !line.ended {
                out.push_str("\\ No newline at end of file\n");
            }
        }
    }
    out
}

/// The lines of context around each change of a diff.
const CONTEXT: usize = 3;

/// The most cells of the table that a diff compares its lines in: past it, the diff names every
/// line of the one file gone and every line of the other added.
const TABLE_MOST: usize = 4_000_000;

/// One line of a file: its text without its line end, and whether a line end followed it.
struct Line<'a> {
    text: &'a [u8],
    ended: bool,
}

impl PartialEq for Line<'_> {
    fn eq(&self, other: &Self) -> bool {
        self.text == other.text && self.ended == other.ended
    }
}

fn lines(text: &[u8]) -> Vec<Line<'_>> {
    let mut lines = Vec::new();
    let mut rest = text;
    while !rest.is_empty() {
        match rest.iter().position(|&byte| byte == b'\n') {
            Some(at) => {
                let line = &rest[..at];
                lines.push(Line {
                    text: line.strip_suffix(b"\r").unwrap_or(line),
                    ended: true,
                });
                rest = &rest[at + 1..];
            }
            None => {
                lines.push(Line {
                    text: rest,
                    ended: false,
                });
                rest = &[];
            }
        }
    }
    lines
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Op {
    Same,
    Gone,
    Added,
}

/// The steps from the old lines to the new: each line of either, in order, with the index of the
/// line in its own file.
fn script(old: &[Line<'_>], new: &[Line<'_>]) -> Vec<(Op, usize)> {
    let (n, m) = (old.len(), new.len());
    if n.saturating_mul(m) > TABLE_MOST {
        return (0..n)
            .map(|index| (Op::Gone, index))
            .chain((0..m).map(|index| (Op::Added, index)))
            .collect();
    }
    // The length of the longest common run of lines of each two tails.
    let mut table = vec![0u32; (n + 1) * (m + 1)];
    let cell = |i: usize, j: usize| i * (m + 1) + j;
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            table[cell(i, j)] = if old[i] == new[j] {
                table[cell(i + 1, j + 1)] + 1
            } else {
                table[cell(i + 1, j)].max(table[cell(i, j + 1)])
            };
        }
    }
    let (mut i, mut j) = (0, 0);
    let mut steps = Vec::with_capacity(n + m);
    while i < n || j < m {
        if i < n && j < m && old[i] == new[j] {
            steps.push((Op::Same, i));
            i += 1;
            j += 1;
        } else if i < n && (j == m || table[cell(i + 1, j)] >= table[cell(i, j + 1)]) {
            // A line gone comes before a line added in its place, as `diff` writes them.
            steps.push((Op::Gone, i));
            i += 1;
        } else {
            steps.push((Op::Added, j));
            j += 1;
        }
    }
    steps
}

/// A hunk of a diff: its steps, and the line of each file before its first step.
struct Hunk {
    ops: Vec<(Op, usize)>,
    old_from: usize,
    new_from: usize,
}

impl Hunk {
    fn counts(&self) -> (usize, usize, usize, usize) {
        let old = self.ops.iter().filter(|(op, _)| *op != Op::Added).count();
        let new = self.ops.iter().filter(|(op, _)| *op != Op::Gone).count();
        (self.old_from, old, self.new_from, new)
    }
}

/// The range of a hunk in one file as a unified diff writes it: the first line counted from 1 and
/// the count, or the line before an empty range.
fn range(from: usize, count: usize) -> String {
    match count {
        0 => format!("{from},0"),
        1 => format!("{}", from + 1),
        _ => format!("{},{count}", from + 1),
    }
}

fn hunks(steps: &[(Op, usize)], context: usize) -> Vec<Hunk> {
    let changed: Vec<usize> = steps
        .iter()
        .enumerate()
        .filter(|(_, (op, _))| *op != Op::Same)
        .map(|(at, _)| at)
        .collect();
    let mut hunks = Vec::new();
    let mut at = 0;
    while at < changed.len() {
        let start = changed[at].saturating_sub(context);
        let mut end = changed[at];
        while at + 1 < changed.len() && changed[at + 1] <= end + 2 * context + 1 {
            at += 1;
            end = changed[at];
        }
        let end = (end + context + 1).min(steps.len());
        let old_from = steps[..start]
            .iter()
            .filter(|(op, _)| *op != Op::Added)
            .count();
        let new_from = steps[..start]
            .iter()
            .filter(|(op, _)| *op != Op::Gone)
            .count();
        hunks.push(Hunk {
            ops: steps[start..end].to_vec(),
            old_from,
            new_from,
        });
        at += 1;
    }
    hunks
}

#[cfg(test)]
mod tests;
