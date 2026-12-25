//! The one session that the selftest plays in the place of a harness, through the hooks and the
//! status line that setup wrote into the configuration folder of the prefix.
//!
//! The selftest ships no harness and no second program. It reads `settings.json` of that folder as
//! Claude Code reads it, as far as setup writes it in the form that the selftest asks for, the form
//! `command`: under `hooks`, for each point, the handlers of the type `command` in the exec form, a
//! program with `args`; under `statusLine`, its command; and `env`. It runs the handlers of each
//! point of [`POINTS`] in their order, each as a child of its own with the input of that point on
//! its standard input and the variables of `env` added, and it waits for each, so that the order in
//! which the daemon takes them is the order of the session. It runs the status line once, after
//! `SessionStart`, with an input of the status, through the shell that the harness would use where
//! it has no `args` ([`Shell::of`]).
//!
//! A handler that is not Hive's ([`hive_claude::setup::is_hive_handler`]), that is not in the exec
//! form, whose program is not the binary of the prefix, whose words are not those of Hive's hook,
//! whose `--home` names a home other than the prefix's, or whose `timeout` is 0, was not written
//! by the setup of the selftest: the session refuses it and runs nothing. So is a hook of the type
//! `http`, which setup writes in the form `http` alone, which the selftest does not ask for; a
//! status line that is not, word for word, the line that setup writes for the binary and the home
//! of the prefix ([`hive_claude::setup::status_line_command`]), in either shell's spelling, with
//! the key that it names; a status line in the exec form, which setup never writes; and a variable
//! of `env` that would take the place of one that the selftest gives its children
//! ([`process::PREFIX_VARS`]).
//!
//! **The inputs** have the keys of Claude Code's own, as the cases of the fake harness of the test
//! kit send them (`hive_testkit::fake::claude::case`), with invented values: a session id that the
//! selftest draws, a folder `session` under `work` of the prefix that the selftest never makes as
//! the folder of the session ([`Played::cwd`]), a transcript path under `work` that no file has, a
//! prompt id, the model `claude-selftest`, and one tool call of `Bash` with the input `true`. The test
//! `the_inputs_of_the_session_have_the_keys_of_the_cases_of_the_kit` holds them to the kit, so that
//! a shape that the canary changes in the kit's cases changes here in the same change.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use hive_claude::setup::{
    HOME_WORD, HOOK_ARGS, STATUS_WORDS, Shell as Written, status_line_command,
};
use hive_core::clock::Clock;
use hive_core::id::ProfileKey;
use hive_core::place::System;
use serde_json::{Map, Value, json};

use super::process::{self, Child, Children, Ran};

/// The points that the session plays, in their order.
pub const POINTS: &[&str] = &[
    "SessionStart",
    "UserPromptSubmit",
    "PreToolUse",
    "PostToolUse",
    "Stop",
    "SessionEnd",
];

/// The point whose handler the check `hooks` calls a hundred times, each with a call of its own.
pub const TIMED_POINT: &str = "PostToolUse";

/// The bound of a handler that names none: the harness's own for a command, ten minutes, which the
/// bound of the check cuts.
pub const HANDLER_BOUND: Duration = Duration::from_secs(600);

/// The model that the inputs name.
pub const MODEL: &str = "claude-selftest";

/// The size of the context window that the inputs of the tool call and of the end of the turn
/// name.
pub const WINDOW: u64 = 200_000;

/// One handler of a point, as setup wrote it: a command in the exec form.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Handler {
    /// The program.
    pub program: PathBuf,
    /// Its words.
    pub args: Vec<String>,
    /// Whether the harness would wait for it. The session waits for every handler all the same.
    pub waits: bool,
    /// Its own bound, in seconds, where it names one.
    pub timeout: Option<u64>,
}

/// The status line, as setup wrote it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum StatusLine {
    /// A program with its words.
    Exec {
        /// The program.
        program: PathBuf,
        /// Its words.
        args: Vec<String>,
    },
    /// A line for a shell.
    Shell(String),
}

/// What the session reads of `settings.json`.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Settings {
    /// The handlers of each point of [`POINTS`], by its name, in their order.
    pub hooks: Vec<(String, Vec<Handler>)>,
    /// The status line, where there is one.
    pub status_line: Option<StatusLine>,
    /// The variables of `env`.
    pub env: Vec<(String, String)>,
}

/// Why the settings cannot be played.
#[derive(Debug)]
pub enum NotPlayable {
    /// The file does not read.
    Io(io::Error),
    /// The handler of a point, or the status line, did not start.
    Start {
        /// The point, or `statusLine`.
        point: String,
        /// Why.
        error: io::Error,
    },
    /// The file is no JSON, or a key has not the form of the harness.
    Form(String),
    /// A handler that the setup of the selftest did not write: not Hive's, not in the exec form,
    /// of the type `http`, or not the binary of the prefix.
    NotSetups {
        /// The point, or `statusLine`.
        point: String,
    },
    /// A point of [`POINTS`] that has no handler.
    NoHandler {
        /// The point.
        point: &'static str,
    },
}

impl std::fmt::Display for NotPlayable {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            NotPlayable::Io(error) => write!(out, "the settings: {error}"),
            NotPlayable::Start { point, error } => {
                write!(out, "the handler at {point} did not start: {error}")
            }
            NotPlayable::Form(why) => write!(out, "settings.json: {why}"),
            NotPlayable::NotSetups { point } => write!(
                out,
                "a handler at {point} that the setup of the selftest did not write"
            ),
            NotPlayable::NoHandler { point } => write!(out, "no handler at {point}"),
        }
    }
}

impl Settings {
    /// Reads `settings.json` of the configuration folder `harness`, holding each handler to the
    /// binary `program` and the home `home` of the prefix on `system`.
    pub fn read(
        harness: &Path,
        program: &Path,
        home: &Path,
        system: System,
    ) -> Result<Self, NotPlayable> {
        let text = std::fs::read(harness.join("settings.json")).map_err(NotPlayable::Io)?;
        let file: Value = serde_json::from_slice(&text)
            .map_err(|error| NotPlayable::Form(format!("no JSON: {error}")))?;
        Self::of(&file, program, home, system)
    }

    /// The settings of the value `file`, as [`Settings::read`] reads them.
    pub fn of(
        file: &Value,
        program: &Path,
        home: &Path,
        system: System,
    ) -> Result<Self, NotPlayable> {
        let form = |why: &str| NotPlayable::Form(why.to_owned());
        let file = file.as_object().ok_or_else(|| form("not an object"))?;
        let hooks = match file.get("hooks") {
            Some(Value::Object(hooks)) => hooks,
            Some(_) => return Err(form("hooks is not an object")),
            None => &Map::new(),
        };
        let mut read = Vec::new();
        for point in POINTS {
            let mut handlers = Vec::new();
            let groups = match hooks.get(*point) {
                Some(Value::Array(groups)) => groups.as_slice(),
                Some(_) => return Err(form(&format!("hooks.{point} is not a list"))),
                None => &[],
            };
            for group in groups {
                let Some(Value::Array(listed)) = group.get("hooks") else {
                    return Err(form(&format!("a group of hooks.{point} has no list hooks")));
                };
                for handler in listed {
                    handlers.push(handler_of(handler, program, home, system).ok_or_else(|| {
                        NotPlayable::NotSetups {
                            point: (*point).to_owned(),
                        }
                    })?);
                }
            }
            if handlers.is_empty() {
                return Err(NotPlayable::NoHandler { point });
            }
            read.push(((*point).to_owned(), handlers));
        }
        let status_line = match file.get("statusLine") {
            None => None,
            Some(status) => Some(status_line_of(status, program, home, system).ok_or_else(
                || NotPlayable::NotSetups {
                    point: "statusLine".to_owned(),
                },
            )?),
        };
        let env = match file.get("env") {
            None => Vec::new(),
            Some(Value::Object(vars)) => vars
                .iter()
                .map(|(name, value)| {
                    if process::PREFIX_VARS
                        .iter()
                        .any(|own| own.eq_ignore_ascii_case(name))
                    {
                        return Err(form(&format!(
                            "env.{name} would take the place of the prefix's own"
                        )));
                    }
                    value
                        .as_str()
                        .map(|value| (name.clone(), value.to_owned()))
                        .ok_or_else(|| form(&format!("env.{name} is not a string")))
                })
                .collect::<Result<_, _>>()?,
            Some(_) => return Err(form("env is not an object")),
        };
        Ok(Self {
            hooks: read,
            status_line,
            env,
        })
    }

    /// The handlers of `point`.
    pub fn handlers(&self, point: &str) -> &[Handler] {
        self.hooks
            .iter()
            .find(|(named, _)| named == point)
            .map_or(&[][..], |(_, handlers)| handlers.as_slice())
    }
}

/// A handler that the setup of the selftest wrote, or `None`.
fn handler_of(handler: &Value, program: &Path, home: &Path, system: System) -> Option<Handler> {
    if !hive_claude::setup::is_hive_handler(handler)
        || handler.get("type").and_then(Value::as_str) != Some("command")
    {
        return None;
    }
    let command = handler.get("command")?.as_str()?;
    let args = words(handler.get("args")?)?;
    if !same_path(Path::new(command), program, system) || !hook_words(&args, home, system) {
        return None;
    }
    let timeout = match handler.get("timeout") {
        None => None,
        Some(timeout) => Some(timeout.as_u64().filter(|seconds| *seconds > 0)?),
    };
    Some(Handler {
        program: program.to_path_buf(),
        args,
        waits: handler.get("async").and_then(Value::as_bool) != Some(true),
        timeout,
    })
}

/// Whether `args` are the words of Hive's hook: [`HOOK_ARGS`], and the home of the prefix after
/// [`HOME_WORD`] or no home.
fn hook_words(args: &[String], home: &Path, system: System) -> bool {
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    match words.strip_prefix(&HOOK_ARGS[..]) {
        Some([]) => true,
        Some([word, named]) => *word == HOME_WORD && same_path(Path::new(named), home, system),
        _ => false,
    }
}

/// The status line that setup wrote, or `None`: a command for the shell, without `args`, that is
/// the line of [`status_line_command`] for the binary `program`, the key that it names, and the
/// home `home` or none, in the spelling of either shell; without case on Windows.
fn status_line_of(
    status: &Value,
    program: &Path,
    home: &Path,
    system: System,
) -> Option<StatusLine> {
    if status.get("type").and_then(Value::as_str) != Some("command") || status.get("args").is_some()
    {
        return None;
    }
    let command = status.get("command")?.as_str()?;
    let line = command.trim_end();
    let (_, rest) = line.split_once(STATUS_WORDS)?;
    let key = rest.split_once(' ').map_or(rest, |(key, _)| key);
    let key = ProfileKey::try_from(key.to_owned()).ok()?;
    let (binary, home) = (program.to_str()?, home.to_str()?);
    let spelled = |line: &str| {
        if system == System::Windows {
            line.to_lowercase()
        } else {
            line.to_owned()
        }
    };
    let asked = spelled(line);
    [Written::Posix, Written::PowerShell]
        .into_iter()
        .flat_map(|shell| {
            [None, Some(home)].map(|home| status_line_command(binary, &key, home, system, shell))
        })
        .any(|written| spelled(&written) == asked)
        .then(|| StatusLine::Shell(command.to_owned()))
}

/// The words of a list of strings, or `None`.
fn words(value: &Value) -> Option<Vec<String>> {
    value
        .as_array()?
        .iter()
        .map(|word| word.as_str().map(str::to_owned))
        .collect()
}

/// Whether two absolute paths name one file or folder, as their words read: with either slash and
/// without case on Windows.
fn same_path(written: &Path, program: &Path, system: System) -> bool {
    let spelled = |path: &Path| {
        let read = path.to_string_lossy().into_owned();
        if system == System::Windows {
            read.replace('/', "\\").to_lowercase()
        } else {
            read
        }
    };
    written.is_absolute() && spelled(written) == spelled(program)
}

/// The invented values of one played session.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Played {
    /// The id of the session, drawn by the selftest.
    pub session: String,
    /// The folder of the session: `work` of the prefix.
    pub work: PathBuf,
}

/// The name of the folder of the session under `work`, which the selftest never makes.
pub const UNMADE: &str = "session";

impl Played {
    /// The folder of the session that the inputs name: [`UNMADE`] under `work`, which no folder
    /// is. The daemon searches for the checkout of a session only from a folder that stands
    /// (`daemon/defined.rs`, A checkout that a session starts in), so it reads no
    /// `.hive/project.toml` of a folder above the prefix, as it would from `work` itself.
    pub fn cwd(&self) -> String {
        self.work.join(UNMADE).display().to_string()
    }

    /// The transcript path that the inputs name, which no file has.
    pub fn transcript(&self) -> String {
        self.work
            .join(format!("{}.jsonl", self.session))
            .display()
            .to_string()
    }
}

/// The harness's own id of the tool call `call` of a session, as the inputs of its points name it.
pub fn tool_use(call: u32) -> String {
    format!("toolu_selftest_{call:06}")
}

/// The input of `point` in the session `played`; `call` names the tool call where the point has
/// one, as the hundred calls of `hooks` each name their own.
pub fn input(point: &str, played: &Played, call: u32) -> Value {
    let mut input = json!({
        "session_id": played.session,
        "transcript_path": played.transcript(),
        "cwd": played.cwd(),
        "hook_event_name": point,
    });
    let prompt = format!("{}-prompt", played.session);
    let tooled = json!({
        "prompt_id": prompt,
        "permission_mode": "default",
        "effort": {"level": "medium"},
        "model": MODEL,
        "context_window": {"context_window_size": WINDOW},
    });
    let call = json!({
        "tool_name": "Bash",
        "tool_input": {"command": "true", "description": "run true"},
        "tool_use_id": tool_use(call),
    });
    let extra = match point {
        "SessionStart" => vec![json!({"source": "startup"})],
        "UserPromptSubmit" => vec![json!({
            "prompt_id": prompt,
            "permission_mode": "default",
            "prompt": "run true",
        })],
        "PreToolUse" => vec![tooled, call],
        "PostToolUse" => vec![
            tooled,
            call,
            json!({
                "tool_response": {"stdout": "", "stderr": "", "interrupted": false, "isImage": false},
                "duration_ms": 1,
            }),
        ],
        "Stop" => vec![
            tooled,
            json!({
                "stop_hook_active": false,
                "last_assistant_message": "Done.",
                "background_tasks": [],
                "session_crons": [],
            }),
        ],
        "SessionEnd" => vec![json!({"prompt_id": prompt, "reason": "other"})],
        _ => Vec::new(),
    };
    if let Some(input) = input.as_object_mut() {
        for extra in extra.into_iter().filter_map(|extra| match extra {
            Value::Object(extra) => Some(extra),
            _ => None,
        }) {
            input.extend(extra);
        }
    }
    input
}

/// The input of the status line in the session `played`.
pub fn status_input(played: &Played) -> Value {
    let work = played.cwd();
    json!({
        "session_id": played.session,
        "transcript_path": played.transcript(),
        "cwd": work,
        "model": {"id": MODEL, "display_name": "Selftest"},
        "workspace": {"current_dir": work, "project_dir": work},
        "version": "0.0.0",
        "output_style": {"name": "default"},
        "cost": {"total_cost_usd": 0, "total_duration_ms": 0},
    })
}

/// The shell in which the harness runs a status line that has no `args`.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Shell {
    /// `sh -c`, or Git Bash on Windows.
    Posix(PathBuf),
    /// PowerShell, on Windows where Git Bash is not there.
    PowerShell(PathBuf),
}

impl Shell {
    /// The shell of a status line that setup wrote on `system`, with the variables `vars` of the
    /// children of the selftest, which setup ran with: off Windows `sh`; on Windows Git Bash where
    /// setup wrote the line for it, and PowerShell where it did not, by the one rule of setup
    /// (`crate::setup::claude::shell`): `CLAUDE_CODE_GIT_BASH_PATH` where it names a file,
    /// `git.exe` in a folder of the `PATH`, or `bash.exe` where Git for Windows installs itself.
    /// Where `git.exe` is the sign, the selftest runs the `bash.exe` of that Git ([`bash_beside`]);
    /// where none stands beside it, it runs the first place of it, which does not start, as the
    /// harness could not run the line either.
    pub fn of(system: System, vars: &BTreeMap<String, OsString>) -> Self {
        Self::by(system, vars, &|path| path.is_file())
    }

    /// [`Shell::of`], where `is_file` says which files there are.
    pub fn by(
        system: System,
        vars: &BTreeMap<String, OsString>,
        is_file: &dyn Fn(&Path) -> bool,
    ) -> Self {
        if system != System::Windows {
            return Shell::Posix(process::unix_program("sh"));
        }
        let var = |name: &str| {
            vars.iter()
                .find(|(key, _)| key.eq_ignore_ascii_case(name))
                .map(|(_, value)| value)
        };
        let named = var("CLAUDE_CODE_GIT_BASH_PATH").map(PathBuf::from);
        let beside_git: Vec<PathBuf> = var("PATH")
            .into_iter()
            .flat_map(|path| std::env::split_paths(path).collect::<Vec<_>>())
            .filter(|folder| is_file(&folder.join("git.exe")))
            .flat_map(|folder| bash_beside(&folder))
            .collect();
        let installed = ["ProgramFiles", "ProgramW6432", "LOCALAPPDATA"]
            .iter()
            .filter_map(|name| var(name))
            .flat_map(|root| {
                let root = PathBuf::from(root);
                [
                    root.join("Git").join("bin").join("bash.exe"),
                    root.join("Programs")
                        .join("Git")
                        .join("bin")
                        .join("bash.exe"),
                ]
            });
        named
            .into_iter()
            .chain(beside_git.iter().cloned())
            .chain(installed)
            .find(|path| is_file(path))
            .or_else(|| beside_git.first().cloned())
            .map_or_else(
                || {
                    Shell::PowerShell(process::system_program(
                        "WindowsPowerShell\\v1.0\\powershell.exe",
                    ))
                },
                Shell::Posix,
            )
    }

    /// The program and the words that run `line`.
    fn words(&self, line: &str) -> (PathBuf, Vec<OsString>) {
        match self {
            Shell::Posix(program) => (program.clone(), process::words(&["-c", line])),
            Shell::PowerShell(program) => (
                program.clone(),
                process::words(&["-NoProfile", "-NonInteractive", "-Command", line]),
            ),
        }
    }
}

/// Where `bash.exe` of Git for Windows stands for a `folder` that holds its `git.exe`: Git puts
/// `git.exe` in `cmd`, `bin` and `mingw64\bin` of its root, and `bash.exe` in `bin` of the root.
pub fn bash_beside(folder: &Path) -> Vec<PathBuf> {
    [folder.parent(), folder.parent().and_then(Path::parent)]
        .into_iter()
        .flatten()
        .map(|root| root.join("bin").join("bash.exe"))
        .collect()
}

/// What one run of a handler or of the status line gave.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Fired {
    /// The point, or `statusLine`.
    pub point: String,
    /// How it ran.
    pub ran: Ran,
}

/// Plays the session: every point of [`POINTS`] in order, each handler bounded by the less of its
/// own bound and `bound`, and the status line once, after `SessionStart`, through `shell` where it
/// has no `args`.
pub fn play(
    settings: &Settings,
    played: &Played,
    children: &Children,
    shell: &Shell,
    bound: Duration,
    clock: &dyn Clock,
) -> Result<Vec<Fired>, NotPlayable> {
    let vars = with_env(settings, children);
    let mut fired = Vec::new();
    for point in POINTS {
        fired.extend(fire_with(settings, played, &vars, point, 1, bound, clock)?);
        if *point == "SessionStart"
            && let Some(status) = &settings.status_line
        {
            let (program, args) = match status {
                StatusLine::Exec { program, args } => {
                    (program.clone(), args.iter().map(OsString::from).collect())
                }
                StatusLine::Shell(line) => shell.words(line),
            };
            let child = Child {
                program,
                args,
                folder: played.work.clone(),
                input: line(&status_input(played)),
                bound: HANDLER_BOUND.min(bound),
            };
            let ran = process::run(&child, &vars, clock).map_err(|error| NotPlayable::Start {
                point: "statusLine".to_owned(),
                error,
            })?;
            fired.push(Fired {
                point: "statusLine".to_owned(),
                ran,
            });
        }
    }
    Ok(fired)
}

/// Runs the handlers of `point` once, in their order, with the input of the call `call` of the
/// session `played`, each bounded by the less of its own bound and `bound`, and waits for each: one
/// point of the session, as the checks `hooks` and `restart` fire them one by one.
pub fn fire(
    settings: &Settings,
    played: &Played,
    children: &Children,
    point: &str,
    call: u32,
    bound: Duration,
    clock: &dyn Clock,
) -> Result<Vec<Fired>, NotPlayable> {
    let vars = with_env(settings, children);
    fire_with(settings, played, &vars, point, call, bound, clock)
}

/// The variables of the children with those of `env` of the settings added.
fn with_env(settings: &Settings, children: &Children) -> Children {
    let mut vars = children.clone();
    for (name, value) in &settings.env {
        vars.vars.insert(name.clone(), OsString::from(value));
    }
    vars
}

/// [`fire`] with the variables made.
fn fire_with(
    settings: &Settings,
    played: &Played,
    vars: &Children,
    point: &str,
    call: u32,
    bound: Duration,
    clock: &dyn Clock,
) -> Result<Vec<Fired>, NotPlayable> {
    let mut fired = Vec::new();
    for handler in settings.handlers(point) {
        let own = handler.timeout.map_or(HANDLER_BOUND, Duration::from_secs);
        let child = Child {
            program: handler.program.clone(),
            args: handler.args.iter().map(OsString::from).collect(),
            folder: played.work.clone(),
            input: line(&input(point, played, call)),
            bound: own.min(bound),
        };
        let ran = process::run(&child, vars, clock).map_err(|error| NotPlayable::Start {
            point: point.to_owned(),
            error,
        })?;
        fired.push(Fired {
            point: point.to_owned(),
            ran,
        });
    }
    Ok(fired)
}

/// A value as one line of JSON, as the harness writes an input.
fn line(value: &Value) -> Vec<u8> {
    let mut bytes = value.to_string().into_bytes();
    bytes.push(b'\n');
    bytes
}

#[cfg(test)]
mod tests;
