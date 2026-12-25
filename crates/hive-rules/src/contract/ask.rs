//! What passes a point, as a rule sees it.

use hive_core::event::tool::ToolClass;
use hive_core::id::{AgentId, ExternalId, NodeId, RunId, SessionId, TurnId};
use hive_core::name::{HarnessName, RoleName};
use hive_core::placement::DialSetting;
use hive_core::time::Timestamp;
use serde_json::value::RawValue;

use super::point::Point;

/// What passes a point, and what the answer may do there. An adapter makes it from what its hook
/// was given, or the tool gateway from a call to a server behind it.
///
/// Its texts are what the harness gave, as it gave them: a rule of the sanitizer, which comes
/// first, checks them before any other rule reads them. Outside text reaches a rule only inside an
/// ask. The ask carries the time, so a rule reads no clock.
#[derive(Clone, PartialEq, Eq, Debug)]
#[non_exhaustive]
pub struct Ask {
    /// The point.
    pub point: Point,
    /// Who asks: a hook or the tool gateway.
    pub through: Through,
    /// When it passed the point, as the asker's clock gave it.
    pub at: Timestamp,
    /// The node it passed on.
    pub node: NodeId,
    /// The harness, where a hook asks.
    pub harness: Option<HarnessName>,
    /// The run, as far as it is known.
    pub run: Option<RunId>,
    /// The agent, as far as it is known.
    pub agent: Option<AgentId>,
    /// The session, as far as it is known.
    pub session: Option<SessionId>,
    /// The turn, as far as it is known.
    pub turn: Option<TurnId>,
    /// What passes.
    pub subject: Subject,
    /// What the harness lets the answer do at this point, and whether whoever asks can start a use of
    /// a template. The list takes no more than the most that the point lets an answer do
    /// ([`Point::most`]), whatever this says.
    pub can: Can,
    /// What a worker will start on by the call that passes, where that call spawns one and whoever
    /// asks looked for it. `None` of every other ask, and of one that nobody looked for.
    ///
    /// The call need not say it: where it names no model, the definition of the worker's type gives
    /// one, else the agent that spawns it. So a rule that reads the call alone misses the worker that
    /// starts on a model by its definition. A rule that rewrites the call says what this is after it
    /// ([`super::Rule::starts_on`]), and every later rule is given that.
    pub starts_on: Option<StartsOn>,
}

impl Ask {
    /// An ask of a point, with nothing known of its tree, that the answer may only let pass.
    pub fn new(
        point: Point,
        through: Through,
        at: Timestamp,
        node: NodeId,
        subject: Subject,
    ) -> Self {
        Self {
            point,
            through,
            at,
            node,
            harness: None,
            run: None,
            agent: None,
            session: None,
            turn: None,
            subject,
            can: Can::default(),
            starts_on: None,
        }
    }
}

/// What a worker will start on ([`Ask::starts_on`]).
#[derive(Clone, PartialEq, Eq, Debug)]
#[non_exhaustive]
pub enum StartsOn {
    /// This model.
    Model {
        /// The model: by its id where it is known, and else by the name that was said of it.
        model: DialSetting,
        /// What says it.
        by: SaidBy,
    },
    /// Nobody knows it, as where a definition does not read. It is said and never guessed: a rule
    /// that looks for a model does not match by it, and the worker may still start on that model.
    NotKnown,
}

impl StartsOn {
    /// The model, where it is known.
    pub fn model(&self) -> Option<&DialSetting> {
        match self {
            Self::Model { model, .. } => Some(model),
            Self::NotKnown => None,
        }
    }
}

/// What says the model that a worker will start on.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[non_exhaustive]
pub enum SaidBy {
    /// The call that spawns it.
    Call,
    /// The definition of its type.
    Definition,
    /// The agent that spawns it, whose model a worker of no model of its own takes.
    Agent,
}

/// Who asks.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Through {
    /// The one hook handler of a harness.
    Hook,
    /// The tool gateway, in front of MCP servers.
    Gateway,
}

/// What passes a point. Each point has one subject: a prompt for a prompt submitted, a tool call
/// for a tool about to run and a permission requested, and so on.
///
/// Two subjects are equal where their texts are equal byte for byte.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub enum Subject {
    /// A prompt.
    Prompt {
        /// Its text.
        text: String,
        /// Who put it in.
        typed: Typed,
    },
    /// A tool call, about to run or asking for a yes.
    ToolCall {
        /// The tool as the harness names it.
        tool: ExternalId,
        /// Its class, where the adapter knows the tool.
        class: Option<ToolClass>,
        /// Its input, as the harness gave it.
        input: Box<RawValue>,
    },
    /// A tool's result.
    ToolResult {
        /// The tool as the harness names it.
        tool: ExternalId,
        /// Its class, where the adapter knows the tool.
        class: Option<ToolClass>,
        /// The result, as the harness gave it.
        output: Box<RawValue>,
    },
    /// A worker about to start.
    Spawn {
        /// The role it is spawned for, where the spawn names one Hive knows.
        role: Option<RoleName>,
        /// The model the spawn names, where it names one.
        model: Option<DialSetting>,
        /// The spawn's input, as the harness gave it.
        input: Box<RawValue>,
    },
    /// A point of the session or the run with nothing more to say: a worker stopped, idle,
    /// compaction, a rotation, a close, done, a run's start or end.
    Lifecycle,
}

impl Subject {
    /// The subject with its rewritable part replaced: the input of a tool call or a spawn, or the
    /// output of a tool's result. A prompt and a point of the lifecycle hold nothing that a
    /// rewrite can replace, so they give `None`, and a rewrite of them is one that the point
    /// cannot take.
    pub fn rewritten(&self, with: &RawValue) -> Option<Self> {
        let with = || with.to_owned();
        match self {
            Self::ToolCall { tool, class, .. } => Some(Self::ToolCall {
                tool: tool.clone(),
                class: class.clone(),
                input: with(),
            }),
            Self::ToolResult { tool, class, .. } => Some(Self::ToolResult {
                tool: tool.clone(),
                class: class.clone(),
                output: with(),
            }),
            Self::Spawn { role, model, .. } => Some(Self::Spawn {
                role: role.clone(),
                model: model.clone(),
                input: with(),
            }),
            Self::Prompt { .. } | Self::Lifecycle => None,
        }
    }
}

impl PartialEq for Subject {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (
                Self::Prompt { text, typed },
                Self::Prompt {
                    text: other_text,
                    typed: other_typed,
                },
            ) => text == other_text && typed == other_typed,
            (
                Self::ToolCall { tool, class, input },
                Self::ToolCall {
                    tool: other_tool,
                    class: other_class,
                    input: other_input,
                },
            )
            | (
                Self::ToolResult {
                    tool,
                    class,
                    output: input,
                },
                Self::ToolResult {
                    tool: other_tool,
                    class: other_class,
                    output: other_input,
                },
            ) => tool == other_tool && class == other_class && input.get() == other_input.get(),
            (
                Self::Spawn { role, model, input },
                Self::Spawn {
                    role: other_role,
                    model: other_model,
                    input: other_input,
                },
            ) => role == other_role && model == other_model && input.get() == other_input.get(),
            (Self::Lifecycle, Self::Lifecycle) => true,
            _ => false,
        }
    }
}

impl Eq for Subject {}

/// Who put a prompt in.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Typed {
    /// The person typed it.
    Person,
    /// Nobody typed it: Hive, an agent, a schedule or a replay put it in.
    Nobody,
}

/// What the answer may do at a point: what the harness lets it do, from its adapter's declaration,
/// and whether whoever asks can start a use of a template. The default lets the answer do nothing
/// but let it pass.
///
/// An answer never holds more than its point can take: no refusal where it cannot refuse, no hold
/// where it cannot hold, no rewrite where it cannot rewrite, no context where it cannot add
/// context, and no template to start where whoever asks can start none.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Default, Debug)]
#[non_exhaustive]
pub struct Can {
    /// Refuse what passes, with a reason the agent can read.
    pub refuse: bool,
    /// Hold it until an answer comes. A raise of a needs-you item holds as well.
    pub hold: bool,
    /// Rewrite it: a tool's input, a spawn, or a tool's result where the harness lets a hook
    /// change the result of its own tools ([`Subject::rewritten`]).
    pub rewrite: bool,
    /// Add context for the agent.
    pub add_context: bool,
    /// Ask for a use of a template: whoever asks can start one, and holds what passes until it
    /// ended ([`Done::Starts`](super::Done::Starts)). A hook never can, since the harness waits
    /// for it. Whoever holds the state of a run or of an agent can, at a point of minutes.
    pub start: bool,
}

impl Can {
    /// What a point lets the answer do, where whoever asks can start no template.
    pub const fn new(refuse: bool, hold: bool, rewrite: bool, add_context: bool) -> Self {
        Self {
            refuse,
            hold,
            rewrite,
            add_context,
            start: false,
        }
    }

    /// This, where whoever asks can start a use of a template and holds what passes until it ended
    /// ([`Can::start`]).
    #[must_use]
    pub const fn starting(self) -> Self {
        Self {
            start: true,
            ..self
        }
    }

    /// What this and the other both let the answer do.
    pub const fn and(self, other: Self) -> Self {
        Self {
            refuse: self.refuse && other.refuse,
            hold: self.hold && other.hold,
            rewrite: self.rewrite && other.rewrite,
            add_context: self.add_context && other.add_context,
            start: self.start && other.start,
        }
    }

    /// Whether the other lets the answer do everything that this lets it do.
    pub const fn within(self, other: Self) -> bool {
        (!self.refuse || other.refuse)
            && (!self.hold || other.hold)
            && (!self.rewrite || other.rewrite)
            && (!self.add_context || other.add_context)
            && (!self.start || other.start)
    }
}
