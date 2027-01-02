//! The commands that carry the work of an agent on in another session, and what a rotation would do now
//! (`docs/concepts/rotation.md`).
//!
//! - `POST /v1/agents/{agent}/rotate` rotates the agent: its work goes on in the next session, which starts
//!   from a handoff or a pack. Recorded as `session.launched` of that session. Where the agent is asked for
//!   its handoff first, the answer is that of the question, `session.prompted`, and the next session follows
//!   by itself, launched by the same actor.
//! - `POST /v1/sessions/{session}/continue` goes on with the work of a session that ended: in it, where that
//!   is cheap, recorded as `session.resumed`, and in the next session of its agent otherwise, recorded as
//!   `session.launched`. The kind of the event says which of the two it was.
//! - `GET /v1/rotations/{agent}` says what each of the two would do now and what it would cost, beside what it
//!   costs to go on as it is. Nothing is done. It is a resource of its own, `rotations`, which a server names
//!   while it carries out one of the two commands, so not while the setting steer is off. The answer says of each
//!   whether the server does.
//!
//! **A rotation is refused where it would cut what works**, `422 command_refused`: the middle of a turn, a
//! question that waits for the person, work in the background of the session, or a program that a command left
//! running in it. The person who names the way `pack` cuts it all the same, but for two cases that no way takes:
//! a session that runs in a process which Hive did not start, whoever started the session, since Hive ends no such
//! process, and one whose agent is writing its handoff. A rotation that has nothing to do is refused as well, as that of an
//! agent whose next request costs little.
//!
//! **A refusal says what takes it away**, in the words of its message and, where a field of the body does, by the
//! name of that field ([`Problem::parameter`](super::error::Problem)):
//!
//! | Refused since | `parameter` | What a page offers |
//! |---|---|---|
//! | the log holds events that are not known, and the body gives no number or another one | `unknown_events` | the number of the installation as it is now, and a yes |
//! | the session is at work, waits for the person or has something in its background, goes on as cheaply, or writes no handoff since it ended or has no turn left, or no document of it is kept | `way` | the way `pack`, with what it ends |
//! | the server launches nothing on the account or at the tier that is named | `account`, `tier` | the same without it |
//! | of a return: the harness keeps a record of another system or machine that is of the session, or of which nobody can say that it is not | `closed_elsewhere` | "It is closed there, continue", as the word of the person |
//! | of a return: a process still runs the session, or nothing says that it ended, or its agent goes on in another session | `null` | the words alone |
//! | of a rotation: the session runs in a process that Hive did not start, or nobody can say whether it ended, or its agent is writing its handoff | `null` | the words alone |
//!
//! The name `way` is given only where `pack` would be taken now. While the setting steer is off it is `null` too,
//! since no field of the body turns the setting on. Where several things stand against a command, one is named, and the
//! command that carries the word for it can be refused for the next one. [`Onward::held`] says the same beforehand, so a
//! page has one rule for both, before the command and after it.
//!
//! **A rotation is of the session that the person was shown** ([`RotateBody::session`]). Where the agent has another
//! one by then, it is refused `409 command_conflict` and nothing is done. So two rotations that are sent at once
//! give one, and the second ends nothing of the session that the first started. The path of a return names its
//! session, so nothing that was shown is at odds there: a return to a session of the agent is refused
//! `422 command_refused` while the agent goes on in another one.
//!
//! **While the log holds events that are not known**, Hive starts a session on the yes of the person alone, as
//! for a launch ([`LaunchBody::unknown_events`](super::launch::LaunchBody)). Both commands start one, at once
//! or once a handoff is written, so both carry the number that the person was shown. It is judged as the command
//! comes, and for a rotation that waits for a handoff once more as the last step before the session is asked to stop.
//! Where the log holds such events then and their number is another one, the rotation is let go: the session goes on,
//! its handoff is kept, and the person is told, with the words that they gave for the next session. Hive never fills
//! it in by itself.
//!
//! **`sessions.continue` holds for a session that the person started as for one that Hive launched.** Hive starts no
//! second process on a session. So the command is refused, `422 command_refused`, while the session's own process
//! still runs, and while nothing says that it has ended: a session that only fell silent did not end. The message
//! says which of the two it is. Several systems or machines can share the profile of a harness, and no server sees a
//! process of another one: there the person says that the session is closed ([`ContinueBody::closed_elsewhere`]).
//!
//! Both commands need the setting [`steer`](super::launch::SETTING) on, as the other commands of a session
//! do, and both are the person's word, as a prompt is (`docs/concepts/needs-you.md`, Whose an answer is).
//!
//! What a later revision can add is a way, a target of the rotation, as a node or a workspace, and a fact of
//! the answer.

use core::num::NonZeroU32;

use schemars::JsonSchema;
use serde::de::IntoDeserializer;
use serde::{Deserialize, Deserializer, Serialize};

use hive_core::id::{AccountId, AgentId, SessionId};
use hive_core::placement::Tier;

use super::views::CostSum;

/// How the person wants the work to go on. Serialised as its name. No answer holds it: what an answer says is
/// [`WayNow`].
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Way {
    /// From a handoff that the agent writes now, in one more turn. Where the last one is current, that one is taken and no
    /// turn is spent.
    Handoff,
    /// From the last document that is kept of the session, though the session went on since.
    Latest,
    /// From a pack, which is made of the transcript with no model call. It ends what still runs in a session whose
    /// process Hive started: its turn, a question that waits for the person, and its work and its programs in the
    /// background. Every other way is refused then. One that runs in a process which Hive did not start is rotated by no
    /// way, whoever started the session.
    Pack,
}

/// `POST /v1/agents/{agent}/rotate`: rotate the agent. A field that is left out is `null`.
#[derive(Clone, Default, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RotateBody {
    /// The session that the person was shown as the current one of the agent. Where the agent has another one by then,
    /// the rotation is refused `409 command_conflict` and nothing is done. Without it the rotation is of whatever
    /// session the agent has as the command comes, so a client that shows one always sends it.
    #[serde(default)]
    pub session: Option<SessionId>,
    /// The way, or `null` for the one that Hive decides on, as `rotations.get` says it. Where a refusal names this field,
    /// the way `pack` would be taken now.
    #[serde(default, deserialize_with = "word")]
    pub way: Option<Way>,
    /// The account of the person's list on which the next session runs, or `null` for the choice of the
    /// router.
    #[serde(default)]
    pub account: Option<AccountId>,
    /// The tier at which the next session runs, or `null` for the tier that the router gives. One that the person gave
    /// the session before is not kept.
    #[serde(default, deserialize_with = "word")]
    pub tier: Option<Tier>,
    /// What the person says to the next session, after the document that it starts from, or `null` for
    /// nothing. Never empty.
    #[schemars(length(min = 1))]
    #[serde(default, deserialize_with = "words")]
    pub text: Option<String>,
    /// How many events of the log that are not known the person was shown before they said yes to this rotation, as
    /// the installation gives their number. Left out or `null` where nobody was asked. While the log holds such
    /// events, a rotation that does not carry their number is refused `422 command_refused`. It is judged when the
    /// command comes, before the agent is asked for anything, and once more right before the session is ended. Where
    /// the log holds another number of them by then, the rotation is let go and the person is told. The yes holds for
    /// no other rotation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unknown_events: Option<NonZeroU32>,
}

/// `POST /v1/sessions/{session}/continue`: go on with the work of a session that ended, whoever started it.
#[derive(Clone, Default, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ContinueBody {
    /// What the person says, or `null` for nothing, and never empty. It is `null` where it is left out.
    #[schemars(length(min = 1))]
    #[serde(default, deserialize_with = "words")]
    pub text: Option<String>,
    /// How many events of the log that are not known the person was shown before they said yes to this return, as the
    /// installation gives their number. Left out or `null` where nobody was asked. While the log holds such
    /// events, a return that does not carry their number is refused `422 command_refused`. It is judged when the
    /// command comes, and the yes counts for this return alone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unknown_events: Option<NonZeroU32>,
    /// Whether the person says that they closed the session on another system or machine. Several of them can share the
    /// profile of a harness, and no server sees a process of another one. So while the harness keeps a record of
    /// another one that is of the session, or of which nobody can say that it is not, a return without this word is
    /// refused `422 command_refused`, and `parameter` of the answer names this field. It takes that refusal away and no
    /// other one. It counts for this return alone: a client sends it on the word of the person after that refusal, and
    /// never by itself. It is `false` where it is left out.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub closed_elsewhere: bool,
}

/// Reads a value from its name alone: a reader of Rust takes an object of that name as well.
fn word<'de, D: Deserializer<'de>, T: Deserialize<'de>>(
    deserializer: D,
) -> Result<Option<T>, D::Error> {
    Option::<String>::deserialize(deserializer)?
        .map(|name| T::deserialize(name.into_deserializer()))
        .transpose()
}

/// Reads a text that is not empty where one is there, as the schema holds it to one character or more.
fn words<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<String>, D::Error> {
    let text = Option::<String>::deserialize(deserializer)?;
    if text.as_ref().is_some_and(String::is_empty) {
        return Err(serde::de::Error::invalid_length(
            0,
            &"one character or more",
        ));
    }
    Ok(text)
}

/// How the work of an agent would go on now. Serialised as its name.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum WayNow {
    /// In the session that it has. A return goes on in it, and a rotation that names no way, no account and no tier is
    /// refused then.
    Resume,
    /// From a handoff that the agent is asked for.
    Handoff,
    /// From the last document that is kept.
    Latest,
    /// From a pack.
    Pack,
    /// A way that this build does not know, from a later revision.
    #[serde(other)]
    Other,
}

/// The last document that is kept of a session: the handoff that its agent wrote, or the pack from which the next
/// one was started. Serialised as its name.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum DocumentKept {
    /// None is.
    None,
    /// One is, and the session went on since.
    Behind,
    /// One is, and the session did nothing since.
    Current,
    /// A value that this build does not know, from a later revision.
    #[serde(other)]
    Other,
}

/// What a command would be refused with now: the message and the parameter of its [`Problem`](super::error::Problem).
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct Held {
    /// The message of the refusal, for a person, in whole sentences. It can name an id, a number, a tool, a rule or a
    /// time, and holds no text that was said in the session: a process of a session is answered this read as well.
    pub message: String,
    /// The field of the body that takes the refusal away, as `parameter` of the refusal names it, or `null` where none
    /// does.
    pub parameter: Option<String>,
}

/// What one of the two commands would do now. A page reads from [`held`](Self::held) alone whether it would be refused.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct Onward {
    /// The way in which the work would go on, once nothing holds it. Where nothing says how large the context of the
    /// session is, it is that of a large one. A rotation that names nothing is refused where this is `resume`, so
    /// `held` is there then. One that names a tier or an account moves the work, so it is not refused for that.
    pub way: WayNow,
    /// What that way costs, or `null` where nothing says it, whether the command is held or not.
    pub cost: Option<CostSum>,
    /// What the command would be refused with, or `null` where nothing that the server knows stands in its way. The
    /// server decides anew when a command comes, so `null` is no promise.
    pub held: Option<Held>,
}

/// What a rotation of an agent would do now, and a return to its session: `GET /v1/rotations/{agent}`.
///
/// Each cost is an estimate of the requests in which the ways differ, at the prices of the installation. A request
/// that has no price is counted and never shown as free.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct RotationView {
    /// The agent.
    pub agent: AgentId,
    /// Its current session, or `null` before its first and for a worker that is hosted in the session of its parent,
    /// which never has one of its own.
    pub session: Option<SessionId>,
    /// Whether the agent is writing a handoff that it was asked for.
    pub handing_off: bool,
    /// The last document that is kept of the session.
    pub document: DocumentKept,
    /// What the next request costs in the session as it stands, or `null` where nothing says its context.
    pub resume: Option<CostSum>,
    /// What `agents.rotate` would do where its body names no way, no account and no tier. It is `null` where there is
    /// nothing to carry on, for an agent with no session and for a session that has no id of the harness, and where
    /// this server offers nothing by the command now. Where the command would be refused for another reason it is
    /// there, with `held`. A server that carries the command out says it here.
    pub on_rotate: Option<Onward>,
    /// What `sessions.continue` of this session would do. It is `null` while Hive itself runs the session, which takes a
    /// prompt then, where there is nothing to carry on as above, and where this server offers nothing by the command
    /// now. Where the command would be refused for another reason it is there, with `held`: a session that is open
    /// anywhere else, and the message says how to close it there, and one of which nobody can say whether it ended. A
    /// server that carries the command out says it here. A return to another session of the agent is judged by the
    /// command alone.
    pub on_continue: Option<Onward>,
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;
    use crate::contract::door::read_body;
    use crate::contract::error::{ErrorCode, Problem};

    fn rotates(body: &Value) -> Option<RotateBody> {
        read_body(body.to_string().as_bytes()).ok()
    }

    #[test]
    fn a_rotation_names_what_it_wants_and_nothing_else() {
        assert_eq!(rotates(&json!({})), Some(RotateBody::default()));
        let nothing = json!({"session": null, "way": null, "account": null, "tier": null, "text": null, "unknown_events": null});
        assert_eq!(rotates(&nothing), Some(RotateBody::default()));
        let account = "019af463-8f9b-7001-8203-040506070809";
        let session = "019af463-8f9b-7001-8203-0405060708aa";
        let all = json!({"session": session, "way": "pack", "account": account, "tier": "deep", "text": "Go on.", "unknown_events": 2});
        let all = rotates(&all).expect("a rotation reads");
        assert_eq!(
            all.session.map(|shown| shown.to_string()).as_deref(),
            Some(session)
        );
        assert_eq!(all.way, Some(Way::Pack));
        assert_eq!(all.tier, Some(Tier::Deep));
        assert_eq!(all.text.as_deref(), Some("Go on."));
        assert_eq!(all.unknown_events.map(NonZeroU32::get), Some(2));
        for wrong in [
            json!({"session": "the last one"}),
            json!({"way": "resume"}),
            json!({"way": {"pack": null}}),
            json!({"tier": {"deep": null}}),
            json!({"text": ""}),
            json!({"node": "laptop"}),
            json!({"unknown_events": 0}),
        ] {
            assert_eq!(rotates(&wrong), None, "{wrong}");
        }
    }

    #[test]
    fn a_return_says_something_or_nothing_and_never_the_empty_text() {
        let reads = |body: Value| read_body::<ContinueBody>(body.to_string().as_bytes()).ok();
        assert_eq!(reads(json!({})), Some(ContinueBody::default()));
        let says = reads(json!({"text": "Now the tests."})).expect("a return reads");
        assert_eq!(says.text.as_deref(), Some("Now the tests."));
        assert_eq!(reads(json!({"text": ""})), None);
        assert_eq!(reads(json!({"way": "pack"})), None);
        let shown = reads(json!({"unknown_events": 1})).expect("a return reads");
        assert_eq!(shown.unknown_events.map(NonZeroU32::get), Some(1));
        assert_eq!(reads(json!({"unknown_events": 0})), None);
        assert!(!shown.closed_elsewhere, "nobody said it");
        let closed = reads(json!({"closed_elsewhere": true})).expect("a return reads");
        assert!(closed.closed_elsewhere, "the person said it");
        assert_eq!(
            serde_json::to_value(&closed).expect("JSON"),
            json!({"text": null, "closed_elsewhere": true})
        );
        let unsaid = serde_json::to_value(shown).expect("JSON");
        assert_eq!(unsaid, json!({"text": null, "unknown_events": 1}));
        for wrong in [json!(null), json!("yes"), json!(1)] {
            assert_eq!(reads(json!({ "closed_elsewhere": wrong })), None);
        }
    }

    #[test]
    fn a_way_of_a_later_revision_is_read_as_other() {
        let way: WayNow = serde_json::from_value(json!("fork")).expect("a way reads");
        assert_eq!(way, WayNow::Other);
        let kept: DocumentKept = serde_json::from_value(json!("lost")).expect("a value reads");
        assert_eq!(kept, DocumentKept::Other);
    }

    /// What a page is told before a command is what the refusal of that command says, member by member.
    #[test]
    fn what_holds_a_command_is_said_as_its_refusal_says_it() {
        let words =
            "The session is in the middle of a turn. Rotate it once that is over, or with a pack.";
        let mut refusal = Problem::new(ErrorCode::CommandRefused, words);
        refusal.parameter = Some("way".to_owned());
        let refusal = serde_json::to_value(&refusal).expect("JSON");
        let view = json!({
            "agent": "019af463-8f9b-7001-8203-040506070801",
            "session": "019af463-8f9b-7001-8203-0405060708aa",
            "handing_off": false,
            "document": "behind",
            "resume": null,
            "on_rotate": {
                "way": "handoff",
                "cost": null,
                "held": {"message": refusal["message"], "parameter": refusal["parameter"]},
            },
            "on_continue": null,
        });
        let read: RotationView = serde_json::from_value(view.clone()).expect("a view reads");
        let onward = read.on_rotate.as_ref().expect("a rotation has a way");
        assert_eq!(onward.way, WayNow::Handoff);
        let held = onward.held.as_ref().expect("something holds it");
        assert_eq!(held.message, words);
        assert_eq!(held.parameter.as_deref(), Some("way"));
        assert_eq!(serde_json::to_value(&read).expect("JSON"), view);
    }
}
