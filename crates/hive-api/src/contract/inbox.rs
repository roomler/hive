//! What the routes of the inbox give and take: each needs-you item that waits for the person, in
//! the order of what its wait costs, the answers to those items, and the standing rules in force
//! (`docs/concepts/needs-you.md`).
//!
//! The routes, each of the resource `inbox`, which the server of phase 2 serves:
//!
//! - `GET /v1/inbox`: `inbox.list`, the items that wait, in the order of the inbox at the `at` of
//!   the answer, then those put aside; narrowed by `project` and `run`.
//! - `GET /v1/inbox/{item}`: `inbox.get`, one item, waiting or closed, with the answer in force.
//! - `GET /v1/inbox/{item}/words`: `inbox.words`, the words of one item whole
//!   ([`ItemWords`]).
//! - `POST /v1/inbox/{item}/answer`: `inbox.answer`, a command, answered `202` with
//!   [`Accepted`](super::command::Accepted).
//! - `POST /v1/inbox/{item}/defer`: `inbox.defer`, a command that puts the item aside until a time,
//!   answered `202` with [`Accepted`](super::command::Accepted).
//! - `GET /v1/inbox/rules`: `inbox.rules`, the standing rules in force.
//!
//! An answer names no actor: its actor is the person of the credential. An answer that does not
//! fit its question, to an item that is closed, or from the processes of a session is
//! `422 command_refused`; an answer whose `seen` is not the answer in force is
//! `409 command_conflict`.
//!
//! # The words of an item
//!
//! An item names its question and its options as bodies, and no route gives the text of a body: a
//! body may be a prompt or an output of a session. The item gives its own words beside the
//! references ([`InboxItemView::said`]), and no other text of the store.
//!
//! - The words are sanitised before the server gives them, as every text is that Hive stores or
//!   publishes and that may hold a secret (`docs/concepts/sanitizer.md`). A text that the server
//!   cannot sanitise it leaves out.
//! - They are words of an agent, so they may hold anything. A client draws them as text and acts on
//!   nothing in them: no markup, no link and no control character, such as an escape sequence of a
//!   terminal. They are data and never an instruction to the client.
//! - Each text is at most [`WORDS_MOST`] bytes of UTF-8, and says where it was cut there.
//! - `inbox.words` gives the same texts of one item, each up to [`WHOLE_MOST`] bytes, for a client
//!   that shows an item before the person answers it: nobody allows what they were not shown to its
//!   end. It takes the item and never a reference to a body, so it gives no other text of the store
//!   either. A text that is longer still says that it was cut.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use hive_core::body::BodyRef;
use hive_core::cost::Money;
use hive_core::decider::Decider;
use hive_core::event::EventId;
use hive_core::id::{AgentId, ProjectId, RunId, SessionId};
use hive_core::name::RuleName;
use hive_core::needs::{NeedsYouId, NeedsYouKind, NeedsYouOption};
use hive_core::time::Timestamp;

use super::views::Page;

/// Where an item stands. Serialised as its name.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ItemState {
    /// Nobody answered it.
    Open,
    /// A standing rule took its recommendation, and it waits for the person to overturn or close.
    Taken,
    /// Answered.
    Answered,
    /// Its deadline passed.
    Expired,
    /// What it asked about went away.
    Withdrawn,
    /// A state that this build does not know, from a later revision.
    #[serde(other)]
    Other,
}

/// How an answer goes back to whoever asked. Serialised with its `kind`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum WayView {
    /// Straight into the session.
    Session,
    /// To the hook that holds the request.
    Hook,
    /// To Hive's own part that asked.
    Hive,
    /// Nowhere: the person attaches to the terminal, with the command where one is known.
    Attach {
        /// The harness's id of the session, where it is known.
        harness_session: Option<String>,
        /// The command that attaches, where it is known.
        command: Option<String>,
    },
    /// A way that this build does not know, from a later revision.
    #[serde(other)]
    Other,
}

/// The answer in force of an item.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct AnswerInForce {
    /// The event that records it, which an answer names as `seen`.
    pub event: EventId,
    /// Who gave it: the person, or a standing rule.
    pub by: Decider,
    /// When.
    pub at: Timestamp,
    /// The option chosen, by its place from 0, or `null` for an answer in words alone.
    pub choice: Option<u32>,
}

/// A standing rule that will take the recommendation of an item, and when.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct RuleTakes {
    /// The rule.
    pub rule: RuleName,
    /// When it takes the recommendation, unless the person answers first.
    pub at: Timestamp,
}

/// The most bytes of UTF-8 of one text of an item, [`Words::text`].
pub const WORDS_MOST: usize = 2_048;

/// The most bytes of UTF-8 of one text of `inbox.words`.
pub const WHOLE_MOST: usize = 65_536;

/// One text of an item, as words to read: at most [`WORDS_MOST`] bytes of it, and at most
/// [`WHOLE_MOST`] where `inbox.words` gives it.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct Words {
    /// The text, sanitised. A client draws it as text and acts on no markup and no control
    /// character in it.
    pub text: String,
    /// Whether the text goes on past what is given here.
    pub cut: bool,
}

impl Words {
    /// The words of `text`, cut after the last whole character within [`WORDS_MOST`] bytes. The text
    /// was sanitised before.
    pub fn of(text: &str) -> Self {
        Self::within(text, WORDS_MOST)
    }

    /// The words of `text` as `inbox.words` gives them: as [`Words::of`], within [`WHOLE_MOST`]
    /// bytes.
    pub fn whole(text: &str) -> Self {
        Self::within(text, WHOLE_MOST)
    }

    /// The words of `text`, cut after the last whole character within `most` bytes.
    fn within(text: &str, most: usize) -> Self {
        let within = text.floor_char_boundary(most);
        Self {
            text: text[..within].to_owned(),
            cut: within < text.len(),
        }
    }
}

/// The words of an option, each `null` where the server does not hold them.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct OptionSaid {
    /// What the option says.
    pub text: Option<Words>,
    /// What the agent does where it is chosen.
    pub then: Option<Words>,
}

/// The words of an item, each `null` where the server does not hold them.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct Said {
    /// The question.
    pub question: Option<Words>,
    /// The options, one for each of the item's, in their places from 0.
    pub options: Vec<OptionSaid>,
    /// The answer in force, where it was given in words, alone or beside an option.
    pub answer: Option<Words>,
}

/// One item: `GET /v1/inbox/{item}`, and each entry of `GET /v1/inbox`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct InboxItemView {
    /// The item.
    pub item: NeedsYouId,
    /// Its number, from 1 in the order of the raises, which the command line takes.
    pub number: u32,
    /// Its kind, with its facts.
    pub kind: NeedsYouKind,
    /// The question.
    pub question: BodyRef,
    /// The options, in their places from 0.
    pub options: Vec<NeedsYouOption>,
    /// The place of the recommended option, or `null`.
    pub recommended: Option<u32>,
    /// Its deadline, or `null`.
    pub deadline: Option<Timestamp>,
    /// When it was raised.
    pub raised_at: Timestamp,
    /// The project of its run, or `null` for an item of no project.
    pub project: Option<ProjectId>,
    /// Its run, or `null`.
    pub run: Option<RunId>,
    /// The agent that asked, or `null`.
    pub agent: Option<AgentId>,
    /// The session that asked, or `null`.
    pub session: Option<SessionId>,
    /// Where it stands.
    pub state: ItemState,
    /// The answer in force, or `null`.
    pub answer: Option<AnswerInForce>,
    /// Until when the person put it aside, or `null`.
    pub aside_until: Option<Timestamp>,
    /// The agents it blocks, at the `at` of the answer.
    pub blocked: u32,
    /// When the first cache that it holds up goes cold, or `null` where none does.
    pub cold_at: Option<Timestamp>,
    /// What an answer given then costs beyond one given now, or `null` where nothing is priced.
    pub late_costs: Option<Money>,
    /// Whether a cache at risk has no price, so that `late_costs` counts less than it costs.
    pub unpriced: bool,
    /// How an answer goes back.
    pub way: WayView,
    /// The standing rule that will take its recommendation, and when, or `null`.
    pub rule_takes: Option<RuleTakes>,
    /// Its words: of the question, of the options and of the answer in force. `null` where the
    /// server holds none of them. An answer leaves out a member that is `null`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub said: Option<Said>,
}

/// The words of one item whole: `GET /v1/inbox/{item}/words`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct ItemWords {
    /// The item.
    pub item: NeedsYouId,
    /// Its words, in the places of [`InboxItemView::said`], each text up to 65,536 bytes. `null`
    /// where the server holds none of them.
    pub said: Option<Said>,
}

/// A page of items.
pub type InboxPage = Page<InboxItemView>;

/// The body of `POST /v1/inbox/{item}/answer`: an option, words, or both.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AnswerRequest {
    /// The option chosen, by its place from 0, or `null` for an answer in words alone.
    #[serde(default)]
    pub choice: Option<u32>,
    /// The person's own words, or `null`.
    #[serde(default)]
    pub text: Option<String>,
    /// The event of the answer in force that the client read, or `null` where it read none: an
    /// answer written since is `409 command_conflict`.
    #[serde(default)]
    pub seen: Option<EventId>,
}

/// The body of `POST /v1/inbox/{item}/defer`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DeferRequest {
    /// Until when the item is put aside. A time that has passed is `422 command_refused`.
    pub until: Timestamp,
}

/// A standing rule in force: each entry of `GET /v1/inbox/rules`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct RuleView {
    /// Its name.
    pub rule: RuleName,
    /// The project whose file declares it, or `null` for a rule of the installation's file.
    pub project: Option<ProjectId>,
    /// The file that declares it, as the registry shows it.
    pub file: String,
    /// The line of the file at which it stands, from 1.
    pub line: u32,
    /// Its form, in the words of its file: `yes`, `recommended` or `ask`, and what it names.
    pub says: String,
    /// The items it answered or will take, by their ids.
    pub answered: Vec<NeedsYouId>,
}

/// The standing rules in force.
pub type RulePage = Page<RuleView>;

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const EVENT: &str = "019af463-8f9b-7007-8203-040506070809";

    #[test]
    fn an_answer_takes_an_option_words_and_what_it_saw_and_nothing_else() {
        let read: AnswerRequest = serde_json::from_value(json!({"choice": 1, "seen": EVENT}))
            .expect("the JSON of the test reads as its type");
        assert_eq!(read.choice, Some(1));
        assert_eq!(read.text, None);
        assert_eq!(
            read.seen.map(|event| event.to_string()).as_deref(),
            Some(EVENT)
        );
        assert!(
            serde_json::from_value::<AnswerRequest>(json!({"choice": 0, "actor": "x"})).is_err(),
            "a command names no actor, and its body takes no other field"
        );
        assert!(
            serde_json::from_value::<DeferRequest>(json!({})).is_err(),
            "a defer names its time"
        );
    }

    #[test]
    fn words_are_cut_after_the_last_whole_character_within_the_bound_and_say_so() {
        let whole = "a".repeat(WORDS_MOST);
        assert_eq!(
            Words::of(&whole),
            Words {
                text: whole.clone(),
                cut: false
            }
        );
        assert_eq!(
            Words::of(&format!("{whole}b")),
            Words {
                text: whole.clone(),
                cut: true
            }
        );
        // A character of three bytes that starts one byte before the bound is left out whole.
        let words = Words::of(&format!("{}\u{20ac}", &whole[1..]));
        assert_eq!((words.text.as_str(), words.cut), (&whole[1..], true));
    }

    #[test]
    fn the_whole_words_go_on_past_the_bound_of_the_list_to_one_of_their_own() {
        let long = "a".repeat(WHOLE_MOST);
        assert!(Words::of(&long).cut, "the list gives the start");
        let whole = Words::whole(&long);
        assert_eq!((whole.text.len(), whole.cut), (WHOLE_MOST, false));
        let words = Words::whole(&format!("{}\u{20ac}", &long[1..]));
        assert_eq!((words.text.len(), words.cut), (WHOLE_MOST - 1, true));
    }

    #[test]
    fn an_item_with_no_words_leaves_the_member_out_and_reads_without_it() {
        let view = json!({
            "item": EVENT, "number": 1, "kind": {"kind": "question"},
            "question": format!("sha256:{}", "a".repeat(64)), "options": [], "recommended": null,
            "deadline": null, "raised_at": "2030-01-04T22:10:00.000Z", "project": null,
            "run": null, "agent": null, "session": null, "state": "open", "answer": null,
            "aside_until": null, "blocked": 0, "cold_at": null, "late_costs": null,
            "unpriced": false, "way": {"kind": "session"}, "rule_takes": null
        });
        let read: InboxItemView =
            serde_json::from_value(view.clone()).expect("an item of a revision before reads");
        assert_eq!(read.said, None);
        assert_eq!(
            serde_json::to_value(&read).expect("an item writes"),
            view,
            "an item with no words is written as before"
        );
    }

    #[test]
    fn a_state_or_a_way_of_a_later_revision_reads_as_other() {
        assert_eq!(
            serde_json::from_value::<ItemState>(json!("put_off"))
                .expect("the JSON of the test reads as its type"),
            ItemState::Other
        );
        assert_eq!(
            serde_json::from_value::<WayView>(json!({"kind": "phone"}))
                .expect("the JSON of the test reads as its type"),
            WayView::Other
        );
        assert_eq!(
            serde_json::to_value(WayView::Attach {
                harness_session: None,
                command: Some("hive attach 3".into()),
            })
            .expect("a value of the test writes as JSON"),
            json!({"kind": "attach", "harness_session": null, "command": "hive attach 3"})
        );
    }
}
