//! The router's enforcement at the spawn of a worker (`docs/concepts/router.md`, Three levels of
//! control, and `docs/concepts/interceptor.md`).
//!
//! A coordinator that spawns a worker by its harness's own means names a model, or none, and so
//! chooses what the worker costs. [`SpawnRule`] stands on the point where a tool is about to run and
//! reads the call that spawns one ([`SPAWNS`]). What becomes of the spawn is not the rule's to say:
//! it asks the daemon through [`Spawns`], which knows the session, the policy and the budgets, and
//! answers what [`worker`] decided.
//!
//! | What became of it | What the rule answers |
//! |---|---|
//! | the worker runs by a definition that Hive wrote for its role, with the routed tier's model and effort | the call without the model and the effort that it names, so that the definition's stand |
//! | the worker runs at the routed tier | the call with the model and the effort of that tier |
//! | the placement is only advised | the call as it is, with the advice as context for the coordinator |
//! | the work is refused | a refusal with its reason, which the coordinator reads |
//!
//! The rule answers nothing where Hive knows nothing of the session, where the person started the
//! session by hand, and where the call already says what it would be rewritten to. It changes the
//! model and the effort of a call, both of which win over the definition of the worker, and keeps
//! every other member byte for byte: no number is rounded, and a text that no reader of Rust takes, as
//! a prompt that was cut inside a character, is no way past the router.
//!
//! **What nobody could ask.** A worker is placed also where a limit that may hold it is not known, as
//! where a project file does not read. A verdict that rewrites a call has no room for words, so a second
//! rule, [`NoteRule`], stands right after the first and adds them as context for the coordinator. It asks
//! about the call as the first rule left it, and says nothing where the call does not say what the
//! router answered, as where that answer came too late.
//!
//! **What the worker starts on after a rewrite.** A rule of the person may look for a model, and stands
//! after this one. A rewrite may take the model out of the call and leave it to the definition of the
//! type, so the call alone does not say it. The rule says it beside each rewrite
//! ([`Spawns::starts_on`]), and where the daemon cannot say it, that nobody knows it: what was known
//! of the call before the rewrite is true no longer.
//!
//! It fails open: where Hive cannot be reached the worker starts as the coordinator asked, as the
//! page of the interceptor says of a rule that saves money.
//!
//! **While what some events of the log said is lost** the rule answers as ever, and the person is asked after the
//! whole list ([`lost`]).
//!
//! **A call that runs a script** ([`SCRIPT`]) starts as many workers as the script asks for, each with
//! no call of its own. A reached budget refuses the call, and an account that the project may not use
//! refuses it or is said, as for a worker. Nothing else becomes of the call: no worker of it is placed
//! here.
//!
//! **A worker that runs in the cloud** ([`Spawn::cloud`]) leaves no request in a transcript of this
//! machine, so no budget counts what it spends. Where a budget holds the work, its call is refused at
//! `enforce` and the coordinator reads the same at `advise`. Its tier is never applied, since nobody
//! can say that the call sets it there.
//!
//! **What it does not read.** Claude Code starts workers in other ways as well: a skill may run in a
//! worker of its own, and a message wakes a worker that had finished. No such worker is placed here, and
//! none is stopped by a reached budget (`docs/concepts/router.md` says what holds for each).

use std::fmt;
use std::sync::Arc;

use hive_claude::versions::worker::is_fork;
use hive_core::event::placement::Level;
use hive_core::id::{AgentId, SessionId};
use hive_core::name::RuleName;
use hive_core::time::Timestamp;
use hive_rules::contract::{
    Action, Answered, Ask, Point, Rule, Runner, StartsOn, Subject, Unreachable, Verdict,
};
use serde::de::{Deserialize, Deserializer, MapAccess, Visitor};
use serde_json::value::{RawValue, to_raw_value};

pub mod launch;
pub mod lost;
pub mod record;
pub mod worker;

/// The name of the rule in the list.
pub const NAME: &str = "router";

/// The name of the rule that says what the router could not ask.
pub const NOTE: &str = "router-note";

/// The tools whose call spawns a worker, as Claude Code names them: the second is the name that
/// versions before it gave the tool.
pub const SPAWNS: [&str; 2] = ["Agent", "Task"];

/// The tool whose call runs a script that starts workers, as Claude Code names it.
pub const SCRIPT: &str = "Workflow";

/// The member of the call that names the worker's model.
const MODEL: &str = "model";

/// The member of the call that names the worker's effort. Claude Code reads it since 2.1.292, which
/// is older than every version that Hive is tested with.
const EFFORT: &str = "effort";

/// The member of the call that names the type of the worker.
const TYPE: &str = "subagent_type";

/// The member of the call that says where the worker runs apart from its session.
const ISOLATION: &str = "isolation";

/// What [`ISOLATION`] says of a worker that runs in the cloud, in a session of its own.
const CLOUD: &str = "remote";

/// A worker that a session is about to spawn.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Spawn {
    /// The session that spawns it.
    pub session: SessionId,
    /// The agent that spawns it, as far as it is known.
    pub agent: Option<AgentId>,
    /// When it asked.
    pub at: Timestamp,
    /// The level of the router in the list that asks. So a worker is decided at the level of the list
    /// that its call is answered by, also where the person changes the level meanwhile.
    pub level: Level,
    /// The type of the worker.
    pub of: WorkerType,
    /// The model that the call names.
    pub model: Option<String>,
    /// The effort that the call names.
    pub effort: Option<String>,
    /// Whether the worker runs in the cloud, as the call says it.
    pub cloud: bool,
    /// Whether the call runs a script that starts workers ([`SCRIPT`]). It names no type, no model and
    /// no effort, and nothing but a refusal and an advice can become of it.
    pub script: bool,
}

/// The type of a worker, as its call names it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum WorkerType {
    /// The call names none, and the harness takes its plain one.
    Plain,
    /// This one.
    Named(String),
    /// What stands in the call is no text that Rust can hold, as a number or a name with half of a
    /// character. Nobody can say which type it is, or that it is no fork.
    Unread,
}

impl WorkerType {
    /// Whether the worker is a fork: one that goes on with the conversation of the agent that spawns
    /// it. It runs on the model of that agent, whatever its call names. The adapter says which names of
    /// a type Claude Code takes for one ([`hive_claude::versions::worker::is_fork`]).
    pub fn is_fork(&self) -> bool {
        matches!(self, Self::Named(name) if is_fork(name))
    }
}

/// What becomes of a spawn.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Becomes {
    /// The worker's definition is Hive's own and holds the model and the effort of its tier.
    Defined,
    /// The worker runs at this model and this effort, as the harness's call names them. The effort
    /// is `None` where the model has none to set.
    Dial {
        /// The model.
        model: String,
        /// The effort.
        effort: Option<String>,
    },
    /// The placement is advised, in these words.
    Advised(String),
    /// The worker is refused, for this reason.
    Refused(String),
}

/// What the rule asks the daemon.
pub trait Spawns: Send + Sync {
    /// What becomes of a spawn, or `None` where Hive leaves it as it is. The daemon keeps what it
    /// has to record of its answer.
    fn becomes(&self, spawn: &Spawn) -> Option<Becomes>;

    /// What nobody could hold a worker to that [`Self::becomes`] placed at the model and the effort of
    /// `spawn`, the same spawn with its call as it was rewritten. `None` where each limit was asked, or
    /// where this call does not say what became of the spawn.
    fn unasked(&self, _spawn: &Spawn) -> Option<String> {
        None
    }

    /// What the worker of `spawn` starts on, whose call was rewritten to what [`Self::becomes`]
    /// answered for this spawn.
    fn starts_on(&self, _spawn: &Spawn) -> StartsOn {
        StartsOn::NotKnown
    }
}

/// The router where no session is placed, as for a command that reads the list of the rules: it
/// leaves every spawn as it is.
pub struct NoSpawns;

impl Spawns for NoSpawns {
    fn becomes(&self, _: &Spawn) -> Option<Becomes> {
        None
    }
}

/// The rule of the router at a spawn.
pub struct SpawnRule {
    name: RuleName,
    level: Level,
    spawns: Arc<dyn Spawns>,
}

impl SpawnRule {
    /// The rule at a level of the router, asking `spawns`.
    pub fn new(level: Level, spawns: Arc<dyn Spawns>) -> Self {
        let name = NAME
            .parse()
            .unwrap_or_else(|error| unreachable!("{NAME} is a name of a rule: {error:?}"));
        Self {
            name,
            level,
            spawns,
        }
    }
}

impl Rule for SpawnRule {
    fn name(&self) -> &RuleName {
        &self.name
    }

    fn points(&self) -> &[Point] {
        &[Point::ToolAboutToRun]
    }

    fn runs(&self) -> Runner {
        Runner::Code
    }

    fn reports_only(&self) -> bool {
        false
    }

    fn unreachable(&self) -> Unreachable {
        Unreachable::Open
    }

    fn answered(&self) -> Answered {
        Answered::Home
    }

    fn evaluate(&self, ask: &Ask) -> Option<Verdict> {
        let (call, spawn) = spawn_of(ask, self.level)?;
        let becomes = self.spawns.becomes(&spawn)?;
        let action = match becomes {
            Becomes::Refused(reason) => Action::Deny { reason },
            Becomes::Advised(text) => Action::AddContext { text },
            // The members of a script are none of a worker.
            _ if spawn.script => return None,
            Becomes::Defined => call.with(None, None)?,
            Becomes::Dial { model, effort } => call.with(Some(&model), effort.as_deref())?,
        };
        Some(Verdict::Act(action))
    }

    fn starts_on(&self, ask: &Ask) -> Option<StartsOn> {
        let (_, spawn) = spawn_of(ask, self.level)?;
        Some(self.spawns.starts_on(&spawn))
    }
}

/// The rule that says what the router could not ask about a worker whose call it rewrote.
pub struct NoteRule {
    name: RuleName,
    level: Level,
    spawns: Arc<dyn Spawns>,
}

impl NoteRule {
    /// The rule at the level of the router and with the same `spawns` as [`SpawnRule`].
    pub fn new(level: Level, spawns: Arc<dyn Spawns>) -> Self {
        let name = NOTE
            .parse()
            .unwrap_or_else(|error| unreachable!("{NOTE} is a name of a rule: {error:?}"));
        Self {
            name,
            level,
            spawns,
        }
    }
}

impl Rule for NoteRule {
    fn name(&self) -> &RuleName {
        &self.name
    }

    fn points(&self) -> &[Point] {
        &[Point::ToolAboutToRun]
    }

    fn runs(&self) -> Runner {
        Runner::Code
    }

    fn reports_only(&self) -> bool {
        false
    }

    fn unreachable(&self) -> Unreachable {
        Unreachable::Open
    }

    fn answered(&self) -> Answered {
        Answered::Home
    }

    fn evaluate(&self, ask: &Ask) -> Option<Verdict> {
        let (_, spawn) = spawn_of(ask, self.level)?;
        let text = self.spawns.unasked(&spawn)?;
        Some(Verdict::Act(Action::AddContext { text }))
    }
}

/// The spawn that an ask is of, for a list at `level`, or `None` where the ask is of no call that starts
/// a worker, or Hive does not know the session.
pub fn spawned(ask: &Ask, level: Level) -> Option<Spawn> {
    spawn_of(ask, level).map(|(_, spawn)| spawn)
}

/// The spawn that an ask is of, with its call, or `None` where the ask is of no call that starts a
/// worker, or Hive does not know the session.
fn spawn_of(ask: &Ask, level: Level) -> Option<(Call, Spawn)> {
    let Subject::ToolCall { tool, input, .. } = &ask.subject else {
        return None;
    };
    let script = tool.as_str() == SCRIPT;
    if !script && !SPAWNS.contains(&tool.as_str()) {
        return None;
    }
    // What is no object is no call of the tool, and the harness refuses it.
    let call: Call = serde_json::from_str(input.get()).ok()?;
    let own = |member: Option<String>| member.filter(|_| !script);
    let spawn = Spawn {
        session: ask.session?,
        agent: ask.agent,
        at: ask.at,
        level,
        of: if script {
            WorkerType::Plain
        } else {
            call.kind()
        },
        model: own(call.said(MODEL)),
        effort: own(call.said(EFFORT)),
        cloud: own(call.said(ISOLATION)).as_deref() == Some(CLOUD),
        script,
    };
    Some((call, spawn))
}

/// The call of a tool: its members as the harness gave them, each name and each value byte for byte.
struct Call(Vec<(Box<RawValue>, Box<RawValue>)>);

impl<'de> Deserialize<'de> for Call {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Members;

        impl<'de> Visitor<'de> for Members {
            type Value = Call;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("the members of a call")
            }

            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Call, A::Error> {
                let mut members = Vec::new();
                while let Some(member) = map.next_entry()? {
                    members.push(member);
                }
                Ok(Call(members))
            }
        }

        deserializer.deserialize_map(Members)
    }
}

impl Call {
    /// The values of a member, of which the harness takes the last.
    fn of<'a>(&'a self, member: &'a str) -> impl DoubleEndedIterator<Item = &'a RawValue> {
        let named = move |(name, _): &&(Box<RawValue>, Box<RawValue>)| is(name, member);
        self.0.iter().filter(named).map(|(_, value)| &**value)
    }

    /// The text of a member, or `None` where the call has none.
    fn said(&self, member: &str) -> Option<String> {
        serde_json::from_str(self.of(member).next_back()?.get()).ok()
    }

    /// The type that the call names.
    fn kind(&self) -> WorkerType {
        let Some(kind) = self.of(TYPE).next_back() else {
            return WorkerType::Plain;
        };
        serde_json::from_str(kind.get()).map_or(WorkerType::Unread, WorkerType::Named)
    }

    /// Whether the call says this of a member already, and says it once.
    fn says(&self, member: &str, wanted: Option<&str>) -> bool {
        self.of(member).count() == usize::from(wanted.is_some())
            && self.said(member).as_deref() == wanted
    }

    /// The call with this model and this effort, or with none, and nothing else changed, or `None`
    /// where it says so already.
    fn with(mut self, model: Option<&str>, effort: Option<&str>) -> Option<Action> {
        if self.says(MODEL, model) && self.says(EFFORT, effort) {
            return None;
        }
        self.0
            .retain(|(name, _)| !is(name, MODEL) && !is(name, EFFORT));
        let members = self.0.iter().map(|(name, value)| (name.get(), value.get()));
        let mut members: Vec<String> = members
            .map(|(name, value)| [name, value].join(":"))
            .collect();
        for (name, value) in [(MODEL, model), (EFFORT, effort)] {
            if let Some(value) = value {
                members.push(
                    [
                        to_raw_value(name).ok()?.get(),
                        to_raw_value(value).ok()?.get(),
                    ]
                    .join(":"),
                );
            }
        }
        let with = RawValue::from_string(format!("{{{}}}", members.join(","))).ok()?;
        Some(Action::Rewrite { with })
    }
}

/// Whether the name of a member, as the harness wrote it, is this one.
fn is(name: &RawValue, member: &str) -> bool {
    serde_json::from_str::<String>(name.get()).is_ok_and(|name| name == member)
}

#[cfg(test)]
mod tests;
