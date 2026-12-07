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
use crate::handle::SecretRef;
use crate::id::{AgentId, RunId, define_id};
use crate::name::{WorkflowName, WorkflowStepName};
use crate::placement::AccountRef;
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
/// `{"kind":"question"}`, `{"kind":"plan"}`, `{"kind":"gate","workflow":"<name>","step":"<name>"}`,
/// `{"kind":"done"}`,
/// `{"kind":"limit","used_up":{"kind":"listed","account":"<id>"},"move_to":null,"window":{"kind":"five_hour"}}`,
/// `{"kind":"budget"}`, `{"kind":"failure","cause":"crashed"}`,
/// `{"kind":"review","task":"<id>","item":"<id>"}` or
/// `{"kind":"secret","secret":{"kind":"handle","handle":"vault:..."}}`. A kind without fields is an
/// empty struct variant, so that it refuses an unknown field as the others do.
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
    /// An agent asks something only the person can answer.
    Question {},
    /// The planner has questions before a run can start, or a plan waits for approval. One item
    /// holds the whole interview.
    Plan {},
    /// A workflow reached a step that needs a decision.
    Gate {
        /// The workflow.
        workflow: WorkflowName,
        /// Its step.
        step: WorkflowStepName,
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
    /// A budget is reached. Which budget, its cap and its unit come with the type of a budget,
    /// whose unit `cost.md` leaves open, and this kind gains them then as a new version.
    Budget {},
    /// A session crashed, a loop made no progress, or a check failed twice.
    Failure {
        /// Which of the three.
        cause: FailureCause,
    },
    /// A checklist item that only the person may tick.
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
}

impl NeedsYouKind {
    /// Whether a standing rule may answer an item of this kind. It may not answer a review, which
    /// only the person may tick; a budget, which is raised when a budget is reached, so that every
    /// answer that goes on spends beyond it; or a secret, which a person rotates.
    pub const fn rule_may_answer(&self) -> bool {
        !matches!(
            self,
            Self::Review { .. } | Self::Budget {} | Self::Secret { .. }
        )
    }
}

/// Why work failed, as `needs-you.md` names the three. A leaf type.
///
/// Serialised as `"crashed"` (a session crashed), `"no_progress"` (a loop made no progress) or
/// `"check_failed_twice"`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum FailureCause {
    /// A session crashed.
    Crashed,
    /// A loop made no progress.
    NoProgress,
    /// A check failed twice.
    CheckFailedTwice,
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
    /// The agent that raised it, or `None` where none did, as for a plan before any agent runs.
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
    /// `{"by":{"kind":"rule","rule":"take-recommendation"},"at":"...","choice":0,"text":null}`.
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
}

impl fmt::Display for NeedsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NoSuchOption => "an option is one of the item's options",
            Self::Empty => "an answer chooses an option or says something",
            Self::RuleWords => "a rule answers by choosing an option, without words",
            Self::PersonOnly => "only the person answers a review, a budget or a secret",
            Self::NoRun => "an item with an agent has the agent's run",
        })
    }
}

impl std::error::Error for NeedsError {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::strategy::{
        any_answer_fields, any_raised_item_fields, assert_covers, config, kinds_without_fields,
        needs_you_kind,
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
    const RULE: &str = r#"{"kind":"rule","rule":"take-recommendation"}"#;
    const QUESTION: &str = r#"{"kind":"question"}"#;
    const BUDGET: &str = r#"{"kind":"budget"}"#;
    const SECRET: &str =
        r#"{"kind":"secret","secret":{"kind":"handle","handle":"vault:client/reports-db"}}"#;

    fn review() -> String {
        format!(r#"{{"kind":"review","task":"{ID}","item":"{ID}"}}"#)
    }

    #[test]
    fn a_needs_you_item_is_written_as_raised_and_answered() {
        let gate = r#"{"kind":"gate","workflow":"release","step":"publish"}"#;
        let json = format!(
            r#"{{"run":"{ID}","agent":"{ID}","raised":{},"answer":{}}}"#,
            raised(gate, "0"),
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
        let mut with_answer = raised(gate, "0");
        with_answer.pop();
        with_answer.push_str(r#","answer":null}"#);
        assert!(serde_json::from_str::<RaisedItem>(&with_answer).is_err());
        // A limit whose facts are all unknown reads from its kind alone.
        let bare = "budget done limit plan question";
        assert_eq!(
            kinds_without_fields::<NeedsYouKind>(),
            bare.split(' ').collect()
        );
        assert_covers(needs_you_kind());
    }

    #[test]
    fn each_kind_carries_its_facts() {
        for kind in [
            r#"{"kind":"limit","used_up":{"kind":"listed","account":"019af463-8f9b-7001-8203-040506070809"},"move_to":{"kind":"fingerprint","fingerprint":"3f9a0c12"},"window":{"kind":"five_hour"}}"#,
            r#"{"kind":"limit","used_up":null,"move_to":null,"window":{"kind":"reported","name":"seven_day_opus"}}"#,
            r#"{"kind":"failure","cause":"crashed"}"#,
            r#"{"kind":"failure","cause":"no_progress"}"#,
            r#"{"kind":"failure","cause":"check_failed_twice"}"#,
            SECRET,
            r#"{"kind":"secret","secret":{"kind":"pattern","pattern":"aws-access-key"}}"#,
        ] {
            let read: NeedsYouKind = serde_json::from_str(kind).unwrap();
            assert_eq!(serde_json::to_string(&read).unwrap(), kind);
        }
        for kind in [
            r#"{"kind":"limit","account":null}"#,
            r#"{"kind":"failure"}"#,
            r#"{"kind":"failure","cause":"timeout"}"#,
            r#"{"kind":"secret","handle":"vault:client/reports-db"}"#,
            r#"{"kind":"secret","secret":null}"#,
            r#"{"kind":"budget","cap":1}"#,
        ] {
            assert!(
                serde_json::from_str::<NeedsYouKind>(kind).is_err(),
                "{kind}"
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
    fn a_rule_never_answers_a_review_a_budget_or_a_secret() {
        let by_rule = answer(RULE, "0", "null").unwrap();
        let by_person = answer(PERSON, "0", "null").unwrap();
        let fits = |kind: &str, answer: &Answer| {
            serde_json::from_str::<RaisedItem>(&raised(kind, "0"))
                .unwrap()
                .fits(answer)
        };
        for kind in [review().as_str(), BUDGET, SECRET] {
            assert_eq!(fits(kind, &by_rule), Err(NeedsError::PersonOnly), "{kind}");
            assert_eq!(fits(kind, &by_person), Ok(()), "{kind}");
        }
        let permission = format!(r#"{{"kind":"permission","request":"{ID}"}}"#);
        for kind in [
            QUESTION,
            permission.as_str(),
            r#"{"kind":"plan"}"#,
            r#"{"kind":"done"}"#,
            r#"{"kind":"failure","cause":"crashed"}"#,
            r#"{"kind":"gate","workflow":"release","step":"publish"}"#,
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
        for kind in [review().as_str(), BUDGET, SECRET] {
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
