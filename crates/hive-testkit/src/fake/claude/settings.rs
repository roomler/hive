//! The settings file of the configuration folder of Claude Code, as far as the fake harness reads
//! it: its hooks, its status line and its variables.
//!
//! The harness reads `settings.json` in the folder that `CLAUDE_CONFIG_DIR` names, and in the
//! home folder of the person where that variable is not set. The fake reads it in the folder that
//! the variable names alone, and reads no settings where it is not set: no test of the kit reads
//! the configuration of the person who runs it. A folder without the file has no hooks, no status
//! line and no variables. Of the file it reads the keys `hooks`, `statusLine` and `env`, and leaves
//! every other key as the harness's own.
//!
//! # The settings of a start
//!
//! The flag `--settings` names one more file, which the harness joins to the others for that start
//! alone: its hooks run beside theirs, and its status line and its variables come before theirs
//! ([`Settings::join`]). A file that is missing or does not read refuses the start. A case plays it
//! whole (`play.rs`).
//!
//! A script takes its hook and its status line from the variables of the kit, and reads no
//! configuration folder. Where its start names such a file, the commands of the file run beside
//! that hook at each point that the script says, and before each tool call besides
//! ([`super::Asking`]). They run one after another, each with its own `timeout`
//! where it names one, and the session waits for the answer of each: a refusal stops the call, as
//! that of any hook does ([`Settings::waited`]). Of the file a script plays hooks that the harness
//! waits for and nothing else, so a file that holds more is refused there ([`Settings::only_waited`]),
//! and never passed over in silence.
//!
//! # Variables
//!
//! `env` holds variables, each name with a string, which the harness gives every process that it
//! starts, as the page "Claude Code settings" says. The fake gives them to every hook and to the
//! status line (`hooks.rs`), so that a test gives a hook a variable of its own there, as the
//! folder of a daemon of the test, which no variable of the process that runs the tests reaches.
//!
//! # Hooks
//!
//! `hooks` holds, under the name of each point, a list of groups: a `matcher` where the point has
//! one, and the list `hooks` of its handlers. A handler of the type `command` runs, and one of the
//! type `http` posts the input of its point; the fake runs no handler of another type
//! (`mcp_tool`, `prompt`, `agent`), and no handler that has an `if`, which it does not read.
//! `async` and `timeout` are read as the page "Hooks reference" of Claude Code says, and the rules
//! of how they run are in `hooks.rs`.
//!
//! A handler of the type `http` names its `url`, and where it has them `headers`, each name with a
//! string, `allowedEnvVars`, a list of the names of the variables that a header may name, and
//! `onFailure`, `"continue"` or `"block"`, as the section "HTTP hook fields" of that page says.
//! `async` is a field of a command alone there, and the fake waits for every handler of this type,
//! whatever its `async` says. The start, `SessionStart`, takes a handler of the type `command` or
//! `mcp_tool` alone, and `Setup` one of the type `command` alone, as the page says of each, so
//! the fake runs no handler of the type `http` at either.
//!
//! # Exec form and shell form
//!
//! A command runs as the section "Exec form and shell form" of that page says
//! ([`Command::launch`]). In the exec form, where it has `args`, the command is the program, which
//! starts with `args` and no shell, `${CLAUDE_PROJECT_DIR}` in each replaced by the folder of the
//! session. On Windows a `.cmd` or a `.bat` is no program that the harness can start so, and the
//! fake refuses one.
//!
//! In the shell form, where it has no `args`, the line goes as it stands to a shell, which splits
//! it, reads its variables, `CLAUDE_PROJECT_DIR` among them, and runs what it says: `sh -c` on
//! macOS and Linux, Git Bash on Windows, and PowerShell on Windows where Git Bash is not
//! installed. The field `shell` of a handler chooses: `bash` is `sh`, or Git Bash on Windows, and
//! `powershell` is PowerShell; the field is ignored in the exec form. In a line for PowerShell
//! the placeholder `${CLAUDE_PROJECT_DIR}` is written `${env:CLAUDE_PROJECT_DIR}`, which
//! PowerShell reads from its environment, as the section "Reference scripts by path in PowerShell
//! hooks" says. PowerShell ends with 1 where the last program that its line ran failed, whatever
//! its exit code, so the line ends with a new line of the fake's own, [`POWERSHELL_EXIT`], which
//! exits with the exit code of that program where the last statement of the line failed and the
//! code is set and not 0: a hook that exits with 2 is seen to exit with 2, which the harness reads
//! from a hook that PowerShell runs as it reads it from any, and a line whose last statement
//! succeeds exits with 0, whatever a program before it gave. The fake finds the shells as the harness does ([`Shells::find`]), and where the
//! shell that a command needs is not found, it refuses the command and names that shell.
//!
//! A matcher is read as the page says: none, `""` or `"*"` matches every value, a matcher of
//! letters, digits, `_`, `-`, spaces, `,` and `|` is a list of exact values, and any other is a
//! regular expression that may match anywhere in the value. For `StopFailure` the list takes
//! letters, digits, `_` and `|` alone. A point that has no matcher fires every group.
//!
//! # The status line
//!
//! `statusLine` holds the `type` `command`, its `command` and, where it has them, `args`, `padding`
//! and `refreshInterval`. The fake reads the command and its arguments, which run as those of a
//! handler that names no `shell`: the page "Customize your status line" names no such field.
//!
//! A file that does not read as JSON, or whose `hooks`, `statusLine` or `env` does not have that
//! form, is refused with the place that does not read, as the harness refuses a settings file that
//! it cannot take. A name of `env` that is empty or holds `=`, or a name or a value that holds the
//! character 0, is no variable that a system takes, and is refused as well.

use std::collections::BTreeMap;
use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};

use regex::Regex;
use serde_json::Value;

/// The variable that names the configuration folder of Claude Code.
pub const CONFIG_DIR: &str = "CLAUDE_CONFIG_DIR";

/// The name of the settings file in that folder.
pub const FILE: &str = "settings.json";

/// The placeholder of the folder of the session, which the harness puts in the place of its name
/// in a command and in each of its arguments.
pub const PROJECT_DIR: &str = "CLAUDE_PROJECT_DIR";

/// The variable with which the person names Git Bash to the harness on Windows.
pub const GIT_BASH: &str = "CLAUDE_CODE_GIT_BASH_PATH";

/// The names of a file that the harness takes from [`GIT_BASH`]: it ignores the variable where
/// the file has another name.
const GIT_BASH_NAMES: &[&str] = &["bash.exe", "sh.exe", "bash", "sh"];

/// The line with which a line for PowerShell ends: it exits with the exit code of the last program
/// that the line ran, where the last statement of the line failed and the code is set and not 0
/// (the module doc, Exec form and shell form). `$?` is read first, since a program that failed
/// before a statement that succeeded leaves its code in `$LASTEXITCODE`.
pub const POWERSHELL_EXIT: &str = "if (-not $? -and $LASTEXITCODE) { exit $LASTEXITCODE }";

/// A command that a hook runs in the play of a script: the program with its arguments, and its own
/// wait in milliseconds where it names one.
pub type Waited = (Vec<OsString>, Option<u64>);

/// The hooks, the status line and the variables of one settings file.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Settings {
    /// The groups of each point, by its name, each list in the order of the file.
    pub hooks: BTreeMap<String, Vec<Group>>,
    /// The command of the status line, where the file names one.
    pub status_line: Option<Command>,
    /// The variables of `env`, by their names, which every hook and the status line get.
    pub env: BTreeMap<String, String>,
}

/// One group of handlers of a point.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Group {
    /// The matcher, where the group has one.
    pub matcher: Option<String>,
    /// The handlers, in the order of the file.
    pub hooks: Vec<Handler>,
}

/// One handler of a group.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Handler {
    /// The command, for a handler of the type `command`.
    pub command: Option<Command>,
    /// The request, for a handler of the type `http`. A handler that has neither is of a type that
    /// the fake does not run.
    pub http: Option<Http>,
    /// Whether it runs in the background.
    pub background: bool,
    /// Its own timeout in milliseconds, where it names one.
    pub timeout_ms: Option<u64>,
    /// Whether it names an `if`, which the fake does not read: it does not run such a handler.
    pub conditional: bool,
}

/// A handler of the type `http`: where it posts the input of its point, and with which headers.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Http {
    /// The URL, as the file writes it.
    pub url: String,
    /// The headers, each name with its value as the file writes it, which may name variables
    /// (`hooks.rs`).
    pub headers: Vec<(String, String)>,
    /// The names of the variables that a header may name: `allowedEnvVars`.
    pub allowed: Vec<String>,
    /// Whether a failure blocks the action: `onFailure` `"block"`. The fake plays its case all the
    /// same, and its debug file says so (`hooks.rs`).
    pub blocks: bool,
}

/// A command of a handler or of the status line.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Command {
    /// The command: the program in the exec form, the whole line in the shell form.
    pub command: String,
    /// The arguments, in the exec form alone.
    pub args: Option<Vec<String>>,
    /// The shell that a handler names in its field `shell`, where it names one. The status line
    /// names none.
    pub shell: Option<Shell>,
}

/// A shell that the field `shell` of a handler names.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Shell {
    /// `bash`: `sh` on macOS and Linux, Git Bash on Windows.
    Bash,
    /// `powershell`: PowerShell.
    PowerShell,
}

/// The shells of a node, as the harness finds them ([`Shells::find`]).
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Shells {
    /// `/bin/sh` on macOS and Linux, Git Bash on Windows, where the node has it.
    pub bash: Option<PathBuf>,
    /// PowerShell, where the node has it.
    pub powershell: Option<PathBuf>,
}

/// How a command starts: the program and its arguments, and whether the program is a shell.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Launch {
    /// The program, then its arguments.
    pub argv: Vec<OsString>,
    /// Whether the program is a shell, which runs what the line says as processes of its own.
    pub shell: bool,
}

/// The points that take no handler of the type `http`: the start, which takes `command` and
/// `mcp_tool` alone, and `Setup`, which takes `command` alone.
const NO_HTTP: &[&str] = &["SessionStart", "Setup"];

/// The points that have no matcher, whose groups all fire.
const UNMATCHED: &[&str] = &[
    "UserPromptSubmit",
    "PostToolBatch",
    "Stop",
    "TeammateIdle",
    "TaskCreated",
    "TaskCompleted",
    "WorktreeCreate",
    "WorktreeRemove",
    "MessageDisplay",
    "CwdChanged",
];

impl Settings {
    /// Reads the settings file of a configuration folder. A folder without the file has no
    /// settings.
    pub fn of(folder: &Path) -> Result<Self, String> {
        let file = folder.join(FILE);
        match std::fs::read_to_string(&file) {
            Ok(text) => Self::read(&text).map_err(|why| format!("{}: {why}", file.display())),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(error) => Err(format!("{} could not be read: {error}", file.display())),
        }
    }

    /// Reads the file that `--settings` names, which must be there.
    pub fn given(file: &Path) -> Result<Self, String> {
        let text = std::fs::read_to_string(file).map_err(|error| {
            format!("--settings: {} could not be read: {error}", file.display())
        })?;
        Self::read(&text).map_err(|why| format!("--settings: {}: {why}", file.display()))
    }

    /// Joins the settings of one start to these: its groups after the groups of the same point, its
    /// status line in the place of this one, and its variables in the place of those of the same
    /// name.
    pub fn join(&mut self, given: Self) {
        for (point, groups) in given.hooks {
            self.hooks.entry(point).or_default().extend(groups);
        }
        if given.status_line.is_some() {
            self.status_line = given.status_line;
        }
        self.env.extend(given.env);
    }

    /// Whether these settings hold nothing but commands that the harness waits for, which is what a
    /// script plays of them, or what else they hold.
    pub fn only_waited(&self) -> Result<(), String> {
        let refused = |what: &str| {
            Err(format!(
                "--settings: the play of a script takes hooks of the type `command` that the harness waits for and nothing else, and the file holds {what}"
            ))
        };
        if self.status_line.is_some() {
            return refused("a status line");
        }
        if !self.env.is_empty() {
            return refused("variables");
        }
        for (point, groups) in &self.hooks {
            for handler in groups.iter().flat_map(|group| &group.hooks) {
                if handler.command.is_none() || handler.background || handler.conditional {
                    return refused(&format!("another handler at `{point}`"));
                }
            }
        }
        Ok(())
    }

    /// The commands that run for this input of a hook in the play of a script. `project` is the folder
    /// of the session.
    pub fn waited(
        &self,
        input: &[u8],
        project: &str,
        shells: &Shells,
    ) -> Result<Vec<Waited>, String> {
        let input: Value = serde_json::from_slice(input)
            .map_err(|error| format!("the input of a hook does not read: {error}"))?;
        let field = |name: &str| input.get(name).and_then(Value::as_str);
        let point = field("hook_event_name").unwrap_or_default();
        let matched = match point {
            "PreToolUse" | "PostToolUse" | "PostToolUseFailure" | "PermissionRequest"
            | "PermissionDenied" => field("tool_name"),
            "SubagentStart" | "SubagentStop" => field("agent_type"),
            "SessionStart" => field("source"),
            "SessionEnd" => field("reason"),
            _ => None,
        };
        self.handlers(point, matched)
            .into_iter()
            .filter_map(|handler| {
                let command = handler.command.as_ref()?;
                Some((command, handler.timeout_ms))
            })
            .map(|(command, timeout)| Ok((command.launch(project, shells)?.argv, timeout)))
            .collect()
    }

    /// Reads the text of a settings file.
    pub fn read(text: &str) -> Result<Self, String> {
        let value: Value = serde_json::from_str(text)
            .map_err(|error| format!("the settings do not read as JSON: {error}"))?;
        let Value::Object(top) = value else {
            return Err("the settings are no object".into());
        };
        let mut settings = Self::default();
        if let Some(hooks) = top.get("hooks") {
            let Value::Object(points) = hooks else {
                return Err("`hooks` is no object".into());
            };
            for (point, groups) in points {
                let Value::Array(groups) = groups else {
                    return Err(format!("`hooks.{point}` is no list"));
                };
                let read: Result<Vec<Group>, String> = groups
                    .iter()
                    .enumerate()
                    .map(|(index, group)| group_of(group, &format!("hooks.{point}[{index}]")))
                    .collect();
                settings.hooks.insert(point.clone(), read?);
            }
        }
        if let Some(status) = top.get("statusLine") {
            let Value::Object(status) = status else {
                return Err("`statusLine` is no object".into());
            };
            if status.get("type").and_then(Value::as_str) != Some("command") {
                return Err("`statusLine.type` is not `command`".into());
            }
            settings.status_line = Some(command_of(status, "statusLine", false)?);
        }
        if let Some(env) = top.get("env") {
            let Value::Object(env) = env else {
                return Err("`env` is no object".into());
            };
            for (name, value) in env {
                let Value::String(value) = value else {
                    return Err(format!("`env.{name}` is no string"));
                };
                if name.is_empty() || name.contains(['=', '\0']) || value.contains('\0') {
                    return Err(format!("`env.{name}` is no variable that a system takes"));
                }
                settings.env.insert(name.clone(), value.clone());
            }
        }
        Ok(settings)
    }

    /// Whether the file names any handler of any point.
    pub fn has_hooks(&self) -> bool {
        self.hooks
            .values()
            .any(|groups| groups.iter().any(|group| !group.hooks.is_empty()))
    }

    /// The handlers that fire at a point whose matcher is tested against `matched`, in the order
    /// of the file, without those that the fake does not run: a handler of a type other than
    /// `command` and `http`, one of the type `http` at a point that takes none, and one with `if`.
    pub fn handlers(&self, point: &str, matched: Option<&str>) -> Vec<&Handler> {
        let Some(groups) = self.hooks.get(point) else {
            return Vec::new();
        };
        groups
            .iter()
            .filter(|group| {
                UNMATCHED.contains(&point)
                    || matches(group.matcher.as_deref(), point, matched.unwrap_or(""))
            })
            .flat_map(|group| group.hooks.iter())
            .filter(|handler| {
                let runs = handler.command.is_some()
                    || (handler.http.is_some() && !NO_HTTP.contains(&point));
                runs && !handler.conditional
            })
            .collect()
    }
}

/// Reads one group.
fn group_of(group: &Value, at: &str) -> Result<Group, String> {
    let Value::Object(group) = group else {
        return Err(format!("`{at}` is no object"));
    };
    let matcher = match group.get("matcher") {
        None | Some(Value::Null) => None,
        Some(Value::String(matcher)) => Some(matcher.clone()),
        Some(_) => return Err(format!("`{at}.matcher` is no string")),
    };
    let Some(Value::Array(handlers)) = group.get("hooks") else {
        return Err(format!("`{at}.hooks` is no list"));
    };
    let hooks = handlers
        .iter()
        .enumerate()
        .map(|(index, handler)| handler_of(handler, &format!("{at}.hooks[{index}]")))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(Group { matcher, hooks })
}

/// Reads one handler.
fn handler_of(handler: &Value, at: &str) -> Result<Handler, String> {
    let Value::Object(handler) = handler else {
        return Err(format!("`{at}` is no object"));
    };
    let Some(kind) = handler.get("type").and_then(Value::as_str) else {
        return Err(format!("`{at}.type` is no string"));
    };
    let command = if kind == "command" {
        Some(command_of(handler, at, true)?)
    } else {
        None
    };
    let http = if kind == "http" {
        Some(http_of(handler, at)?)
    } else {
        None
    };
    let background = match handler.get("async") {
        None | Some(Value::Null) => false,
        Some(Value::Bool(flag)) => *flag,
        Some(_) => return Err(format!("`{at}.async` is no boolean")),
    };
    let timeout_ms = match handler.get("timeout") {
        None | Some(Value::Null) => None,
        Some(Value::Number(seconds)) => {
            let seconds = seconds
                .as_f64()
                .filter(|seconds| seconds.is_finite() && *seconds > 0.0)
                .ok_or_else(|| format!("`{at}.timeout` is no count of seconds above 0"))?;
            // A count of seconds as the page gives it, in whole milliseconds: positive and finite,
            // and capped far past any wait, so the cast loses nothing.
            let ms = (seconds * 1000.0).round().min(1.0e12) as u64;
            Some(ms.max(1))
        }
        Some(_) => return Err(format!("`{at}.timeout` is no number")),
    };
    Ok(Handler {
        command,
        http,
        background,
        timeout_ms,
        conditional: handler.contains_key("if"),
    })
}

/// Reads the fields of a handler of the type `http`: `url`, `headers`, `allowedEnvVars` and
/// `onFailure`.
fn http_of(handler: &serde_json::Map<String, Value>, at: &str) -> Result<Http, String> {
    let Some(url) = handler.get("url").and_then(Value::as_str) else {
        return Err(format!("`{at}.url` is no string"));
    };
    let headers = match handler.get("headers") {
        None | Some(Value::Null) => Vec::new(),
        Some(Value::Object(headers)) => headers
            .iter()
            .map(|(name, value)| match value {
                Value::String(value) => Ok((name.clone(), value.clone())),
                _ => Err(format!("`{at}.headers.{name}` is no string")),
            })
            .collect::<Result<_, _>>()?,
        Some(_) => return Err(format!("`{at}.headers` is no object")),
    };
    let allowed = match handler.get("allowedEnvVars") {
        None | Some(Value::Null) => Vec::new(),
        Some(Value::Array(names)) => names
            .iter()
            .map(|name| name.as_str().map(str::to_owned))
            .collect::<Option<Vec<_>>>()
            .ok_or_else(|| format!("`{at}.allowedEnvVars` holds a value that is no string"))?,
        Some(_) => return Err(format!("`{at}.allowedEnvVars` is no list")),
    };
    let blocks = match handler.get("onFailure") {
        None | Some(Value::Null) => false,
        Some(Value::String(said)) if said == "continue" => false,
        Some(Value::String(said)) if said == "block" => true,
        Some(_) => {
            return Err(format!(
                "`{at}.onFailure` is neither `continue` nor `block`"
            ));
        }
    };
    Ok(Http {
        url: url.to_owned(),
        headers,
        allowed,
        blocks,
    })
}

/// Reads the command and the arguments of a handler or of the status line, and the field `shell`
/// of a handler, where `shells` says that it is one.
fn command_of(
    object: &serde_json::Map<String, Value>,
    at: &str,
    shells: bool,
) -> Result<Command, String> {
    let Some(command) = object.get("command").and_then(Value::as_str) else {
        return Err(format!("`{at}.command` is no string"));
    };
    let args = match object.get("args") {
        None | Some(Value::Null) => None,
        Some(Value::Array(args)) => Some(
            args.iter()
                .map(|arg| arg.as_str().map(str::to_owned))
                .collect::<Option<Vec<_>>>()
                .ok_or_else(|| format!("`{at}.args` holds a value that is no string"))?,
        ),
        Some(_) => return Err(format!("`{at}.args` is no list")),
    };
    let shell = match object.get("shell").filter(|_| shells) {
        None | Some(Value::Null) => None,
        Some(Value::String(named)) if named == "bash" => Some(Shell::Bash),
        Some(Value::String(named)) if named == "powershell" => Some(Shell::PowerShell),
        Some(_) => return Err(format!("`{at}.shell` is neither `bash` nor `powershell`")),
    };
    Ok(Command {
        command: command.to_owned(),
        args,
        shell,
    })
}

/// Whether a matcher of a point matches a value, as the page says (the module doc).
pub fn matches(matcher: Option<&str>, point: &str, value: &str) -> bool {
    let Some(matcher) = matcher.filter(|matcher| !matcher.is_empty() && *matcher != "*") else {
        return true;
    };
    let narrow = point == "StopFailure" || point == "FileChanged";
    let exact = matcher.chars().all(|c| {
        c.is_ascii_alphanumeric()
            || c == '_'
            || c == '|'
            || (!narrow && matches!(c, '-' | ' ' | ','))
    });
    if exact {
        let separators: &[char] = if narrow { &['|'] } else { &['|', ','] };
        matcher
            .split(separators)
            .map(str::trim)
            .any(|one| one == value)
    } else {
        Regex::new(matcher).is_ok_and(|pattern| pattern.is_match(value))
    }
}

impl Command {
    /// How the command starts on a node with the shells `shells`, in the folder `project` (the
    /// module doc, Exec form and shell form).
    ///
    /// In the exec form the command is the program and `args` its arguments, each with the folder
    /// in the place of `${CLAUDE_PROJECT_DIR}` and of `$CLAUDE_PROJECT_DIR`. In the shell form the
    /// program is the shell, which gets the line: `sh` and Git Bash after `-c`, PowerShell after
    /// `-NoProfile`, `-NonInteractive` and `-Command`, with a new line [`POWERSHELL_EXIT`] after
    /// it. No page names the flags with which the harness starts PowerShell; these let no profile
    /// of the person who runs the tests reach a test, and let no prompt of PowerShell wait for a
    /// person.
    pub fn launch(&self, project: &str, shells: &Shells) -> Result<Launch, String> {
        if let Some(args) = &self.args {
            let put = |text: &str| {
                text.replace(&format!("${{{PROJECT_DIR}}}"), project)
                    .replace(&format!("${PROJECT_DIR}"), project)
            };
            let program = put(&self.command);
            if program.is_empty() {
                return Err("the command of the exec form is empty".into());
            }
            if cfg!(windows) && is_batch(&program) {
                return Err(format!(
                    "`{program}` is a batch file, which the harness cannot start in the exec form on Windows: give a program, or the shell form"
                ));
            }
            return Ok(Launch {
                argv: std::iter::once(program)
                    .chain(args.iter().map(|arg| put(arg)))
                    .map(OsString::from)
                    .collect(),
                shell: false,
            });
        }
        if self.command.trim().is_empty() {
            return Err("the command of the shell form is empty".into());
        }
        let bash = if cfg!(windows) { "Git Bash" } else { "/bin/sh" };
        let shell = match self.shell {
            Some(shell) => shell,
            None if shells.bash.is_some() || !cfg!(windows) => Shell::Bash,
            None if shells.powershell.is_some() => Shell::PowerShell,
            None => {
                return Err(format!(
                    "neither {bash} nor PowerShell was found, in one of which the harness runs the shell form"
                ));
            }
        };
        match shell {
            Shell::Bash => {
                let Some(program) = &shells.bash else {
                    return Err(format!(
                        "{bash} was not found, in which the harness runs this command"
                    ));
                };
                Ok(Launch {
                    argv: vec![
                        program.clone().into_os_string(),
                        "-c".into(),
                        self.command.clone().into(),
                    ],
                    shell: true,
                })
            }
            Shell::PowerShell => {
                let Some(program) = &shells.powershell else {
                    return Err(
                        "PowerShell was not found, in which the harness runs this command".into(),
                    );
                };
                let line = self.command.replace(
                    &format!("${{{PROJECT_DIR}}}"),
                    &format!("${{env:{PROJECT_DIR}}}"),
                ) + "\n"
                    + POWERSHELL_EXIT;
                Ok(Launch {
                    argv: vec![
                        program.clone().into_os_string(),
                        "-NoProfile".into(),
                        "-NonInteractive".into(),
                        "-Command".into(),
                        line.into(),
                    ],
                    shell: true,
                })
            }
        }
    }

    /// The command as the debug file of the harness shows it: the command and its arguments,
    /// each after a space.
    pub fn shown(&self) -> String {
        match &self.args {
            Some(args) if !args.is_empty() => format!("{} {}", self.command, args.join(" ")),
            _ => self.command.clone(),
        }
    }
}

impl Shells {
    /// The shells of this node, found as the harness finds them, by the variables of this process.
    pub fn find() -> Self {
        Self::find_by(
            std::env::var_os("PATH").as_deref(),
            std::env::var_os(GIT_BASH).as_deref(),
            cfg!(windows),
        )
    }

    /// The shells of a node whose programs lie on `path`, where the person names Git Bash with
    /// `named`, on Windows or on another system.
    ///
    /// On macOS and Linux `sh` is `/bin/sh`, and PowerShell is `pwsh` on the path. On Windows Git
    /// Bash is the file that [`GIT_BASH`] names where it is there and named `bash.exe`, `sh.exe`,
    /// `bash` or `sh`, as the page "Environment variables" says, and else `bin/bash.exe` of the
    /// installation of Git whose `git.exe` lies first on the path, as `cmd/git.exe` or
    /// `<system>/bin/git.exe` of it. PowerShell is `pwsh.exe` on the path, and else
    /// `powershell.exe`, as the section "Windows PowerShell tool" of the page "Hooks reference"
    /// says.
    pub fn find_by(path: Option<&OsStr>, named: Option<&OsStr>, windows: bool) -> Self {
        let folders: Vec<PathBuf> = path
            .map(|path| std::env::split_paths(path).collect())
            .unwrap_or_default();
        let on_path = |name: &str| {
            folders
                .iter()
                .map(|folder| folder.join(name))
                .find(|file| file.is_file())
        };
        if !windows {
            return Self {
                bash: Some(PathBuf::from("/bin/sh")).filter(|sh| sh.is_file()),
                powershell: on_path("pwsh"),
            };
        }
        let named = named.map(PathBuf::from).filter(|file| {
            file.is_file()
                && file
                    .file_name()
                    .and_then(OsStr::to_str)
                    .is_some_and(|name| {
                        GIT_BASH_NAMES
                            .iter()
                            .any(|one| one.eq_ignore_ascii_case(name))
                    })
        });
        let installed = || {
            folders
                .iter()
                .filter(|folder| folder.join("git.exe").is_file())
                .find_map(|folder| {
                    [folder.join(".."), folder.join("..").join("..")]
                        .into_iter()
                        .map(|root| root.join("bin").join("bash.exe"))
                        .find(|bash| bash.is_file())
                })
        };
        Self {
            bash: named.or_else(installed),
            powershell: on_path("pwsh.exe").or_else(|| on_path("powershell.exe")),
        }
    }
}

/// Whether a program is a batch file of Windows, by its ending.
fn is_batch(program: &str) -> bool {
    Path::new(program)
        .extension()
        .and_then(|ending| ending.to_str())
        .is_some_and(|ending| {
            ending.eq_ignore_ascii_case("cmd") || ending.eq_ignore_ascii_case("bat")
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_hooks_and_the_status_line_are_read_and_the_rest_is_left() {
        let settings = Settings::read(
            r#"{
              "model": "something of the person's own",
              "hooks": {
                "PreToolUse": [
                  { "matcher": "Bash", "hooks": [ { "type": "command", "command": "one", "args": ["a b"], "async": true, "timeout": 5 } ] },
                  { "hooks": [ { "type": "mcp_tool", "server": "notes", "tool": "append" }, { "type": "command", "command": "two", "if": "Bash(git *)" } ] }
                ],
                "Stop": [ { "matcher": "ignored", "hooks": [ { "type": "command", "command": "three", "timeout": 0.25, "shell": "powershell" } ] } ]
              },
              "statusLine": { "type": "command", "command": "status --profile k", "padding": 1, "shell": "powershell" },
              "env": { "HIVE_HOME": "/the home of the test", "EMPTY": "" }
            }"#,
        )
        .unwrap_or_else(|why| panic!("the settings did not read: {why}"));
        assert_eq!(
            settings.env,
            BTreeMap::from([
                ("EMPTY".to_owned(), String::new()),
                ("HIVE_HOME".to_owned(), "/the home of the test".to_owned()),
            ]),
            "look at Settings::read in crates/hive-testkit/src/fake/claude/settings.rs"
        );
        let bash = settings.handlers("PreToolUse", Some("Bash"));
        assert_eq!(bash.len(), 1, "{bash:?}");
        assert_eq!(
            bash[0].command.as_ref().map(Command::shown).as_deref(),
            Some("one a b")
        );
        assert!(bash[0].background);
        assert_eq!(bash[0].timeout_ms, Some(5000));
        assert!(
            settings.handlers("PreToolUse", Some("Read")).is_empty(),
            "a handler of another type and one with `if` do not run, and the matcher keeps the first group out"
        );
        let stop = settings.handlers("Stop", None);
        assert_eq!(
            stop.len(),
            1,
            "a point without a matcher fires every group: {stop:?}"
        );
        assert_eq!(stop[0].timeout_ms, Some(250));
        assert_eq!(
            stop[0].command.as_ref().and_then(|command| command.shell),
            Some(Shell::PowerShell)
        );
        assert_eq!(
            bash[0].command.as_ref().and_then(|command| command.shell),
            None
        );
        // The status line has no field `shell`, and the fake reads none there.
        assert_eq!(
            settings.status_line,
            Some(Command {
                command: "status --profile k".into(),
                args: None,
                shell: None,
            })
        );
        assert!(settings.has_hooks());
        assert_eq!(Settings::read("{}"), Ok(Settings::default()));
    }

    /// A handler of the type `http` is read with its headers, the variables that they may name and
    /// what a failure does, and runs at every point but the start and `Setup`.
    #[test]
    fn a_handler_of_the_type_http_is_read_and_runs_where_the_point_takes_one() {
        let handler = r#"{ "type": "http", "url": "http://127.0.0.1:9/hooks", "headers": { "Authorization": "Bearer $KEY", "X-Two": "${KEY}-$OTHER" }, "allowedEnvVars": ["KEY"], "onFailure": "block", "async": true, "timeout": 1 }"#;
        let text = format!(
            r#"{{ "hooks": {{ "SessionStart": [ {{ "hooks": [ {handler} ] }} ], "Setup": [ {{ "hooks": [ {handler} ] }} ], "Stop": [ {{ "hooks": [ {handler}, {{ "type": "http", "url": "u" }} ] }} ] }} }}"#
        );
        let settings =
            Settings::read(&text).unwrap_or_else(|why| panic!("the settings did not read: {why}"));
        let look = "look at http_of and Settings::handlers in crates/hive-testkit/src/fake/claude/settings.rs";
        for point in ["SessionStart", "Setup"] {
            assert!(
                settings.handlers(point, Some("startup")).is_empty(),
                "{point} takes no handler of the type http: {look}"
            );
        }
        let stop = settings.handlers("Stop", None);
        assert_eq!(stop.len(), 2, "{stop:?}: {look}");
        assert_eq!(stop[0].command, None);
        assert_eq!(stop[0].timeout_ms, Some(1000));
        assert_eq!(
            stop[0].http,
            Some(Http {
                url: "http://127.0.0.1:9/hooks".into(),
                headers: vec![
                    ("Authorization".into(), "Bearer $KEY".into()),
                    ("X-Two".into(), "${KEY}-$OTHER".into()),
                ],
                allowed: vec!["KEY".into()],
                blocks: true,
            }),
            "{look}"
        );
        assert_eq!(
            stop[1].http,
            Some(Http {
                url: "u".into(),
                headers: Vec::new(),
                allowed: Vec::new(),
                blocks: false,
            }),
            "a handler that names no headers and no `onFailure` goes on after a failure: {look}"
        );
    }

    #[test]
    fn a_settings_file_of_another_form_is_refused_with_its_place() {
        for (text, place) in [
            ("[]", "no object"),
            (r#"{"hooks":[]}"#, "`hooks` is no object"),
            (r#"{"hooks":{"Stop":{}}}"#, "`hooks.Stop` is no list"),
            (
                r#"{"hooks":{"Stop":[{"hooks":[{"type":"command"}]}]}}"#,
                "`hooks.Stop[0].hooks[0].command`",
            ),
            (
                r#"{"hooks":{"Stop":[{"hooks":[{"type":"command","command":"x","timeout":0}]}]}}"#,
                "`hooks.Stop[0].hooks[0].timeout`",
            ),
            (
                r#"{"hooks":{"Stop":[{"hooks":[{"type":"command","command":"x","shell":"zsh"}]}]}}"#,
                "`hooks.Stop[0].hooks[0].shell` is neither",
            ),
            (
                r#"{"statusLine":{"type":"text","command":"x"}}"#,
                "`statusLine.type`",
            ),
            (
                r#"{"hooks":{"Stop":[{"hooks":[{"type":"http"}]}]}}"#,
                "`hooks.Stop[0].hooks[0].url` is no string",
            ),
            (
                r#"{"hooks":{"Stop":[{"hooks":[{"type":"http","url":"u","headers":[]}]}]}}"#,
                "`hooks.Stop[0].hooks[0].headers` is no object",
            ),
            (
                r#"{"hooks":{"Stop":[{"hooks":[{"type":"http","url":"u","headers":{"A":1}}]}]}}"#,
                "`hooks.Stop[0].hooks[0].headers.A` is no string",
            ),
            (
                r#"{"hooks":{"Stop":[{"hooks":[{"type":"http","url":"u","allowedEnvVars":"KEY"}]}]}}"#,
                "`hooks.Stop[0].hooks[0].allowedEnvVars` is no list",
            ),
            (
                r#"{"hooks":{"Stop":[{"hooks":[{"type":"http","url":"u","allowedEnvVars":[1]}]}]}}"#,
                "`hooks.Stop[0].hooks[0].allowedEnvVars` holds",
            ),
            (
                r#"{"hooks":{"Stop":[{"hooks":[{"type":"http","url":"u","onFailure":"stop"}]}]}}"#,
                "`hooks.Stop[0].hooks[0].onFailure` is neither",
            ),
            (r#"{"env":[]}"#, "`env` is no object"),
            (r#"{"env":{"PORT":8080}}"#, "`env.PORT` is no string"),
            (r#"{"env":{"A=B":"c"}}"#, "`env.A=B` is no variable"),
            (r#"{"env":{"":"c"}}"#, "`env.` is no variable"),
            (r#"{"env":{"A":"c\u0000d"}}"#, "`env.A` is no variable"),
        ] {
            let read = Settings::read(text);
            assert!(
                read.as_ref().is_err_and(|why| why.contains(place)),
                "{text} gave {read:?}, where it was to be refused at {place}"
            );
        }
    }

    #[test]
    fn a_matcher_reads_as_the_page_says() {
        for (matcher, point, value, matched) in [
            (None, "PreToolUse", "Bash", true),
            (Some(""), "PreToolUse", "Bash", true),
            (Some("*"), "PreToolUse", "Bash", true),
            (Some("Bash"), "PreToolUse", "Bash", true),
            (Some("Bash"), "PreToolUse", "BashOutput", false),
            (Some("Edit|Write"), "PreToolUse", "Write", true),
            (Some("Edit, Write"), "PreToolUse", "Write", true),
            (
                Some("general-purpose"),
                "SubagentStart",
                "general-purpose",
                true,
            ),
            (Some("general-purpose"), "SubagentStop", "", false),
            (
                Some("mcp__notes__.*"),
                "PreToolUse",
                "mcp__notes__append",
                true,
            ),
            (Some("^Edit$"), "PreToolUse", "NotebookEdit", false),
            (Some("Edit.*"), "PreToolUse", "NotebookEdit", true),
            (
                Some("rate_limit|unknown"),
                "StopFailure",
                "rate_limit",
                true,
            ),
            (Some("rate-limit"), "StopFailure", "rate-limit", true),
            (Some("rate_limit, unknown"), "StopFailure", "unknown", false),
        ] {
            assert_eq!(
                matches(matcher, point, value),
                matched,
                "the matcher {matcher:?} of {point} against `{value}`: look at matches in crates/hive-testkit/src/fake/claude/settings.rs"
            );
        }
    }

    #[test]
    fn a_command_runs_in_its_exec_form_or_in_the_shell_that_the_rule_names() {
        let os = |words: &[&str]| words.iter().map(OsString::from).collect::<Vec<_>>();
        let both = Shells {
            bash: Some("/bin/sh".into()),
            powershell: Some("pwsh".into()),
        };
        let look = "look at Command::launch in crates/hive-testkit/src/fake/claude/settings.rs";
        // `shell` is ignored where `args` is set.
        let exec = Command {
            command: "${CLAUDE_PROJECT_DIR}/bin/hook".into(),
            args: Some(vec!["a b".into(), "$CLAUDE_PROJECT_DIR".into()]),
            shell: Some(Shell::PowerShell),
        };
        assert_eq!(
            exec.launch("/the work", &both),
            Ok(Launch {
                argv: os(&["/the work/bin/hook", "a b", "/the work"]),
                shell: false,
            }),
            "{look}"
        );
        // The line goes to the shell as it stands: the shell splits it, takes its backslashes
        // and reads the placeholder from its environment.
        let line = r"C:\tools\hive.exe ${CLAUDE_PROJECT_DIR}/hook 'a b' | sort";
        let shell = |named: Option<Shell>, shells: &Shells| {
            Command {
                command: line.into(),
                args: None,
                shell: named,
            }
            .launch("/the work", shells)
        };
        let in_bash = Ok(Launch {
            argv: os(&["/bin/sh", "-c", line]),
            shell: true,
        });
        assert_eq!(shell(None, &both), in_bash, "{look}");
        assert_eq!(shell(Some(Shell::Bash), &both), in_bash, "{look}");
        // PowerShell reads the placeholder from its environment, and a line of the fake's own
        // after the command exits with the exit code of its last program.
        let in_powershell = Ok(Launch {
            argv: os(&[
                "pwsh",
                "-NoProfile",
                "-NonInteractive",
                "-Command",
                "C:\\tools\\hive.exe ${env:CLAUDE_PROJECT_DIR}/hook 'a b' | sort\nif (-not $? -and $LASTEXITCODE) { exit $LASTEXITCODE }",
            ]),
            shell: true,
        });
        assert_eq!(
            shell(Some(Shell::PowerShell), &both),
            in_powershell,
            "{look}"
        );
        // Without Git Bash the shell form runs in PowerShell on Windows; without `sh` it runs on
        // no other system.
        let no_bash = Shells {
            bash: None,
            ..both.clone()
        };
        if cfg!(windows) {
            assert_eq!(shell(None, &no_bash), in_powershell, "{look}");
        } else {
            let refused = shell(None, &no_bash);
            assert!(
                refused.as_ref().is_err_and(|why| why.contains("/bin/sh")),
                "{refused:?}: {look}"
            );
        }
        let bash = if cfg!(windows) { "Git Bash" } else { "/bin/sh" };
        for (named, shells, missing) in [
            (Some(Shell::Bash), &no_bash, bash),
            (Some(Shell::PowerShell), &Shells::default(), "PowerShell"),
            (None, &Shells::default(), bash),
        ] {
            let refused = shell(named, shells);
            assert!(
                refused.as_ref().is_err_and(|why| why.contains(missing)),
                "{named:?} on {shells:?} gave {refused:?}, which names no {missing}: {look}"
            );
        }
        let empty = Command {
            command: " ".into(),
            args: None,
            shell: None,
        };
        assert!(empty.launch("/the work", &both).is_err());
    }

    /// On Windows the harness cannot start a batch file in the exec form.
    #[test]
    fn a_batch_file_in_the_exec_form_is_refused_on_windows() {
        let shells = Shells {
            bash: Some("bash".into()),
            powershell: None,
        };
        for program in ["hook.cmd", "${CLAUDE_PROJECT_DIR}/hook.BAT"] {
            let exec = Command {
                command: program.into(),
                args: Some(Vec::new()),
                shell: None,
            };
            let launched = exec.launch("/work", &shells);
            assert_eq!(
                launched.is_err(),
                cfg!(windows),
                "{program} in the exec form gave {launched:?}: look at Command::launch in crates/hive-testkit/src/fake/claude/settings.rs"
            );
        }
        let shell = Command {
            command: "hook.cmd".into(),
            args: None,
            shell: None,
        };
        assert!(shell.launch("/work", &shells).is_ok());
    }

    /// The shells of a node are found as the harness finds them: Git Bash by the variable that
    /// names it or by Git on the path, and PowerShell 7 before Windows PowerShell.
    #[test]
    fn the_shells_of_a_node_are_found_as_the_harness_finds_them() {
        let scratch = crate::fake::args::live::Scratch::new();
        let folder = scratch.path();
        let file = |path: &[&str]| {
            let file = path
                .iter()
                .fold(folder.to_path_buf(), |at, part| at.join(part));
            if let Some(parent) = file.parent() {
                std::fs::create_dir_all(parent).unwrap_or_else(|error| panic!("{error}"));
            }
            std::fs::write(&file, "").unwrap_or_else(|error| panic!("{error}"));
            file
        };
        let git = file(&["Git", "cmd", "git.exe"]);
        let other_git = file(&["Other", "mingw64", "bin", "git.exe"]);
        let bash = file(&["Git", "bin", "bash.exe"]);
        let other_bash = file(&["Other", "bin", "bash.exe"]);
        let named = file(&["Named", "sh.exe"]);
        let wrongly_named = file(&["Named", "zsh.exe"]);
        let pwsh = file(&["Seven", "pwsh.exe"]);
        let windows_powershell = file(&["Five", "powershell.exe"]);
        let path = |folders: &[&Path]| {
            std::env::join_paths(folders.iter().map(|one| one.to_path_buf()))
                .unwrap_or_else(|error| panic!("{error}"))
        };
        let at = |file: &Path| file.parent().map(Path::to_path_buf).unwrap_or_default();
        let look = "look at Shells::find_by in crates/hive-testkit/src/fake/claude/settings.rs";
        let both = path(&[&at(&windows_powershell), &at(&git), &at(&pwsh)]);
        let found = Shells::find_by(Some(&both), None, true);
        assert_eq!(
            found.bash,
            Some(at(&git).join("..").join("bin").join("bash.exe")),
            "{look}"
        );
        assert_eq!(found.powershell, Some(pwsh.clone()), "{look}");
        assert!(
            found
                .bash
                .as_ref()
                .is_some_and(|found| found.is_file() && bash.is_file())
        );
        // The first Git on the path decides, as `<system>/bin/git.exe` of its installation.
        let other = Shells::find_by(Some(&path(&[&at(&other_git), &at(&git)])), None, true);
        assert_eq!(
            other.bash,
            Some(
                at(&other_git)
                    .join("..")
                    .join("..")
                    .join("bin")
                    .join("bash.exe")
            ),
            "{look}"
        );
        assert!(other_bash.is_file());
        let five = Shells::find_by(Some(&path(&[&at(&windows_powershell)])), None, true);
        assert_eq!(
            five,
            Shells {
                bash: None,
                powershell: Some(windows_powershell.clone())
            },
            "{look}"
        );
        // The variable names Git Bash where its file is there and has one of the four names.
        let by_name = Shells::find_by(Some(&both), Some(named.as_os_str()), true);
        assert_eq!(by_name.bash, Some(named.clone()), "{look}");
        for ignored in [wrongly_named.clone(), folder.join("Named").join("bash.exe")] {
            let found = Shells::find_by(Some(&both), Some(ignored.as_os_str()), true);
            assert_eq!(
                found.bash,
                Some(at(&git).join("..").join("bin").join("bash.exe")),
                "{ignored:?}: {look}"
            );
        }
        assert_eq!(Shells::find_by(None, None, true), Shells::default());
        // Elsewhere `sh` is `/bin/sh` and PowerShell is `pwsh`.
        let seven = file(&["Elsewhere", "pwsh"]);
        let elsewhere =
            Shells::find_by(Some(&path(&[&at(&seven)])), Some(named.as_os_str()), false);
        assert_eq!(elsewhere.powershell, Some(seven), "{look}");
        assert_eq!(
            elsewhere.bash,
            Some(PathBuf::from("/bin/sh")).filter(|sh| sh.is_file()),
            "{look}"
        );
    }
}
