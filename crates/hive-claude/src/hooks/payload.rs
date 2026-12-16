//! The keys of each point that an event takes, and no other.
//!
//! The fields are those of the page "Hooks reference" (<https://code.claude.com/docs/en/hooks>),
//! read on 2026-12-14, and of the recorded sessions of releases 2.1.332 and 2.1.346. Where the two
//! differ, the reading follows the recordings and takes a key as optional: the recorded
//! `SessionStart` has no `permission_mode`, and `PermissionRequest` has no `tool_use_id`, as the
//! page says too.
//!
//! No type here has a field for a prompt's text, a tool's input or result, a message, a summary
//! or an error's details. serde skips every key that a type does not name, so what was said is
//! never read into a value, and a release that adds a key changes nothing. Of a prompt the reading
//! takes one fact, whether its text begins with the tag of the notice of a task
//! ([`TASK_NOTIFICATION`]), and keeps nothing of the text. Of the input and the result of a tool
//! it takes one key each, the name of a skill and whether the skill loaded, and walks past the
//! rest, so that a result of any form, an object or the list of blocks that a tool of an MCP
//! server gives, reads alike.
//!
//! The keys of the common part are read as B07 read them: an input whose `hook_event_name` or
//! `session_id` is no text is no input of a hook. Every key of a point is read leniently: a key
//! of another form than the reading takes reads as absent, so that a release that changes the form
//! of a key that a reading only may use loses that reading and no other.

use core::fmt;
use core::marker::PhantomData;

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
        /// Whether the skill of a call of `Skill` loaded: `tool_response.success`.
        success: Option<bool>,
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
    /// `Stop`.
    Stopped,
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

/// Why an input is not read: it is no JSON of a hook, or of a point that the adapter does not read.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum NotRead {
    /// The bytes are no input of a hook.
    NotAHook,
    /// The input is of a point that the adapter does not read, by the name that it gave.
    Point(String),
}

/// Reads one input: its point, its common keys and what its point adds.
pub fn read(bytes: &[u8]) -> Result<(HookPoint, Common, Payload), NotRead> {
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
            Payload::ToolDone {
                tool_name: keys.tool_name.text(),
                tool_use_id: keys.tool_use_id.text(),
                duration_ms: keys.duration_ms.whole(),
                skill: keys.tool_input.0.text(),
                success: keys.tool_response.0.flag(),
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
        HookPoint::Stop => Payload::Stopped,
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
    tool_input: Under<SkillOf>,
    #[serde(default)]
    tool_response: Under<Success>,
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

/// `tool_input.skill`.
struct SkillOf;

impl Key for SkillOf {
    const KEY: &'static str = "skill";
}

/// `tool_response.success`.
struct Success;

impl Key for Success {
    const KEY: &'static str = "success";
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
