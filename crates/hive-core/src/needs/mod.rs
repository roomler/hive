//! Needs-you items and their answers (`docs/concepts/needs-you.md`).
//!
//! A needs-you item is a point where work cannot go on without the person. Its question and its
//! options are what an agent wrote, and so are bodies. An answer records who gave it, a
//! [`Decider`]: a person, or a standing rule that a person stated, and never an agent.
//!
//! The leaf types, which the events of the family needs-you carry as facts: the item as it was
//! raised, without its answer ([`RaisedItem`]), with its [`NeedsYouKind`] and [`NeedsYouOption`]s.
//! The run and the agent it came from are the envelope's, and an item may come from no run.
//!
//! The record: [`NeedsYouItem`] is the item as the events so far leave it, built from the raised
//! item and the [`Answer`] in force, the part that an answer fills in. In an event of an answer,
//! who answered and when are the envelope's actor and time, read through `Decider::try_from`. The
//! record refuses only what no single event may say. An answer that does not fit the item, which a
//! late or replayed event can leave, is listed by [`NeedsYouItem::contradictions`], and checked
//! before the answer is written by [`RaisedItem::fits`].

use core::fmt;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::account::LimitWindow;
use crate::body::BodyRef;
use crate::check::checked_by;
use crate::decider::Decider;
use crate::event::EventId;
use crate::handle::{Handle, SecretRef};
use crate::id::{AgentId, ProjectId, RunId, define_id};
use crate::name::RuleName;
use crate::placement::AccountRef;
use crate::spine::StepInstance;
use crate::task::{ChecklistItemId, TaskId};
use crate::time::Timestamp;

define_id! {
    /// The id of a needs-you item.
    NeedsYouId
}

impl NeedsYouId {
    /// Derives the id of an item that a harness reported, such as its own prompt for a permission,
    /// from the session and the harness's id of what asked. Type `needs_you`, belonging to the
    /// session, the text the harness's id, as `crate::id` lays the bytes out.
    pub fn derived(session: crate::id::SessionId, harness_id: &crate::id::ExternalId) -> Self {
        Self(crate::id::derive_uuid(
            "needs_you",
            session.as_bytes(),
            &[harness_id.as_str()],
        ))
    }
}

/// What kind of point an item is, with the facts of that kind. A leaf type.
///
/// Serialised with its kind, by the words of `needs-you.md`:
/// `{"kind":"permission","request":"<id>"}`,
/// `{"kind":"question"}`, `{"kind":"plan"}`,
/// `{"kind":"gate","step":{"step":"<name>","visit":1,"item":[]}}`,
/// `{"kind":"done"}`,
/// `{"kind":"limit","used_up":{"kind":"listed","account":"<id>"},"move_to":null,"window":{"kind":"five_hour"}}`,
/// `{"kind":"budget","reached":"<id>"}`, `{"kind":"failure","cause":{"kind":"crashed"}}`,
/// `{"kind":"review","task":"<id>","item":"<id>"}`,
/// `{"kind":"secret","secret":{"kind":"handle","handle":"vault:..."}}`,
/// `{"kind":"firing","firing":"<id>"}` or `{"kind":"handle","handle":"vault:..."}`. A kind without
/// fields is an empty struct variant, so that it refuses an unknown field as the others do.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum NeedsYouKind {
    /// A tool call needs a yes.
    Permission {
        /// The request it is about: the id of the event `permission.requested`. The link goes
        /// from the item to the request, so that the decision names no item and reads alike from
        /// every source, and the item says that the decision went through Hive.
        request: EventId,
    },
    /// An agent or a loop asks something only the person can answer. A loop whose condition is a
    /// person's answer asks a question each time it checks it: what the question is about names
    /// the condition of the loop, and the iteration names the item whose answer decided. Hive asks one
    /// of its own where it could not carry out a stop of the person: it says what it knows of the
    /// harness, and the answer says that the person has seen it.
    Question {},
    /// The planner has questions before the first agent of the work starts, a plan waits for
    /// approval, or a plan's preflight failed, with the needs that are not ready in its latest
    /// `plan.checked`. One item holds the whole interview.
    Plan {},
    /// A workflow reached a step that needs a decision. The item sits in the workflow's run, whose
    /// shape names the workflow, and names no workflow of its own: no page runs a workflow inside
    /// a workflow, so the workflow of a step is always its run's.
    Gate {
        /// The instance of its step: the step, its visit and its item. The end of the step names
        /// the item that decided it, and that end stands; a reader of both events reports a
        /// difference.
        step: StepInstance,
    },
    /// An agent finished its turn and nobody else is working: "done, awaiting you".
    Done {},
    /// An account is used up and the next step is the person's: a move to another subscription
    /// account of the same provider, or an order with nothing left. The question is asked once
    /// per window, and the answer covers every agent that has to move until that window resets,
    /// so the item names the window and both accounts (`docs/concepts/account.md`). Each is
    /// `None` where it is not known.
    Limit {
        /// The account that is used up, as a limit reading names it.
        used_up: Option<AccountRef>,
        /// The account the work would move to, or `None` where the order has nothing left.
        move_to: Option<AccountRef>,
        /// The window that is used up.
        window: Option<LimitWindow>,
    },
    /// A budget is reached. The item names the event that says so, which the block of budgets
    /// writes with the budget's place, its cap, its unit and what was spent, as a permission
    /// names its request.
    Budget {
        /// The event that the budget was reached.
        reached: EventId,
    },
    /// Work failed: a session crashed, a loop stopped, a check failed twice, or a template failed.
    Failure {
        /// Which of the four, with its facts.
        cause: FailureCause,
    },
    /// A checklist item that only the person may tick. The answer is the person's decision, and
    /// the tick (`task.item_checked`) is its effect, for the same task, item and person. An answer
    /// that is overturned later leaves the tick, and the projection reports it, until a kind that
    /// takes a tick back exists.
    Review {
        /// The task.
        task: TaskId,
        /// The item of its checklist.
        item: ChecklistItemId,
    },
    /// The sanitizer held a prompt it could not rewrite, or a secret reached a model through a
    /// door it could not close. The item names the secret to rotate, never the value.
    Secret {
        /// The handle of the secret, or the pattern that found a value no handle covers.
        secret: SecretRef,
    },
    /// A firing of a schedule was held because a condition was not met and it matters
    /// (`scheduler.md`, conditions make it limit-aware). The item names the event
    /// `schedule.fired` that held it.
    Firing {
        /// The firing: the id of the event `schedule.fired`.
        firing: EventId,
    },
    /// The vault asks for a person's yes before it delivers a secret whose use requires one, as
    /// reading a production credential may (`vault.md`, scope and audit). The answer is the
    /// decision, and the delivery (`secret.used`) or the denial (`secret.denied`) names the item.
    Handle {
        /// The handle asked for. The use (`secret.used`) or the denial (`secret.denied`) that
        /// names the item names its handle as well; the two are one fact, this item stands for
        /// what was asked, and a reader of both events reports a difference.
        handle: Handle,
    },
}

impl NeedsYouKind {
    /// Whether a standing rule may answer an item of this kind.
    ///
    /// It may not answer a review, which only the person may tick; a budget, which is raised when
    /// a budget is reached, so that every answer that goes on spends beyond it; a secret, which a
    /// person rotates; a handle, because a yes to a credential is the person's; or a loop that
    /// stopped, because a rule that answered it would undo the loop's stop rules. It may answer a
    /// held firing and a failed template, whose options are a choice like any other.
    pub const fn rule_may_answer(&self) -> bool {
        !matches!(
            self,
            Self::Review { .. }
                | Self::Budget { .. }
                | Self::Secret { .. }
                | Self::Handle { .. }
                | Self::Failure {
                    cause: FailureCause::LoopStopped { .. }
                }
        )
    }
}

/// Why work failed, as `needs-you.md` names the four, each with the facts that say which. A leaf
/// type.
///
/// Serialised with its kind: `{"kind":"crashed"}`, `{"kind":"loop_stopped","iteration":"<id>"}`,
/// `{"kind":"check_failed_twice","task":"<id>","item":"<id>"}` or
/// `{"kind":"template_failed","ran":"<id>"}`. A kind without fields is an empty struct variant, so
/// that it refuses an unknown field as the others do.
#[derive(Clone, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum FailureCause {
    /// A session crashed. The item sits at that session.
    Crashed {},
    /// A loop stopped before its condition held, by one of its stop rules.
    LoopStopped {
        /// The last iteration: the id of the event `loop.iteration` that says which stop rule
        /// ended the loop.
        iteration: EventId,
    },
    /// A check of a checklist item failed twice.
    CheckFailedTwice {
        /// The task.
        task: TaskId,
        /// The item of its checklist whose check failed.
        item: ChecklistItemId,
    },
    /// A use of a template failed.
    TemplateFailed {
        /// The use: the id of the event `template.ran`.
        ran: EventId,
    },
}

/// Why confirmed standing rules lapsed, with the fact that the person is told of it. A leaf type.
///
/// Serialised with its kind: `{"kind":"taken_out"}`, `{"kind":"changed"}`,
/// `{"kind":"project_left","project":"<id>"}` or
/// `{"kind":"asking_rule_went","rule":"<name>","project":null}`. A kind without fields is an empty
/// struct variant, so that it refuses an unknown field as the others do.
#[derive(
    Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Serialize, Deserialize, JsonSchema,
)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum LapseCause {
    /// Their file declares them no more.
    TakenOut {},
    /// Their file declares them with other words.
    Changed {},
    /// A project in which they were confirmed left the tree of the projects, or its place there.
    ProjectLeft {
        /// The project.
        project: ProjectId,
    },
    /// The installation's own file lost a rule that asks and that nobody had confirmed yet, or holds
    /// it with other words. It had taken from them what it asks.
    AskingRuleWent {
        /// The rule that went.
        rule: RuleName,
        /// The project whose files declared it, or `None` for a rule of the installation's own.
        project: Option<ProjectId>,
    },
}

checked_by! {
    /// A needs-you item as it was raised, without its answer. A leaf type: the facts of the event
    /// raised.
    ///
    /// Its question, each option and what the agent will do on it are bodies, written to stand
    /// alone so that the item can be decided where it is shown. The options do not change once
    /// the item is raised, so the recommendation and the choice of an answer name an option by its
    /// place. A recommended option is one of the options. Serialised as
    /// `{"id":"<id>","kind":{"kind":"question"},"question":"sha256:...","options":[{"text":"sha256:...","then":"sha256:..."}],"recommended":0,"deadline":null}`.
    RaisedItem(RaisedItemFields) = "RaisedItemFields", NeedsError
}

/// The fields of a raised item, as they are written. [`RaisedItem::new`] checks them.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RaisedItemFields {
    /// The item's id.
    pub id: NeedsYouId,
    /// What kind of point it is.
    pub kind: NeedsYouKind,
    /// The question, with the context needed to decide, as a body.
    pub question: BodyRef,
    /// The options. An item that asks for an answer in the person's own words may offer none.
    pub options: Vec<NeedsYouOption>,
    /// The place in `options` of the recommended one, or `None`.
    pub recommended: Option<u32>,
    /// A time by which the answer is wanted, such as a publish time, or `None`.
    pub deadline: Option<Timestamp>,
}

impl RaisedItemFields {
    /// The rule of a raised item: the recommended option is one of its options.
    fn check(&self) -> Result<(), NeedsError> {
        if self
            .recommended
            .is_some_and(|at| !offers(&self.options, at))
        {
            Err(NeedsError::NoSuchOption)
        } else {
            Ok(())
        }
    }
}

impl RaisedItem {
    /// The check before the decision: whether an answer fits this item. A chosen option is one it
    /// offers, and a standing rule answers only a kind that a rule may answer. The daemon calls
    /// it before it writes the event of an answer, and refuses the answer where it fails.
    pub fn fits(&self, answer: &Answer) -> Result<(), NeedsError> {
        if answer.choice.is_some_and(|at| !offers(&self.options, at)) {
            return Err(NeedsError::NoSuchOption);
        }
        if answer.by.is_rule() && !self.kind.rule_may_answer() {
            return Err(NeedsError::PersonOnly);
        }
        Ok(())
    }
}

/// One option of a needs-you item, and what the agent will do when it is chosen, both as bodies.
/// A leaf type.
///
/// Serialised as `{"text":"sha256:...","then":"sha256:..."}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NeedsYouOption {
    /// The option, such as "keep the retry".
    pub text: BodyRef,
    /// What the agent will do on it.
    pub then: BodyRef,
}

/// Whether `options` has a place `at`.
fn offers(options: &[NeedsYouOption], at: u32) -> bool {
    usize::try_from(at).is_ok_and(|at| at < options.len())
}

checked_by! {
    /// A point where work cannot go on without the person. The record, as the module says: the
    /// item as raised, where it came from, and the answer in force.
    ///
    /// An item with an agent has a run, the agent's: an agent works in a run. An item without a
    /// run sits at the installation and names no agent. Serialised as
    /// `{"run":"<id>","agent":"<id>","raised":{...},"answer":null}`.
    NeedsYouItem(NeedsYouItemFields) = "NeedsYouItemFields", NeedsError
}

/// The fields of the record of an item, as they are written. [`NeedsYouItem::new`] checks them.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NeedsYouItemFields {
    /// The run it came from, or `None` for an item of no run, as a held firing of a schedule or a
    /// limit seen while nothing runs.
    pub run: Option<RunId>,
    /// The agent that raised it, or `None` where none did, as for a plan, which the planner
    /// raises before the first agent of the work starts.
    pub agent: Option<AgentId>,
    /// The item as it was raised.
    pub raised: RaisedItem,
    /// The answer in force, or `None` while the item is open. A later answer overturns it.
    pub answer: Option<Answer>,
}

impl NeedsYouItemFields {
    /// The rule of the record: an item with an agent has a run.
    fn check(&self) -> Result<(), NeedsError> {
        if self.agent.is_some() && self.run.is_none() {
            return Err(NeedsError::NoRun);
        }
        Ok(())
    }
}

impl NeedsYouItem {
    /// What the answer in force says against the item it answers: a choice of an option the item
    /// does not offer, and a standing rule's answer to a kind that only the person answers. Empty
    /// where they agree, and while the item is open.
    pub fn contradictions(&self) -> Vec<NeedsYouContradiction> {
        let Some(answer) = &self.answer else {
            return Vec::new();
        };
        let mut found = Vec::new();
        if answer
            .choice
            .is_some_and(|at| !offers(&self.raised.options, at))
        {
            found.push(NeedsYouContradiction::NoSuchOption);
        }
        if answer.by.is_rule() && !self.raised.kind.rule_may_answer() {
            found.push(NeedsYouContradiction::PersonOnly);
        }
        found
    }
}

/// What an answer says against the item it answers. [`NeedsYouItem::contradictions`] lists them.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum NeedsYouContradiction {
    /// The answer chose an option the item does not offer.
    NoSuchOption,
    /// A standing rule answered an item that only the person answers.
    PersonOnly,
}

checked_by! {
    /// An answer to a needs-you item: who gave it, when, and what. The part of the record
    /// [`NeedsYouItem`] that an answer fills in.
    ///
    /// It chooses an option, says something in the person's own words, or both. A standing rule
    /// chooses an option and says nothing. A later answer may overturn an earlier one, as a person
    /// overturns a rule's. Serialised as
    /// `{"by":{"kind":"rule","rule":"take-recommendation","project":null},
    /// "at":"...","choice":0,"text":null}`.
    Answer(AnswerFields) = "AnswerFields", NeedsError
}

/// The fields of an answer, as they are written. [`Answer::new`] checks them.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AnswerFields {
    /// Who answered: a person or a standing rule.
    pub by: Decider,
    /// When.
    pub at: Timestamp,
    /// The place of the chosen option, or `None`.
    pub choice: Option<u32>,
    /// The person's own words, as a body, or `None`.
    pub text: Option<BodyRef>,
}

impl AnswerFields {
    /// The rules of an answer: it says something, and a rule says no words of its own.
    fn check(&self) -> Result<(), NeedsError> {
        if self.choice.is_none() && self.text.is_none() {
            return Err(NeedsError::Empty);
        }
        if self.by.is_rule() && self.text.is_some() {
            return Err(NeedsError::RuleWords);
        }
        Ok(())
    }
}

/// A rule of needs-you items and answers that a value breaks, or an answer that the check before
/// it refuses.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum NeedsError {
    /// A recommendation or a choice that is not one of the item's options.
    NoSuchOption,
    /// An answer that neither chooses nor says anything.
    Empty,
    /// A rule's answer with words of its own.
    RuleWords,
    /// A rule's answer to an item that only the person may answer.
    PersonOnly,
    /// An item with an agent and no run.
    NoRun,
    /// A confirmation of the standing rules, or of the templates, that names them by something else
    /// than the SHA-256 of the body that spells them. Only a writer holds it.
    NoHash,
    /// A confirmation of the standing rules or of the templates, or a lapse of some rules, that
    /// another source than Hive says.
    NotHive,
}

impl fmt::Display for NeedsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NoSuchOption => "an option is one of the item's options",
            Self::Empty => "an answer chooses an option or says something",
            Self::RuleWords => "a rule answers by choosing an option, without words",
            Self::PersonOnly => {
                "only the person answers a review, a budget, a secret, a handle or a stopped loop"
            }
            Self::NoRun => "an item with an agent has the agent's run",
            Self::NoHash => "the standing rules and the templates are confirmed by the SHA-256 of their text",
            Self::NotHive => "only Hive says which standing rules and which templates were confirmed, and which rules lapsed",
        })
    }
}

impl std::error::Error for NeedsError {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::strategy::{
        any_answer_fields, any_raised_item_fields, assert_covers, config, failure_cause,
        kinds_without_fields, needs_you_kind,
    };
    use proptest::prelude::*;

    const ID: &str = "019af463-8f9b-7001-8203-040506070809";
    const BODY: &str = "sha256:9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a0";

    fn raised(kind: &str, recommended: &str) -> String {
        let option = |n| format!(r#"{{"text":"{BODY}{n}","then":"{BODY}{}"}}"#, n + 1);
        format!(
            r#"{{"id":"{ID}","kind":{kind},"question":"{BODY}0","options":[{},{}],"recommended":{recommended},"deadline":"2026-12-06T18:00:00.000Z"}}"#,
            option(1),
            option(3)
        )
    }

    fn item(kind: &str, answer: &str) -> NeedsYouItem {
        serde_json::from_str(&format!(
            r#"{{"run":"{ID}","agent":null,"raised":{},"answer":{answer}}}"#,
            raised(kind, "0")
        ))
        .unwrap()
    }

    fn answer_json(by: &str, choice: &str, text: &str) -> String {
        format!(r#"{{"by":{by},"at":"2026-12-06T15:25:00.000Z","choice":{choice},"text":{text}}}"#)
    }

    fn answer(by: &str, choice: &str, text: &str) -> Result<Answer, serde_json::Error> {
        serde_json::from_str(&answer_json(by, choice, text))
    }

    const PERSON: &str = r#"{"kind":"person","person":"019af463-8f9b-7001-8203-040506070809"}"#;
    const RULE: &str = r#"{"kind":"rule","rule":"take-recommendation","project":null}"#;
    const QUESTION: &str = r#"{"kind":"question"}"#;
    const BUDGET: &str = r#"{"kind":"budget","reached":"019af463-8f9b-7001-8203-040506070809"}"#;
    const SECRET: &str =
        r#"{"kind":"secret","secret":{"kind":"handle","handle":"vault:client/reports-db"}}"#;

    const GATE: &str = r#"{"kind":"gate","step":{"step":"publish","visit":1,"item":[]}}"#;
    const HANDLE: &str = r#"{"kind":"handle","handle":"vault:client/reports-db"}"#;
    const STOPPED: &str = r#"{"kind":"failure","cause":{"kind":"loop_stopped","iteration":"019af463-8f9b-7001-8203-040506070809"}}"#;

    fn review() -> String {
        format!(r#"{{"kind":"review","task":"{ID}","item":"{ID}"}}"#)
    }

    #[test]
    fn a_needs_you_item_is_written_as_raised_and_answered() {
        let json = format!(
            r#"{{"run":"{ID}","agent":"{ID}","raised":{},"answer":{}}}"#,
            raised(GATE, "0"),
            answer_json(PERSON, "1", "null")
        );
        let read: NeedsYouItem = serde_json::from_str(&json).unwrap();
        assert_eq!(serde_json::to_string(&read).unwrap(), json);
        assert_eq!(read.contradictions(), []);
        let of_no_run = json.replace(
            &format!(r#""run":"{ID}","agent":"{ID}""#),
            r#""run":null,"agent":null"#,
        );
        let read: NeedsYouItem = serde_json::from_str(&of_no_run).unwrap();
        assert_eq!((read.run, read.agent), (None, None));
        let agent_of_no_run = json.replace(&format!(r#""run":"{ID}""#), r#""run":null"#);
        assert!(serde_json::from_str::<NeedsYouItem>(&agent_of_no_run).is_err());
        let mut fields = read.into_fields();
        fields.agent = Some(ID.parse().unwrap());
        assert_eq!(NeedsYouItem::new(fields).err(), Some(NeedsError::NoRun));
        // The raised item holds no answer, so an event that raises an item cannot answer it.
        let mut with_answer = raised(GATE, "0");
        with_answer.pop();
        with_answer.push_str(r#","answer":null}"#);
        assert!(serde_json::from_str::<RaisedItem>(&with_answer).is_err());
        // A limit whose facts are all unknown reads from its kind alone.
        let bare = "done limit plan question";
        assert_eq!(
            kinds_without_fields::<NeedsYouKind>(),
            bare.split(' ').collect()
        );
        assert_covers(needs_you_kind());
        assert_eq!(kinds_without_fields::<FailureCause>(), ["crashed"].into());
        assert_covers(failure_cause());
    }

    #[test]
    fn each_kind_carries_its_facts() {
        for kind in [
            r#"{"kind":"limit","used_up":{"kind":"listed","account":"019af463-8f9b-7001-8203-040506070809"},"move_to":{"kind":"fingerprint","fingerprint":"3f9a0c12b7e4d561"},"window":{"kind":"five_hour"}}"#,
            r#"{"kind":"limit","used_up":null,"move_to":null,"window":{"kind":"reported","name":"seven_day_opus"}}"#,
            r#"{"kind":"failure","cause":{"kind":"crashed"}}"#,
            r#"{"kind":"failure","cause":{"kind":"loop_stopped","iteration":"019af463-8f9b-7001-8203-040506070809"}}"#,
            r#"{"kind":"failure","cause":{"kind":"check_failed_twice","task":"019af463-8f9b-7001-8203-040506070809","item":"019af463-8f9b-7001-8203-040506070809"}}"#,
            r#"{"kind":"failure","cause":{"kind":"template_failed","ran":"019af463-8f9b-7001-8203-040506070809"}}"#,
            r#"{"kind":"firing","firing":"019af463-8f9b-7001-8203-040506070809"}"#,
            BUDGET,
            HANDLE,
            GATE,
            SECRET,
            r#"{"kind":"secret","secret":{"kind":"pattern","pattern":"aws-access-key","project":null}}"#,
        ] {
            let read: NeedsYouKind = serde_json::from_str(kind).unwrap();
            assert_eq!(serde_json::to_string(&read).unwrap(), kind);
        }
        for kind in [
            r#"{"kind":"limit","account":null}"#,
            r#"{"kind":"failure"}"#,
            r#"{"kind":"failure","cause":"timeout"}"#,
            r#"{"kind":"failure","cause":"crashed"}"#,
            r#"{"kind":"failure","cause":{"kind":"no_progress"}}"#,
            r#"{"kind":"failure","cause":{"kind":"loop_stopped"}}"#,
            r#"{"kind":"failure","cause":{"kind":"crashed","iteration":"019af463-8f9b-7001-8203-040506070809"}}"#,
            r#"{"kind":"gate","step":"publish"}"#,
            r#"{"kind":"gate","workflow":"release","step":{"step":"publish","visit":1,"item":[]}}"#,
            r#"{"kind":"budget"}"#,
            r#"{"kind":"firing"}"#,
            r#"{"kind":"handle","handle":"AKIAIOSFODNN7EXAMPLE"}"#,
            r#"{"kind":"secret","handle":"vault:client/reports-db"}"#,
            r#"{"kind":"secret","secret":null}"#,
            r#"{"kind":"budget","cap":1}"#,
        ] {
            assert!(
                serde_json::from_str::<NeedsYouKind>(kind).is_err(),
                "the kind of a needs-you item {kind} is read. Each kind carries its own facts and no other, a gate no workflow of its own: keep the fields of the variant of NeedsYouKind in src/needs/mod.rs as the page needs-you.md names them, and #[serde(deny_unknown_fields)] on the enum"
            );
        }
    }

    #[test]
    fn the_recommended_option_is_one_of_the_options() {
        assert!(serde_json::from_str::<RaisedItem>(&raised(QUESTION, "1")).is_ok());
        assert!(serde_json::from_str::<RaisedItem>(&raised(QUESTION, "2")).is_err());
        let fields = serde_json::from_str::<RaisedItemFields>(&raised(QUESTION, "null")).unwrap();
        let past = RaisedItemFields {
            recommended: Some(2),
            ..fields
        };
        assert_eq!(RaisedItem::new(past).err(), Some(NeedsError::NoSuchOption));
    }

    #[test]
    fn an_answer_chooses_or_says_something_and_a_rule_only_chooses() {
        assert!(answer(PERSON, "0", "null").is_ok());
        assert!(answer(PERSON, "null", &format!(r#""{BODY}9""#)).is_ok());
        assert!(answer(PERSON, "0", &format!(r#""{BODY}9""#)).is_ok());
        assert!(answer(RULE, "0", "null").is_ok());
        let agent = PERSON.replace("person", "agent");
        assert!(answer(&agent, "0", "null").is_err());
        let fields = answer(PERSON, "0", "null").unwrap().into_fields();
        let empty = AnswerFields {
            choice: None,
            ..fields.clone()
        };
        assert_eq!(Answer::new(empty).err(), Some(NeedsError::Empty));
        let rule = serde_json::from_str::<Decider>(RULE).unwrap();
        let words = Some(format!("{BODY}9").try_into().unwrap());
        let with_words = AnswerFields {
            by: rule.clone(),
            text: words.clone(),
            ..fields.clone()
        };
        assert_eq!(Answer::new(with_words).err(), Some(NeedsError::RuleWords));
        let only_words = AnswerFields {
            by: rule,
            choice: None,
            text: words,
            ..fields
        };
        assert_eq!(Answer::new(only_words).err(), Some(NeedsError::RuleWords));
    }

    #[test]
    fn a_rule_never_answers_what_is_the_person_s_own() {
        let by_rule = answer(RULE, "0", "null").unwrap();
        let by_person = answer(PERSON, "0", "null").unwrap();
        let fits = |kind: &str, answer: &Answer| {
            serde_json::from_str::<RaisedItem>(&raised(kind, "0"))
                .unwrap()
                .fits(answer)
        };
        for kind in [review().as_str(), BUDGET, SECRET, HANDLE, STOPPED] {
            assert_eq!(
                fits(kind, &by_rule),
                Err(NeedsError::PersonOnly),
                "a rule's answer fits the item {kind}. A rule never answers a review, a reached budget, an exposed secret, the yes for a credential or a loop that a stop rule ended: hold that in RaisedItem::fits in src/needs/mod.rs and refuse a breach with NeedsError::PersonOnly"
            );
            assert_eq!(fits(kind, &by_person), Ok(()), "{kind}");
        }
        let permission = format!(r#"{{"kind":"permission","request":"{ID}"}}"#);
        for kind in [
            QUESTION,
            permission.as_str(),
            r#"{"kind":"plan"}"#,
            r#"{"kind":"done"}"#,
            r#"{"kind":"failure","cause":{"kind":"crashed"}}"#,
            &format!(
                r#"{{"kind":"failure","cause":{{"kind":"check_failed_twice","task":"{ID}","item":"{ID}"}}}}"#
            ),
            &format!(r#"{{"kind":"failure","cause":{{"kind":"template_failed","ran":"{ID}"}}}}"#),
            &format!(r#"{{"kind":"firing","firing":"{ID}"}}"#),
            GATE,
            r#"{"kind":"limit","used_up":null,"move_to":null,"window":null}"#,
        ] {
            assert_eq!(fits(kind, &by_rule), Ok(()), "{kind}");
        }
        let past = answer(PERSON, "2", "null").unwrap();
        assert_eq!(fits(QUESTION, &past), Err(NeedsError::NoSuchOption));
    }

    #[test]
    fn an_answer_that_does_not_fit_is_held_and_listed() {
        let rule = answer_json(RULE, "0", "null");
        for kind in [review().as_str(), BUDGET, SECRET, HANDLE, STOPPED] {
            let item = item(kind, &rule);
            assert_eq!(item.contradictions(), [NeedsYouContradiction::PersonOnly]);
        }
        let past = item(QUESTION, &answer_json(PERSON, "2", "null"));
        assert_eq!(past.contradictions(), [NeedsYouContradiction::NoSuchOption]);
        let both = item(BUDGET, &answer_json(RULE, "5", "null"));
        assert_eq!(
            both.contradictions(),
            [
                NeedsYouContradiction::NoSuchOption,
                NeedsYouContradiction::PersonOnly
            ]
        );
        assert_eq!(item(QUESTION, &rule).contradictions(), []);
        assert_eq!(item(BUDGET, "null").contradictions(), []);
    }

    proptest! {
        #![proptest_config(config())]

        #[test]
        fn reading_a_raised_item_keeps_its_rules(fields in any_raised_item_fields()) {
            let read = serde_json::from_str::<RaisedItem>(&serde_json::to_string(&fields).unwrap());
            match RaisedItem::new(fields) {
                Ok(item) => prop_assert_eq!(read.unwrap(), item),
                Err(_) => prop_assert!(read.is_err()),
            }
        }

        #[test]
        fn reading_an_answer_keeps_its_rules(fields in any_answer_fields()) {
            let read = serde_json::from_str::<Answer>(&serde_json::to_string(&fields).unwrap());
            match Answer::new(fields) {
                Ok(answer) => prop_assert_eq!(read.unwrap(), answer),
                Err(_) => prop_assert!(read.is_err()),
            }
        }

        #[test]
        fn an_answer_that_fits_leaves_no_contradiction(
            fields in any_raised_item_fields(),
            answer in any_answer_fields(),
        ) {
            let (Ok(raised), Ok(answer)) = (RaisedItem::new(fields), Answer::new(answer)) else {
                return Ok(());
            };
            let fits = raised.fits(&answer).is_ok();
            let item = NeedsYouItem::new(NeedsYouItemFields {
                run: Some(ID.parse().unwrap()),
                agent: None,
                raised,
                answer: Some(answer),
            })
            .unwrap();
            let json = serde_json::to_string(&item).unwrap();
            prop_assert_eq!(serde_json::from_str::<NeedsYouItem>(&json).unwrap(), item.clone());
            prop_assert_eq!(item.contradictions().is_empty(), fits);
        }
    }
}
