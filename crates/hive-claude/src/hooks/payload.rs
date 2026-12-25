//! The keys of each point that an event takes, and no other.
//!
//! The fields are those of the page "Hooks reference" (<https://code.claude.com/docs/en/hooks>),
//! read on 2026-12-14, and of the recorded sessions of releases 2.1.332 and 2.1.346. Where the two
//! differ, the reading follows the recordings and takes a key as optional: the recorded
//! `SessionStart` has no `permission_mode`, and `PermissionRequest` has no `tool_use_id`, as the
//! page says too.
//!
//! What an ask of the rule list takes of what was said is read apart, in [`super::ask`].
//!
//! No type here has a field for a prompt's text, a tool's input or result, a message, a summary
//! or an error's details. serde skips every key that a type does not name, so what was said is
//! never read into a value, and a release that adds a key changes nothing. Of a prompt the reading
//! takes one fact, whether its text begins with the tag of the notice of a task
//! ([`TASK_NOTIFICATION`]), and keeps nothing of the text. Of the input and the result of a tool
//! it takes a few keys: the name of a skill and whether the skill loaded, and of a task of the
//! harness's own list its id and its status ([`TaskKeys`]), never its subject or its description.
//! Of what goes on in the background of a session when its turn ends it takes the kind of each piece of
//! work and the number of the prompts that wait, and nothing else of either ([`Payload::Stopped`]).
//! It walks past the rest, so that a result of any form, an object or the list of blocks that a
//! tool of an MCP server gives, reads alike.
//!
//! The keys of the common part are read as B07 read them: an input whose `hook_event_name` or
//! `session_id` is no text is no input of a hook. Every key of a point is read leniently: a key
//! of another form than the reading takes reads as absent, so that a release that changes the form
//! of a key that a reading only may use loses that reading and no other.
//!
//! Half of a character, which the harness writes as an escape where a text was cut, is read as U+FFFD
//! in every key, common or of a point ([`made_whole`]). JSON takes such an escape and no text of Rust
//! holds one, so that without this the whole input would not read, whatever key held it.

use core::fmt;
use core::marker::PhantomData;
use std::borrow::Cow;

use hive_core::cost::Count;
use hive_core::event::turn::{BackgroundKind, GoesOn};
use hive_rules::guard::halves::made_whole;
use serde::Deserialize;
use serde::de::{self, Deserializer, IgnoredAny, MapAccess, SeqAccess, Visitor};

use super::point::HookPoint;

/// The tag with which the harness begins the text of a prompt that it submits itself, as the
/// notice that a task in the background ended. A prompt that begins otherwise was typed.
pub const TASK_NOTIFICATION: &str = "<task-notification>";

/// The reason of an interrupt at which the person refused the question of a call, as the
/// recording of release 2.1.346 and the page name it. The other reasons are `stop`, `rewind` and
/// `other`.
pub const PERMISSION_DENIED: &str = "permission_denied";

/// The kinds of work in the background, by the words of the page (Stop input). The page says that the
/// harness gives a word of its own for a kind that it does not name there.
const BACKGROUND: [(&str, BackgroundKind); 7] = [
    ("shell", BackgroundKind::Command),
    ("subagent", BackgroundKind::Worker),
    ("monitor", BackgroundKind::Monitor),
    ("workflow", BackgroundKind::Workflow),
    ("teammate", BackgroundKind::Teammate),
    ("cloud session", BackgroundKind::CloudSession),
    ("MCP task", BackgroundKind::ToolTask),
];

/// The keys that every input carries, or may.
#[derive(Clone, PartialEq, Eq, Debug, Deserialize)]
pub struct Common {
    /// The point, as the harness names it.
    pub hook_event_name: String,
    /// The harness's id of the session.
    pub session_id: String,
    /// The id of the prompt that the input falls under. The harness gives none before the first
    /// prompt of a session, or of a session taken up again.
    #[serde(default)]
    pub prompt_id: Option<String>,
    /// The folder of the session.
    #[serde(default)]
    pub cwd: Option<String>,
    /// The id of the sub-agent that the hook fires in.
    #[serde(default)]
    pub agent_id: Option<String>,
    /// The type of that sub-agent.
    #[serde(default)]
    pub agent_type: Option<String>,
}

/// What each point adds to [`Common`].
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Payload {
    /// `SessionStart`: `startup`, `resume`, `clear`, `compact` or `fork`, and the model.
    Start {
        /// Why the session starts.
        source: Option<String>,
        /// The model's id.
        model: Option<String>,
    },
    /// `SessionEnd`. Its `reason` changes nothing: every end that the harness reports is
    /// `closed`.
    End,
    /// `UserPromptSubmit`. The prompt's text is not kept.
    Prompt {
        /// Whether the text begins with [`TASK_NOTIFICATION`]: a prompt that the harness submitted
        /// as the notice of a task, and not one that was typed.
        notice: bool,
    },
    /// `UserPromptExpansion`. The arguments of the command and the expanded prompt are not read.
    Expansion {
        /// `slash_command` or `mcp_prompt`.
        expansion_type: Option<String>,
        /// The command, as the person typed it without its slash.
        command_name: Option<String>,
    },
    /// `PreToolUse`.
    ToolCall {
        /// The tool's name.
        tool_name: Option<String>,
        /// The id of the call.
        tool_use_id: Option<String>,
        /// The name of the MCP server of the tool.
        server: Option<String>,
    },
    /// `PostToolUse`.
    ToolDone {
        /// The tool's name.
        tool_name: Option<String>,
        /// The id of the call.
        tool_use_id: Option<String>,
        /// How long the tool ran, in milliseconds.
        duration_ms: Option<u64>,
        /// The skill of a call of `Skill`: `tool_input.skill`.
        skill: Option<String>,
        /// Whether the skill of a call of `Skill`, or the change of a call of `TaskUpdate`, took:
        /// `tool_response.success`.
        success: Option<bool>,
        /// What a call of a tool of the harness's own list of tasks says of a task.
        task: TaskKeys,
    },
    /// `PostToolUseFailure`. The error's text is not read.
    ToolFailed {
        /// The tool's name.
        tool_name: Option<String>,
        /// The id of the call.
        tool_use_id: Option<String>,
        /// Whether the failure reached the harness as an abort.
        is_interrupt: Option<bool>,
        /// How long the tool ran, in milliseconds.
        duration_ms: Option<u64>,
    },
    /// `PermissionRequest`. It names no id of the call.
    PermissionAsked {
        /// The tool's name.
        tool_name: Option<String>,
        /// The name of the MCP server of the tool.
        server: Option<String>,
    },
    /// `PermissionDenied`. The reason is not read.
    PermissionDenied {
        /// The tool's name.
        tool_name: Option<String>,
        /// The id of the call.
        tool_use_id: Option<String>,
    },
    /// `SubagentStart` and `SubagentStop`: their keys are in [`Common`].
    Worker,
    /// `Stop`: what goes on or waits in the session after the turn. `None` where the input lacks one of the
    /// two lists that say it, as where the harness could not ask: that is not said, and never nothing.
    Stopped {
        /// The work in the background by its kind, and the number of the prompts that wait.
        goes_on: Option<GoesOn>,
    },
    /// `StopFailure`: the name of the error, such as `rate_limit`, and never its details.
    StopFailed {
        /// The error's name.
        error: Option<String>,
    },
    /// `Interrupt`: who interrupted, and whether the person refused a question. Of the reason
    /// the reading takes one fact and keeps no word: whether it is [`PERMISSION_DENIED`].
    Interrupted {
        /// Who interrupted: `user`, `session` or `system`.
        source: Option<String>,
        /// Whether the reason is [`PERMISSION_DENIED`]: the person refused the question of a call.
        refused: bool,
    },
    /// `PostCompact`. The summary and the trigger are not read.
    Compacted,
}

/// What a call of a tool of the harness's own list of tasks says of a task: its id and its status,
/// and never its subject or its description, which are the model's text.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct TaskKeys {
    /// The id in the list of the task that a call of `TaskCreate` made: `tool_response.task.id`.
    pub made: Option<String>,
    /// The id in the list of the task that a call of `TaskUpdate` changed: `tool_input.taskId`.
    pub changed: Option<String>,
    /// The status that a call of `TaskUpdate` asked for: `tool_input.status`.
    pub asked: Option<String>,
    /// The status that the call gave the task: `tool_response.statusChange.to`.
    pub to: Option<String>,
}

/// Why an input is not read: it is no JSON of a hook, or of a point that the adapter does not read.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum NotRead {
    /// The bytes are no input of a hook.
    NotAHook,
    /// The input is of a point that the adapter does not read, by the name that it gave.
    Point(String),
}

/// The input with U+FFFD in place of each half of a character ([`made_whole`]). An input that is no
/// UTF-8 stays as it is.
fn whole(bytes: &[u8]) -> Cow<'_, [u8]> {
    match core::str::from_utf8(bytes).map(made_whole) {
        Ok(Cow::Owned(text)) => Cow::Owned(text.into_bytes()),
        Ok(Cow::Borrowed(_)) | Err(_) => Cow::Borrowed(bytes),
    }
}

/// Reads one input: its point, its common keys and what its point adds.
pub fn read(bytes: &[u8]) -> Result<(HookPoint, Common, Payload), NotRead> {
    let bytes = &*whole(bytes);
    let common: Common = serde_json::from_slice(bytes).map_err(|_| NotRead::NotAHook)?;
    let Some(point) = HookPoint::named(&common.hook_event_name) else {
        return Err(NotRead::Point(common.hook_event_name));
    };
    let payload = match point {
        HookPoint::SessionStart => {
            let keys: StartKeys = keys(bytes)?;
            Payload::Start {
                source: keys.source.text(),
                model: keys.model.text(),
            }
        }
        HookPoint::SessionEnd => Payload::End,
        HookPoint::UserPromptSubmit => {
            let keys: PromptKeys = keys(bytes)?;
            Payload::Prompt {
                notice: keys.prompt.0,
            }
        }
        HookPoint::UserPromptExpansion => {
            let keys: ExpansionKeys = keys(bytes)?;
            Payload::Expansion {
                expansion_type: keys.expansion_type.text(),
                command_name: keys.command_name.text(),
            }
        }
        HookPoint::PreToolUse => {
            let keys: CallKeys = keys(bytes)?;
            Payload::ToolCall {
                tool_name: keys.tool_name.text(),
                tool_use_id: keys.tool_use_id.text(),
                server: keys.mcp_server.0.text(),
            }
        }
        HookPoint::PermissionRequest => {
            let keys: CallKeys = keys(bytes)?;
            Payload::PermissionAsked {
                tool_name: keys.tool_name.text(),
                server: keys.mcp_server.0.text(),
            }
        }
        HookPoint::PermissionDenied => {
            let keys: CallKeys = keys(bytes)?;
            Payload::PermissionDenied {
                tool_name: keys.tool_name.text(),
                tool_use_id: keys.tool_use_id.text(),
            }
        }
        HookPoint::PostToolUse => {
            let keys: DoneKeys = keys(bytes)?;
            let (input, response) = (keys.tool_input.0, keys.tool_response.0);
            Payload::ToolDone {
                tool_name: keys.tool_name.text(),
                tool_use_id: keys.tool_use_id.text(),
                duration_ms: keys.duration_ms.whole(),
                skill: input.skill.text(),
                success: response.success.flag(),
                task: TaskKeys {
                    made: response.task.text(),
                    changed: input.task_id.text(),
                    asked: input.status.text(),
                    to: response.to.text(),
                },
            }
        }
        HookPoint::PostToolUseFailure => {
            let keys: FailedKeys = keys(bytes)?;
            Payload::ToolFailed {
                tool_name: keys.tool_name.text(),
                tool_use_id: keys.tool_use_id.text(),
                is_interrupt: keys.is_interrupt.flag(),
                duration_ms: keys.duration_ms.whole(),
            }
        }
        HookPoint::SubagentStart | HookPoint::SubagentStop => Payload::Worker,
        HookPoint::Stop => {
            let keys: StoppedKeys = keys(bytes)?;
            Payload::Stopped {
                goes_on: keys.goes_on(),
            }
        }
        HookPoint::StopFailure => {
            let keys: StopFailedKeys = keys(bytes)?;
            Payload::StopFailed {
                error: keys.error.text(),
            }
        }
        HookPoint::Interrupt => {
            let keys: InterruptKeys = keys(bytes)?;
            Payload::Interrupted {
                source: keys.source.text(),
                refused: keys.reason.text().as_deref() == Some(PERMISSION_DENIED),
            }
        }
        HookPoint::PostCompact => Payload::Compacted,
    };
    Ok((point, common, payload))
}

/// The keys of a point, from an input whose common keys read. Every key of a point is lenient, so
/// this fails only where the input is no object, which its common keys already ruled out.
fn keys<'de, T: Deserialize<'de>>(bytes: &'de [u8]) -> Result<T, NotRead> {
    serde_json::from_slice(bytes).map_err(|_| NotRead::NotAHook)
}

/// The keys of `SessionStart`.
#[derive(Deserialize)]
struct StartKeys {
    #[serde(default)]
    source: Leaf,
    #[serde(default)]
    model: Leaf,
}

/// The key of `UserPromptSubmit`: only whether its prompt is a notice.
#[derive(Deserialize)]
struct PromptKeys {
    #[serde(default)]
    prompt: Notice,
}

/// The keys of `UserPromptExpansion`.
#[derive(Deserialize)]
struct ExpansionKeys {
    #[serde(default)]
    expansion_type: Leaf,
    #[serde(default)]
    command_name: Leaf,
}

/// The keys of a point before a call ends: `PreToolUse`, `PermissionRequest` and
/// `PermissionDenied`.
#[derive(Deserialize)]
struct CallKeys {
    #[serde(default)]
    tool_name: Leaf,
    #[serde(default)]
    tool_use_id: Leaf,
    #[serde(default)]
    mcp_server: Under<Name>,
}

/// The keys of `PostToolUse`.
#[derive(Deserialize)]
struct DoneKeys {
    #[serde(default)]
    tool_name: Leaf,
    #[serde(default)]
    tool_use_id: Leaf,
    #[serde(default)]
    duration_ms: Leaf,
    #[serde(default)]
    tool_input: Within<InputKeys>,
    #[serde(default)]
    tool_response: Within<ResponseKeys>,
}

/// The keys of `tool_input` of `PostToolUse`: the skill of a call of `Skill`, and the task and the
/// status of a call of `TaskUpdate`.
#[derive(Default)]
struct InputKeys {
    skill: Leaf,
    task_id: Leaf,
    status: Leaf,
}

impl Keys for InputKeys {
    fn take<'de, A: MapAccess<'de>>(&mut self, key: &str, map: &mut A) -> Result<bool, A::Error> {
        let slot = match key {
            "skill" => &mut self.skill,
            "taskId" => &mut self.task_id,
            "status" => &mut self.status,
            _ => return Ok(false),
        };
        if *slot != Leaf::Other {
            return Ok(false);
        }
        *slot = map.next_value()?;
        Ok(true)
    }
}

/// The keys of `tool_response` of `PostToolUse`: whether a call of `Skill` or `TaskUpdate` took,
/// the id of the task that a call of `TaskCreate` made (`task.id`), and the status that a call of
/// `TaskUpdate` gave its task (`statusChange.to`).
#[derive(Default)]
struct ResponseKeys {
    success: Leaf,
    task: Leaf,
    to: Leaf,
}

impl Keys for ResponseKeys {
    fn take<'de, A: MapAccess<'de>>(&mut self, key: &str, map: &mut A) -> Result<bool, A::Error> {
        match key {
            "success" if self.success == Leaf::Other => self.success = map.next_value()?,
            "task" if self.task == Leaf::Other => self.task = map.next_value::<Under<Id>>()?.0,
            "statusChange" if self.to == Leaf::Other => {
                self.to = map.next_value::<Under<To>>()?.0;
            }
            _ => return Ok(false),
        }
        Ok(true)
    }
}

/// The keys of `PostToolUseFailure`.
#[derive(Deserialize)]
struct FailedKeys {
    #[serde(default)]
    tool_name: Leaf,
    #[serde(default)]
    tool_use_id: Leaf,
    #[serde(default)]
    is_interrupt: Leaf,
    #[serde(default)]
    duration_ms: Leaf,
}

/// The keys of `Stop`.
#[derive(Deserialize)]
struct StoppedKeys {
    #[serde(default)]
    background_tasks: Each<Under<Type>>,
    #[serde(default)]
    session_crons: Each<IgnoredAny>,
}

impl StoppedKeys {
    /// What goes on or waits, where the input holds both lists.
    fn goes_on(self) -> Option<GoesOn> {
        let work = self.background_tasks.0?.into_iter().map(|task| {
            let word = task.0.text();
            let kind = |(name, kind)| (word.as_deref() == Some(name)).then_some(kind);
            // The harness lists what is in flight and nothing else, so an entry of any form counts.
            (BACKGROUND.into_iter().find_map(kind)).unwrap_or(BackgroundKind::Other)
        });
        let timed_prompts = u64::try_from(self.session_crons.0?.len()).ok()?;
        Some(GoesOn::counted(work, Count::new(timed_prompts).ok()?))
    }
}

/// The key of `StopFailure`.
#[derive(Deserialize)]
struct StopFailedKeys {
    #[serde(default)]
    error: Leaf,
}

/// The keys of `Interrupt`.
#[derive(Deserialize)]
struct InterruptKeys {
    #[serde(default)]
    source: Leaf,
    #[serde(default)]
    reason: Leaf,
}

/// A value of any form, of which a reading keeps a text, a flag or a whole number, and nothing of
/// any other form: a list or an object is walked past and kept as [`Leaf::Other`].
#[derive(Clone, PartialEq, Eq, Debug, Default)]
enum Leaf {
    Text(String),
    Flag(bool),
    Whole(u64),
    #[default]
    Other,
}

impl Leaf {
    fn text(self) -> Option<String> {
        match self {
            Self::Text(text) => Some(text),
            _ => None,
        }
    }

    fn flag(self) -> Option<bool> {
        match self {
            Self::Flag(flag) => Some(flag),
            _ => None,
        }
    }

    fn whole(self) -> Option<u64> {
        match self {
            Self::Whole(whole) => Some(whole),
            _ => None,
        }
    }
}

impl<'de> Deserialize<'de> for Leaf {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_any(LeafVisitor)
    }
}

struct LeafVisitor;

impl<'de> Visitor<'de> for LeafVisitor {
    type Value = Leaf;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a value of JSON")
    }

    fn visit_str<E: de::Error>(self, text: &str) -> Result<Leaf, E> {
        Ok(Leaf::Text(text.to_owned()))
    }

    fn visit_bool<E: de::Error>(self, flag: bool) -> Result<Leaf, E> {
        Ok(Leaf::Flag(flag))
    }

    fn visit_u64<E: de::Error>(self, whole: u64) -> Result<Leaf, E> {
        Ok(Leaf::Whole(whole))
    }

    fn visit_i64<E: de::Error>(self, whole: i64) -> Result<Leaf, E> {
        Ok(u64::try_from(whole).map_or(Leaf::Other, Leaf::Whole))
    }

    fn visit_f64<E: de::Error>(self, _: f64) -> Result<Leaf, E> {
        Ok(Leaf::Other)
    }

    fn visit_unit<E: de::Error>(self) -> Result<Leaf, E> {
        Ok(Leaf::Other)
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Leaf, A::Error> {
        while seq.next_element::<IgnoredAny>()?.is_some() {}
        Ok(Leaf::Other)
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Leaf, A::Error> {
        while map.next_entry::<IgnoredAny, IgnoredAny>()?.is_some() {}
        Ok(Leaf::Other)
    }
}

/// Whether a prompt begins with [`TASK_NOTIFICATION`], read from a value of any form, of which
/// nothing is kept. A prompt that is no text is no notice.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
struct Notice(bool);

impl<'de> Deserialize<'de> for Notice {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_any(NoticeVisitor)
    }
}

struct NoticeVisitor;

impl<'de> Visitor<'de> for NoticeVisitor {
    type Value = Notice;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a value of JSON")
    }

    fn visit_str<E: de::Error>(self, text: &str) -> Result<Notice, E> {
        Ok(Notice(text.starts_with(TASK_NOTIFICATION)))
    }

    fn visit_bool<E: de::Error>(self, _: bool) -> Result<Notice, E> {
        Ok(Notice(false))
    }

    fn visit_u64<E: de::Error>(self, _: u64) -> Result<Notice, E> {
        Ok(Notice(false))
    }

    fn visit_i64<E: de::Error>(self, _: i64) -> Result<Notice, E> {
        Ok(Notice(false))
    }

    fn visit_f64<E: de::Error>(self, _: f64) -> Result<Notice, E> {
        Ok(Notice(false))
    }

    fn visit_unit<E: de::Error>(self) -> Result<Notice, E> {
        Ok(Notice(false))
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Notice, A::Error> {
        while seq.next_element::<IgnoredAny>()?.is_some() {}
        Ok(Notice(false))
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Notice, A::Error> {
        while map.next_entry::<IgnoredAny, IgnoredAny>()?.is_some() {}
        Ok(Notice(false))
    }
}

/// The entries of a list, read from a value of any form: `None` where the value is no list.
struct Each<T>(Option<Vec<T>>);

impl<T> Default for Each<T> {
    fn default() -> Self {
        Self(None)
    }
}

impl<'de, T: Deserialize<'de>> Deserialize<'de> for Each<T> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_any(EachVisitor::<T>(PhantomData))
    }
}

struct EachVisitor<T>(PhantomData<T>);

impl<'de, T: Deserialize<'de>> Visitor<'de> for EachVisitor<T> {
    type Value = Each<T>;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a value of JSON")
    }

    fn visit_str<E: de::Error>(self, _: &str) -> Result<Each<T>, E> {
        Ok(Each::default())
    }

    fn visit_bool<E: de::Error>(self, _: bool) -> Result<Each<T>, E> {
        Ok(Each::default())
    }

    fn visit_u64<E: de::Error>(self, _: u64) -> Result<Each<T>, E> {
        Ok(Each::default())
    }

    fn visit_i64<E: de::Error>(self, _: i64) -> Result<Each<T>, E> {
        Ok(Each::default())
    }

    fn visit_f64<E: de::Error>(self, _: f64) -> Result<Each<T>, E> {
        Ok(Each::default())
    }

    fn visit_unit<E: de::Error>(self) -> Result<Each<T>, E> {
        Ok(Each::default())
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Each<T>, A::Error> {
        let mut entries = Vec::new();
        while let Some(entry) = seq.next_element()? {
            entries.push(entry);
        }
        Ok(Each(Some(entries)))
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Each<T>, A::Error> {
        while map.next_entry::<IgnoredAny, IgnoredAny>()?.is_some() {}
        Ok(Each::default())
    }
}

/// One key of an object that a reading takes from a value.
trait Key {
    /// The key.
    const KEY: &'static str;
}

/// `mcp_server.name`.
struct Name;

impl Key for Name {
    const KEY: &'static str = "name";
}

/// `tool_response.task.id`.
struct Id;

impl Key for Id {
    const KEY: &'static str = "id";
}

/// `background_tasks[].type`.
struct Type;

impl Key for Type {
    const KEY: &'static str = "type";
}

/// `tool_response.statusChange.to`.
struct To;

impl Key for To {
    const KEY: &'static str = "to";
}

/// The value of one key of an object, read from a value of any form: [`Leaf::Other`] where the
/// value is no object or lacks the key. Every other key of the object is walked past, and nothing
/// of it is kept.
struct Under<K>(Leaf, PhantomData<K>);

impl<K> Default for Under<K> {
    fn default() -> Self {
        Self(Leaf::Other, PhantomData)
    }
}

impl<'de, K: Key> Deserialize<'de> for Under<K> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_any(UnderVisitor::<K>(PhantomData))
    }
}

struct UnderVisitor<K>(PhantomData<K>);

impl<'de, K: Key> Visitor<'de> for UnderVisitor<K> {
    type Value = Under<K>;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a value of JSON")
    }

    fn visit_str<E: de::Error>(self, _: &str) -> Result<Under<K>, E> {
        Ok(Under::default())
    }

    fn visit_bool<E: de::Error>(self, _: bool) -> Result<Under<K>, E> {
        Ok(Under::default())
    }

    fn visit_u64<E: de::Error>(self, _: u64) -> Result<Under<K>, E> {
        Ok(Under::default())
    }

    fn visit_i64<E: de::Error>(self, _: i64) -> Result<Under<K>, E> {
        Ok(Under::default())
    }

    fn visit_f64<E: de::Error>(self, _: f64) -> Result<Under<K>, E> {
        Ok(Under::default())
    }

    fn visit_unit<E: de::Error>(self) -> Result<Under<K>, E> {
        Ok(Under::default())
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Under<K>, A::Error> {
        while seq.next_element::<IgnoredAny>()?.is_some() {}
        Ok(Under::default())
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Under<K>, A::Error> {
        let mut found = Leaf::Other;
        while let Some(key) = map.next_key::<KeyIs<K>>()? {
            if key.0 && found == Leaf::Other {
                found = map.next_value::<Leaf>()?;
            } else {
                map.next_value::<IgnoredAny>()?;
            }
        }
        Ok(Under(found, PhantomData))
    }
}

/// The keys of an object that a reading takes, each into a slot of its own.
trait Keys: Default {
    /// Takes the value of a key into its slot, where the key is one of these and its slot holds
    /// nothing yet, so that the first of a key that comes twice stands, as in [`Under`], and says
    /// whether it took it.
    fn take<'de, A: MapAccess<'de>>(&mut self, key: &str, map: &mut A) -> Result<bool, A::Error>;
}

/// The keys `K` of an object, read from a value of any form: none where the value is no object.
/// Every other key of the object is walked past, and nothing of it is kept.
#[derive(Default)]
struct Within<K>(K);

impl<'de, K: Keys> Deserialize<'de> for Within<K> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_any(WithinVisitor::<K>(PhantomData))
    }
}

struct WithinVisitor<K>(PhantomData<K>);

impl<'de, K: Keys> Visitor<'de> for WithinVisitor<K> {
    type Value = Within<K>;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a value of JSON")
    }

    fn visit_str<E: de::Error>(self, _: &str) -> Result<Within<K>, E> {
        Ok(Within::default())
    }

    fn visit_bool<E: de::Error>(self, _: bool) -> Result<Within<K>, E> {
        Ok(Within::default())
    }

    fn visit_u64<E: de::Error>(self, _: u64) -> Result<Within<K>, E> {
        Ok(Within::default())
    }

    fn visit_i64<E: de::Error>(self, _: i64) -> Result<Within<K>, E> {
        Ok(Within::default())
    }

    fn visit_f64<E: de::Error>(self, _: f64) -> Result<Within<K>, E> {
        Ok(Within::default())
    }

    fn visit_unit<E: de::Error>(self) -> Result<Within<K>, E> {
        Ok(Within::default())
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Within<K>, A::Error> {
        while seq.next_element::<IgnoredAny>()?.is_some() {}
        Ok(Within::default())
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Within<K>, A::Error> {
        let mut keys = K::default();
        while let Some(key) = map.next_key::<String>()? {
            if !keys.take(&key, &mut map)? {
                map.next_value::<IgnoredAny>()?;
            }
        }
        Ok(Within(keys))
    }
}

/// Whether a key of an object is the key `K`, and nothing else of it.
struct KeyIs<K>(bool, PhantomData<K>);

impl<'de, K: Key> Deserialize<'de> for KeyIs<K> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_str(KeyIsVisitor::<K>(PhantomData))
    }
}

struct KeyIsVisitor<K>(PhantomData<K>);

impl<'de, K: Key> Visitor<'de> for KeyIsVisitor<K> {
    type Value = KeyIs<K>;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a key of an object")
    }

    fn visit_str<E: de::Error>(self, key: &str) -> Result<KeyIs<K>, E> {
        Ok(KeyIs(key == K::KEY, PhantomData))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_prompt_is_read_without_its_text() {
        let bytes = br#"{"hook_event_name":"UserPromptSubmit","session_id":"s","prompt_id":"p","prompt":"secret words"}"#;
        let (point, common, payload) = read(bytes).unwrap();
        assert_eq!(point, HookPoint::UserPromptSubmit);
        assert_eq!(common.prompt_id.as_deref(), Some("p"));
        assert_eq!(payload, Payload::Prompt { notice: false });
        assert!(!format!("{common:?}{payload:?}").contains("secret"));
        let notice = br#"{"hook_event_name":"UserPromptSubmit","session_id":"s","prompt_id":"p","prompt":"<task-notification>\n<task-id>secret</task-id>"}"#;
        let (_, common, payload) = read(notice).unwrap();
        assert_eq!(payload, Payload::Prompt { notice: true });
        assert!(!format!("{common:?}{payload:?}").contains("secret"));
        for prompt in [
            r#"" <task-notification>""#,
            r#""<task-notif""#,
            "null",
            r#"["<task-notification>"]"#,
            r#"{"text":"<task-notification>"}"#,
        ] {
            let bytes = format!(
                r#"{{"hook_event_name":"UserPromptSubmit","session_id":"s","prompt":{prompt}}}"#
            );
            let (_, _, payload) = read(bytes.as_bytes()).unwrap();
            assert_eq!(payload, Payload::Prompt { notice: false }, "{prompt}");
        }
    }

    /// What a `Stop` with these keys beside its common ones says of what goes on.
    fn counted(own: &str) -> Option<GoesOn> {
        let bytes =
            format!(r#"{{"hook_event_name":"Stop","session_id":"s","prompt_id":"p"{own}}}"#);
        let (_, common, payload) = read(bytes.as_bytes()).unwrap();
        assert!(!format!("{common:?}{payload:?}").contains("secret"));
        let Payload::Stopped { goes_on } = payload else {
            panic!("{payload:?} is of no Stop");
        };
        goes_on
    }

    #[test]
    fn what_goes_on_after_a_turn_is_read_by_its_kind_alone() {
        let own = r#","background_tasks":[
            {"id":"secret","type":"subagent","status":"running","description":"secret","agent_type":"secret"},
            {"id":"secret","type":"shell","status":"done","description":"secret","command":"secret"},
            {"type":"monitor","server":"secret","tool":"secret"},{"type":"workflow","name":"secret"},
            {"type":"teammate"},{"type":"cloud session"},{"type":"MCP task"},{"type":"shell"}],
            "session_crons":[{"id":"secret","schedule":"secret","recurring":true,"prompt":"secret"},{}]"#;
        let goes_on = counted(own).expect("both lists are there");
        let counts: Vec<_> = (goes_on.background.iter())
            .map(|one| (one.kind, one.count.get()))
            .collect();
        assert_eq!(
            counts,
            [
                (BackgroundKind::Command, 2),
                (BackgroundKind::Worker, 1),
                (BackgroundKind::Monitor, 1),
                (BackgroundKind::Workflow, 1),
                (BackgroundKind::Teammate, 1),
                (BackgroundKind::CloudSession, 1),
                (BackgroundKind::ToolTask, 1),
            ]
        );
        assert_eq!(goes_on.timed_prompts.get(), 2);
        assert!(
            counted(r#","background_tasks":[],"session_crons":[]"#)
                .unwrap()
                .is_nothing()
        );
    }

    #[test]
    fn work_of_a_kind_that_nobody_knows_is_work_and_never_an_empty_list() {
        for entry in [
            r#"{"type":"secret"}"#,
            r#"{"type":"Shell"}"#,
            r#"{"type":""}"#,
            r#"{"type":7}"#,
            r#"{"id":"secret"}"#,
            "{}",
            r#""secret""#,
            "7",
            "null",
            "[]",
        ] {
            let own = format!(r#","background_tasks":[{entry}],"session_crons":[]"#);
            let goes_on = counted(&own).expect("both lists are there");
            assert!(!goes_on.is_nothing(), "{entry}");
            let one = GoesOn::counted([BackgroundKind::Other], Count::ZERO);
            assert_eq!(goes_on, one, "{entry}");
        }
        for entry in ["{}", "null", "7", r#""secret""#] {
            let own = format!(r#","background_tasks":[],"session_crons":[{entry}]"#);
            assert!(!counted(&own).unwrap().is_nothing(), "{entry}");
        }
    }

    #[test]
    fn a_list_that_is_not_there_is_not_said_and_never_empty() {
        for own in [
            "",
            r#","background_tasks":[]"#,
            r#","session_crons":[]"#,
            r#","background_tasks":null,"session_crons":[]"#,
            r#","background_tasks":[],"session_crons":null"#,
            r#","background_tasks":{"n":1},"session_crons":[]"#,
            r#","background_tasks":0,"session_crons":[]"#,
            r#","background_tasks":-1,"session_crons":[]"#,
            r#","background_tasks":0.5,"session_crons":[]"#,
            r#","background_tasks":false,"session_crons":[]"#,
            r#","background_tasks":"secret","session_crons":[]"#,
        ] {
            assert_eq!(counted(own), None, "{own}");
        }
    }

    #[test]
    fn a_point_not_read_is_named() {
        let bytes = br#"{"hook_event_name":"MessageDisplay","session_id":"s","delta":"words"}"#;
        assert_eq!(
            read(bytes),
            Err(NotRead::Point("MessageDisplay".to_owned()))
        );
        assert_eq!(read(b"[]"), Err(NotRead::NotAHook));
        assert_eq!(
            read(br#"{"hook_event_name":"Stop"}"#),
            Err(NotRead::NotAHook)
        );
    }

    #[test]
    fn a_result_of_any_form_reads_and_only_its_one_key_is_taken() {
        let done = |response: &str, input: &str| {
            let bytes = format!(
                r#"{{"hook_event_name":"PostToolUse","session_id":"s","tool_name":"Skill","tool_use_id":"t","duration_ms":12,"tool_input":{input},"tool_response":{response}}}"#
            );
            match read(bytes.as_bytes()) {
                Ok((_, _, Payload::ToolDone { skill, success, .. })) => (skill, success),
                other => panic!("{response}: {other:?}"),
            }
        };
        let skill = r#"{"skill":"review","args":"secret"}"#;
        assert_eq!(
            done(r#"{"success":true,"commandName":"secret"}"#, skill),
            (Some("review".to_owned()), Some(true))
        );
        for response in [
            r#"[{"type":"text","text":"secret"}]"#,
            r#""secret""#,
            "null",
            "12",
            r#"{"success":"yes"}"#,
            r#"{"nested":{"success":true}}"#,
        ] {
            assert_eq!(done(response, skill).1, None, "{response}");
        }
        for input in [r#"{"skill":7}"#, r#"["review"]"#, r#""review""#] {
            assert_eq!(done("{}", input).0, None, "{input}");
        }
    }

    /// Of a call of the harness's list of tasks the reading takes the id and the status of the task
    /// alone, each at its one place and in the form of a text, the first where a key comes twice.
    #[test]
    fn a_task_is_read_by_its_id_and_status_and_never_its_text() {
        let done = |tool: &str, input: &str, response: &str| {
            let bytes = format!(
                r#"{{"hook_event_name":"PostToolUse","session_id":"s","tool_name":"{tool}","tool_use_id":"t","tool_input":{input},"tool_response":{response}}}"#
            );
            match read(bytes.as_bytes()) {
                Ok((_, _, Payload::ToolDone { task, success, .. })) => (task, success),
                other => panic!("{input} {response}: {other:?}"),
            }
        };
        let (made, _) = done(
            "TaskCreate",
            r#"{"subject":"secret","description":"secret"}"#,
            r#"{"task":{"id":"3","subject":"secret","description":"secret"}}"#,
        );
        assert_eq!(
            made,
            TaskKeys {
                made: Some("3".to_owned()),
                ..TaskKeys::default()
            }
        );
        let (moved, success) = done(
            "TaskUpdate",
            r#"{"taskId":"3","status":"in_progress","subject":"secret"}"#,
            r#"{"success":true,"taskId":"3","updatedFields":["status"],"statusChange":{"from":"pending","to":"in_progress"}}"#,
        );
        assert_eq!(
            (moved.clone(), success),
            (
                TaskKeys {
                    made: None,
                    changed: Some("3".to_owned()),
                    asked: Some("in_progress".to_owned()),
                    to: Some("in_progress".to_owned()),
                },
                Some(true)
            )
        );
        assert!(!format!("{made:?}{moved:?}").contains("secret"));
        for response in [
            r#"{"task":"3"}"#,
            r#"{"task":{"id":3}}"#,
            r#"{"task":[{"id":"3"}]}"#,
            r#"{"nested":{"task":{"id":"3"}}}"#,
            r#"{"id":"3"}"#,
            r#""3""#,
            "null",
        ] {
            assert_eq!(
                done("TaskCreate", "{}", response).0.made,
                None,
                "{response}"
            );
        }
        for input in [
            r#"{"taskId":3}"#,
            r#"["3"]"#,
            r#"{"task":{"taskId":"3"}}"#,
            r#"{"id":"3"}"#,
        ] {
            assert_eq!(done("TaskUpdate", input, "{}").0.changed, None, "{input}");
        }
        for response in [
            r#"{"statusChange":"completed"}"#,
            r#"{"statusChange":{"to":["completed"]}}"#,
            r#"{"to":"completed"}"#,
            r#"{"status":"completed"}"#,
        ] {
            assert_eq!(done("TaskUpdate", "{}", response).0.to, None, "{response}");
        }
        let (twice, success) = done(
            "TaskUpdate",
            r#"{"taskId":"3","taskId":"4","status":"completed","status":"deleted"}"#,
            r#"{"success":true,"success":false,"task":{"id":"5"},"task":{"id":"6"},"statusChange":{"to":"completed","to":"deleted"}}"#,
        );
        assert_eq!(
            (twice, success),
            (
                TaskKeys {
                    made: Some("5".to_owned()),
                    changed: Some("3".to_owned()),
                    asked: Some("completed".to_owned()),
                    to: Some("completed".to_owned()),
                },
                Some(true)
            )
        );
    }

    /// Of the reason of an interrupt the reading takes whether it is `permission_denied`, and
    /// keeps no word of it.
    #[test]
    fn the_reason_of_an_interrupt_says_only_whether_the_person_refused() {
        let refused = |reason: &str| {
            let bytes = format!(
                r#"{{"hook_event_name":"Interrupt","session_id":"s","prompt_id":"p","source":"user"{reason},"via":"terminal"}}"#
            );
            match read(bytes.as_bytes()) {
                Ok((_, _, Payload::Interrupted { source, refused })) => {
                    assert_eq!(source.as_deref(), Some("user"), "{reason}");
                    refused
                }
                other => panic!("{reason}: {other:?}"),
            }
        };
        assert!(refused(r#","reason":"permission_denied""#));
        for reason in [
            r#","reason":"stop""#,
            r#","reason":"rewind""#,
            r#","reason":"other""#,
            r#","reason":"Permission_Denied""#,
            r#","reason":"permission_denied ""#,
            r#","reason":["permission_denied"]"#,
            r#","reason":null"#,
            "",
        ] {
            assert!(!refused(reason), "{reason}");
        }
    }

    #[test]
    fn a_key_of_another_form_reads_as_absent() {
        let bytes = br#"{"hook_event_name":"PostToolUseFailure","session_id":"s","tool_name":7,"tool_use_id":["t"],"is_interrupt":"yes","duration_ms":-4}"#;
        let (_, _, payload) = read(bytes).unwrap();
        assert_eq!(
            payload,
            Payload::ToolFailed {
                tool_name: None,
                tool_use_id: None,
                is_interrupt: None,
                duration_ms: None,
            }
        );
        let bytes = br#"{"hook_event_name":"PreToolUse","session_id":"s","tool_name":"mcp__docs__find","tool_use_id":"t","mcp_server":{"name":"docs","source":"dynamic"}}"#;
        let (_, _, payload) = read(bytes).unwrap();
        assert_eq!(
            payload,
            Payload::ToolCall {
                tool_name: Some("mcp__docs__find".to_owned()),
                tool_use_id: Some("t".to_owned()),
                server: Some("docs".to_owned()),
            }
        );
    }
}
