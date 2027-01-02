//! The flags of a launch: a closed list, and what each flag does to what a session may do.
//!
//! No flag reaches the harness as free text. Each flag that a launch may give is a variant of
//! [`Arg`], and each variant says whether it narrows what the session may do, leaves it as the
//! person's profile has it, or widens it ([`Effect`]). A flag that widens renders only where the
//! person's definition asks for it ([`Asked`]), and [`render`] refuses every other. The flags that
//! the canary of B24 refuses and that have no variant here cannot be given at all: `--bare`,
//! `--dangerously-skip-permissions`, `--allow-dangerously-skip-permissions`, `--allowedTools`,
//! `--plugin-dir`, `--plugin-url`, the flags of the system prompt, `--ide`, `--chrome` and
//! `--remote-control`.
//!
//! Every flag is a word of its own, and its value is the next word, as it is: no shell reads them,
//! so a path with a space, a quote or a dollar in it reaches the harness as one word. A value that
//! is empty, that is not text, or that begins with `-` is refused, so that no value is read as a
//! flag of its own.

use std::borrow::Cow;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use hive_core::cost::Money;
use hive_core::id::ExternalId;
use hive_core::name::RoleName;
use hive_core::placement::DialSetting;

use super::Refused;
use crate::render::RoleDefinition;

/// A permission mode of the harness, as `--permission-mode` names it.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Mode {
    /// Every call that needs an answer asks. A launch gives it where no definition asks for another.
    Default,
    /// The session plans and changes nothing.
    Plan,
    /// Edits run without an ask.
    AcceptEdits,
    /// A classifier of the vendor answers in place of the person.
    Auto,
    /// Every call that would ask is refused, and only what the rules of the profile allow runs.
    DontAsk,
    /// Nothing asks.
    BypassPermissions,
}

impl Mode {
    /// Every mode, each once.
    pub const ALL: [Self; 6] = [
        Self::Default,
        Self::Plan,
        Self::AcceptEdits,
        Self::Auto,
        Self::DontAsk,
        Self::BypassPermissions,
    ];

    /// The mode in the harness's own spelling.
    pub const fn word(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::Plan => "plan",
            Self::AcceptEdits => "acceptEdits",
            Self::Auto => "auto",
            Self::DontAsk => "dontAsk",
            Self::BypassPermissions => "bypassPermissions",
        }
    }
}

/// A way in which a flag widens what a session may do. Each renders only where the person's
/// definition asks for it.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Widening {
    /// A permission mode in which calls run without the person's answer.
    Mode(Mode),
    /// Agent definitions given to the session (`--agents`): the role of the launch, which the
    /// person defined.
    Agents,
    /// Another folder that the session may read and write (`--add-dir`).
    AddDir,
    /// MCP servers that the person's connectors name (`--mcp-config`), the seam of B55.
    McpConfig,
}

/// What a flag does to what a session may do, beside what the person's profile lets it do.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Effect {
    /// It takes something away.
    Narrows,
    /// It says how the session runs and lets it do nothing more.
    Neutral,
    /// It lets the session do more, in this way.
    Widens(Widening),
}

/// One flag of a launch. The list is closed: a flag that has no variant cannot be given.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Arg {
    /// `-p`: no terminal, the input and the output as the flags below say.
    Print,
    /// `--input-format stream-json`: prompts and control requests as lines on standard input.
    InputStreamJson,
    /// `--output-format stream-json`: what the session emits as lines on standard output.
    OutputStreamJson,
    /// `--verbose`, which the stream of output needs.
    Verbose,
    /// `--replay-user-messages`: each prompt comes back on the stream, under its id, and so does each answer
    /// to a request of the session, under the id of that request.
    ReplayUserMessages,
    /// `--include-hook-events`: the stream says each hook as it begins and as it ends, whatever brought it
    /// ([`super::rest`]). Its lines hold what the hook wrote, which the keeper of the stream leaves out.
    IncludeHookEvents,
    /// `--session-id`: the harness's id of a new session, which Hive gives.
    SessionId(ExternalId),
    /// `--resume`: the session of the harness that this one goes on from.
    Resume(ExternalId),
    /// `--fork-session`: a resume under a new id, which keeps the old session.
    ForkSession,
    /// `--model`, from the placement.
    Model(DialSetting),
    /// `--effort`, from the placement. It is the one place where a launch sets the effort.
    Effort(DialSetting),
    /// `--max-budget-usd`: the most that the session spends from this start on, its sub-agents with it, by the
    /// harness's own estimate at list prices. The harness has it for a session with `-p` alone, which each
    /// launch is. It ends the turn after the request that reaches the amount, and every later one of the
    /// session at once ([`super::stream::SPENT`]), and starts no sub-agent more.
    MaxBudget(Money),
    /// `--permission-mode`.
    PermissionMode(Mode),
    /// `--permission-prompt-tool stdio`: a call that asks waits for Hive's answer on standard
    /// input, which is the person's answer or that of a standing rule of the person. Without it a
    /// headless session refuses every call that asks. No other value of the flag can be given.
    PermissionPromptStdio,
    /// `--agents <json>`: the JSON text of the agent definitions, which holds the role of the
    /// launch, rendered, and nothing else ([`crate::render::agents`]). It is one word, whatever
    /// quotes, spaces and letters it holds, since no shell reads it.
    Agents(String),
    /// `--agent <name>`: the session runs as the role of the launch.
    Agent(RoleName),
    /// `--add-dir <folder>`.
    AddDir(PathBuf),
    /// `--mcp-config <file>`: the connectors of the role and the project (B55).
    McpConfig(PathBuf),
    /// `--settings <file>`: the settings of the session's own folder, which hold the hooks of a
    /// launched session and nothing else ([`super::rules`]).
    Settings(PathBuf),
    /// `--strict-mcp-config`: no MCP server but those of `--mcp-config`.
    StrictMcpConfig,
}

/// The value of a flag, before it is checked to be one word that reads as no flag.
enum Value<'a> {
    /// A text.
    Text(Cow<'a, str>),
    /// A path, which must be text.
    Path(&'a Path),
}

impl Arg {
    /// What the flag does to what a session may do.
    pub const fn effect(&self) -> Effect {
        match self {
            Self::Print
            | Self::InputStreamJson
            | Self::OutputStreamJson
            | Self::Verbose
            | Self::ReplayUserMessages
            | Self::IncludeHookEvents
            | Self::SessionId(_)
            | Self::Resume(_)
            | Self::ForkSession
            | Self::Model(_)
            | Self::Effort(_)
            | Self::PermissionPromptStdio
            | Self::Agent(_) => Effect::Neutral,
            Self::PermissionMode(Mode::Default | Mode::Plan | Mode::DontAsk)
            | Self::MaxBudget(_)
            | Self::Settings(_)
            | Self::StrictMcpConfig => Effect::Narrows,
            Self::PermissionMode(mode) => Effect::Widens(Widening::Mode(*mode)),
            Self::Agents(_) => Effect::Widens(Widening::Agents),
            Self::AddDir(_) => Effect::Widens(Widening::AddDir),
            Self::McpConfig(_) => Effect::Widens(Widening::McpConfig),
        }
    }

    /// The flag, as the first of its words.
    pub const fn flag(&self) -> &'static str {
        match self {
            Self::Print => "-p",
            Self::InputStreamJson => "--input-format",
            Self::OutputStreamJson => "--output-format",
            Self::Verbose => "--verbose",
            Self::ReplayUserMessages => "--replay-user-messages",
            Self::IncludeHookEvents => "--include-hook-events",
            Self::SessionId(_) => "--session-id",
            Self::Resume(_) => "--resume",
            Self::ForkSession => "--fork-session",
            Self::Model(_) => "--model",
            Self::Effort(_) => "--effort",
            Self::MaxBudget(_) => "--max-budget-usd",
            Self::PermissionMode(_) => "--permission-mode",
            Self::PermissionPromptStdio => "--permission-prompt-tool",
            Self::Agents(_) => "--agents",
            Self::Agent(_) => "--agent",
            Self::AddDir(_) => "--add-dir",
            Self::McpConfig(_) => "--mcp-config",
            Self::Settings(_) => "--settings",
            Self::StrictMcpConfig => "--strict-mcp-config",
        }
    }

    /// The value of the flag, where it takes one.
    fn value(&self) -> Option<Value<'_>> {
        let text = |text: &'static str| Some(Value::Text(Cow::Borrowed(text)));
        match self {
            Self::Print
            | Self::Verbose
            | Self::ReplayUserMessages
            | Self::IncludeHookEvents
            | Self::ForkSession
            | Self::StrictMcpConfig => None,
            Self::InputStreamJson | Self::OutputStreamJson => text("stream-json"),
            Self::PermissionPromptStdio => text("stdio"),
            Self::PermissionMode(mode) => text(mode.word()),
            Self::SessionId(id) | Self::Resume(id) => Some(Value::Text(id.reported())),
            Self::Model(setting) | Self::Effort(setting) => Some(Value::Text(setting.reported())),
            Self::MaxBudget(most) => Some(Value::Text(Cow::Owned(dollars(*most)))),
            Self::Agent(role) => Some(Value::Text(Cow::Borrowed(role.as_str()))),
            Self::Agents(json) => Some(Value::Text(Cow::Borrowed(json))),
            Self::AddDir(path) | Self::McpConfig(path) | Self::Settings(path) => {
                Some(Value::Path(path))
            }
        }
    }

    /// The words of the flag: the flag, and its value as one word of its own where it takes one.
    /// A value that is empty, that is not text, or that begins with `-` is refused, naming the
    /// flag.
    pub fn words(&self) -> Result<Vec<String>, Refused> {
        let flag = self.flag();
        let Some(value) = self.value() else {
            return Ok(vec![flag.to_owned()]);
        };
        let value = match value {
            Value::Text(text) => text.into_owned(),
            Value::Path(path) => path.to_str().ok_or(Refused::Value(flag))?.to_owned(),
        };
        if value.is_empty() || value.starts_with('-') {
            return Err(Refused::Value(flag));
        }
        Ok(vec![flag.to_owned(), value])
    }
}

/// An amount as a decimal number of dollars with each place of a micro-dollar, as `1.250000`, so that the
/// harness reads the whole of it and never a power of ten.
fn dollars(amount: Money) -> String {
    let micros = amount.micros();
    format!("{}.{:06}", micros / 1_000_000, micros % 1_000_000)
}

/// What of the person's definitions a launch follows, as the daemon read them from the registry.
/// It is the one input from which an [`Asked`] is made.
#[derive(Clone, Debug, Default)]
pub struct Definition {
    /// The role of the launch, rendered into the session's agent definition.
    pub role: Option<RoleDefinition>,
    /// The ways in which the person's definitions ask the session to do more. No kind of
    /// definition names one yet, so the list is empty in phase 2 but for what a role brings.
    pub widens: Vec<Widening>,
    /// The MCP configuration of the connectors of the role and the project, as `--mcp-config`
    /// reads it, where the person defined any: the seam through which B55 gives a launch its
    /// connectors, chosen at the launch and fixed for the session
    /// ([`crate::render::write_connectors`]).
    pub connectors: Option<String>,
}

/// The widenings that the person's definition asks for. It is made from a [`Definition`] and in
/// no other way, so a launch widens nothing that the person did not write down.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Asked {
    asked: BTreeSet<Widening>,
}

impl Asked {
    /// Nothing asked: every flag that widens is refused.
    pub fn nothing() -> Self {
        Self::default()
    }

    /// What a definition asks for: its own list, the agent definition of its role, and the MCP
    /// servers of its connectors.
    pub fn by(definition: &Definition) -> Self {
        let mut asked: BTreeSet<Widening> = definition.widens.iter().copied().collect();
        if definition.role.is_some() {
            asked.insert(Widening::Agents);
        }
        if definition.connectors.is_some() {
            asked.insert(Widening::McpConfig);
        }
        Self { asked }
    }

    /// Whether the definition asked for this widening.
    pub fn asks(&self, widening: Widening) -> bool {
        self.asked.contains(&widening)
    }
}

/// The words of a launch's flags, where every flag that widens was asked for and every value is
/// one word that reads as no flag. The first flag that fails refuses the whole list.
///
/// Then `--agent` and `--agents` come together or not at all ([`Refused::Unpaired`]): `--agent` alone
/// would run the session as an agent of that name from the profile or the workspace, which Hive
/// did not render, and `--agents` alone would hand the session a role that it does not run as.
pub fn render(args: &[Arg], asked: &Asked) -> Result<Vec<String>, Refused> {
    let mut words = Vec::new();
    for arg in args {
        if let Effect::Widens(widening) = arg.effect()
            && !asked.asks(widening)
        {
            return Err(Refused::Widens(widening));
        }
        words.extend(arg.words()?);
    }
    let agent = args.iter().any(|arg| matches!(arg, Arg::Agent(_)));
    let agents = args.iter().any(|arg| matches!(arg, Arg::Agents(_)));
    if agent != agents {
        return Err(Refused::Unpaired);
    }
    Ok(words)
}
