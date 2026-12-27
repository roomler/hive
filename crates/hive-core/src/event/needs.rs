//! The needs-you family: an item was raised, answered, expired, withdrawn or put aside, and the
//! standing rules that may answer one were confirmed by the person or lapsed
//! (`docs/concepts/needs-you.md`).
//!
//! An item belongs to the envelope's run, or to no run, as a held firing of a schedule or a limit
//! seen while nothing runs. It is raised by the envelope's agent, or by Hive itself for a limit, a
//! budget, a failure, a plan, a gate, a held firing or a handle, and the raise names no actor. An
//! item about an earlier event names that event, as a held firing names its `schedule.fired`, and
//! an event that an answer let happen names the item, as `secret.used` does. An answer
//! names who answered, a person or a standing rule, read through [`Decider`]: an agent never
//! answers, because a message from another agent is never a person's consent. Whether an answer
//! fits its item, and whether a rule may answer the item's kind, are rules between two events: the
//! daemon checks them with [`RaisedItem::fits`] before it writes the answer, and the record
//! [`NeedsYouItem`](crate::needs::NeedsYouItem) lists them as contradictions where late events
//! produce them all the same. An item raised for a permission names the event of the request it
//! is about, so that the harness's decision needs to name no item.
//!
//! The kinds have no key: Hive writes them, and an item that a harness raised by its own prompt is
//! written by one source, the one that the adapter of the harness names.

use std::collections::BTreeSet;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::{Depth, EventError, EventFields, EventId, Keying, Kind, Source, Version, Who};
use crate::actor::Actor;
use crate::body::BodyRef;
use crate::decider::Decider;
use crate::id::ProjectId;
use crate::name::RuleName;
use crate::needs::{
    Answer, AnswerFields, FailureCause, LapseCause, NeedsError, NeedsYouId, NeedsYouKind,
    RaisedItem,
};
use crate::time::Timestamp;

/// `needs_you.raised`: a point where work cannot go on without the person.
///
/// The data is the item as it was raised, a leaf type of the needs module: its id, its kind, the
/// question and the options as bodies, the recommendation and the deadline. An item about a
/// crashed session sits at that session, and a gate sits in the run of its workflow. Serialised as
/// `{"id":"<id>","kind":{"kind":"question"},"question":"sha256:...","options":[...],"recommended":0,"deadline":null}`.
impl Kind for RaisedItem {
    const NAME: &'static str = "needs_you.raised";
    const VERSION: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = (Depth::Installation, Depth::Turn);
    const WHO: Who = Who::Absent;
    const KEYING: Keying = Keying::Unkeyed;

    /// An item about a crashed session names that session, and a gate names its run.
    fn check(&self, event: &EventFields) -> Result<(), EventError> {
        let shallow = match &self.kind {
            NeedsYouKind::Failure {
                cause: FailureCause::Crashed {},
            } => event.session.is_none(),
            NeedsYouKind::Gate { .. } => event.run.is_none(),
            _ => false,
        };
        if shallow {
            return Err(EventError::TooShallow);
        }
        Ok(())
    }
}

/// `needs_you.answered`: a person, or a standing rule for the person, answered an item.
///
/// Who answered and when are the envelope's actor and time. The actor is a person or a rule. The
/// answer chooses an option by its place, says something in the person's own words as a body, or
/// both, and a rule says no words of its own. A later answer may overturn an earlier one.
/// Serialised as `{"item":"<id>","choice":0,"text":null}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Answered {
    /// The item answered.
    pub item: NeedsYouId,
    /// The place of the chosen option, or `None`.
    pub choice: Option<u32>,
    /// The person's own words, as a body, or `None`.
    pub text: Option<BodyRef>,
}

impl Answered {
    /// An answer to `item`: the option at the place `choice`, the person's words `text`, or both.
    ///
    /// A caller that makes an answer through it needs no change where the kind gains a field.
    pub fn new(item: NeedsYouId, choice: Option<u32>, text: Option<BodyRef>) -> Self {
        Self { item, choice, text }
    }

    /// The answer that this event fills into the item's record, from the envelope's actor and
    /// time.
    pub fn answer(&self, event: &EventFields) -> Result<Answer, EventError> {
        let actor = event.actor.clone().ok_or(EventError::NoActor)?;
        let by = Decider::try_from(actor).map_err(|_| EventError::Actor)?;
        Answer::new(AnswerFields {
            by,
            at: event.at,
            choice: self.choice,
            text: self.text.clone(),
        })
        .map_err(EventError::Needs)
    }
}

impl Kind for Answered {
    const NAME: &'static str = "needs_you.answered";
    const VERSION: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = (Depth::Installation, Depth::Turn);
    const WHO: Who = Who::Needed;
    const KEYING: Keying = Keying::Unkeyed;

    /// The event is checked by making the answer it fills in: it chooses an option, says
    /// something, or both, and a rule chooses an option without words of its own.
    fn check(&self, event: &EventFields) -> Result<(), EventError> {
        self.answer(event).map(|_| ())
    }
}

/// `needs_you.expired`: an item's deadline passed with no answer, and the item was withdrawn.
///
/// Nobody acts in it, so it names no actor. Serialised as `{"item":"<id>"}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Expired {
    /// The item that expired.
    pub item: NeedsYouId,
}

impl Kind for Expired {
    const NAME: &'static str = "needs_you.expired";
    const VERSION: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = (Depth::Installation, Depth::Turn);
    const WHO: Who = Who::Absent;
    const KEYING: Keying = Keying::Unkeyed;
}

/// `needs_you.withdrawn`: the cause of an item went away before an answer closed it.
///
/// The cause is the event that took it away: the harness's decision of the permission that the
/// item asked about, the end of the turn or the session that waited, or a new prompt into it. Where the
/// item says that a stop was not carried out, it is that stop or a later one, the resume that says that the
/// session runs, or the prompt of the person that takes the stop back. Hive
/// writes it, and nobody acts in it, so it names no actor. Serialised as
/// `{"item":"<id>","cause":"<event id>"}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Withdrawn {
    /// The item withdrawn.
    pub item: NeedsYouId,
    /// The event that took the item's cause away.
    pub cause: EventId,
}

impl Kind for Withdrawn {
    const NAME: &'static str = "needs_you.withdrawn";
    const VERSION: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = (Depth::Installation, Depth::Turn);
    const WHO: Who = Who::Absent;
    const KEYING: Keying = Keying::Unkeyed;
}

/// `needs_you.deferred`: a person put an item aside until a time.
///
/// The item stays open. Until the time it comes last in the inbox, and no standing rule takes it;
/// a later deferral of the same item replaces an earlier one. Who put it aside and when are the
/// envelope's actor and time. The actor is a person: a rule or an agent never puts an item aside.
/// Serialised as `{"item":"<id>","until":"2026-12-02T10:30:00.000Z"}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Deferred {
    /// The item put aside.
    pub item: NeedsYouId,
    /// The time until which the item stays aside.
    pub until: Timestamp,
}

impl Kind for Deferred {
    const NAME: &'static str = "needs_you.deferred";
    const VERSION: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = (Depth::Installation, Depth::Turn);
    const WHO: Who = Who::Needed;
    const KEYING: Keying = Keying::Unkeyed;

    /// The actor is a person.
    fn check(&self, event: &EventFields) -> Result<(), EventError> {
        match event.actor {
            Some(Actor::Person { .. }) => Ok(()),
            _ => Err(EventError::Actor),
        }
    }
}

/// `needs_you.rules_confirmed`: a person confirmed the standing rules of the inbox, all of them in
/// their order.
///
/// A standing rule answers for the person, and the file that declares it lies where a session can
/// write it. So a rule that answers is in force only as a person confirmed it. What they confirm is
/// the whole: which rules there are, what each says, in which projects each holds, and which comes
/// first, since any of these decides what is answered. `rules` refers to the body that spells them
/// so, and a reference is the hash of its body, so what was read and what was confirmed cannot
/// differ.
///
/// Who confirmed and when are the envelope's actor and time. The actor is a person: a rule, a
/// schedule or an agent never confirms a rule. Hive alone writes it, so its source is `hive`: the
/// event gives a right, and no hook and no transcript may bring one. It sits at the installation
/// and in no run, since no session takes part in it. A writer refuses a reference that is no
/// SHA-256 of a body, as one that stands for words that were not kept: nobody could tell later what
/// it confirmed. A reader keeps it, as it keeps every reference of a scheme that it does not know.
///
/// How a reader counts the confirmations:
///
/// - The last one stands: the one with the later `at`, and of two at one time the one with the
///   later id. It replaces those before it, and a rule can lapse from it ([`RulesLapsed`]).
/// - Only one whose `node` is the reader's own counts. The node that a rule answers on is the one
///   whose files declare it, and an event that another node forwards says nothing of these.
/// - One whose body is gone, does not read, or spells something that the reader does not know
///   confirms nothing, and the one before it does not come back.
/// - After an event of this kind or of [`RulesLapsed`] that a build cannot read in full, as one of
///   a later version, no rule answers until a confirmation that it reads. To pass over it would let
///   a rule answer that the event may have taken out of force.
///
/// Serialised as `{"rules":"sha256:..."}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RulesConfirmed {
    /// The rules, spelled in one body.
    pub rules: BodyRef,
}

impl Kind for RulesConfirmed {
    const NAME: &'static str = "needs_you.rules_confirmed";
    const VERSION: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = (Depth::Installation, Depth::Installation);
    const WHO: Who = Who::Needed;
    const KEYING: Keying = Keying::Unkeyed;

    /// The rules are named by the hash of the body that spells them.
    fn check_making(&self, _event: &EventFields) -> Result<(), EventError> {
        if self.rules.as_str().starts_with("sha256:") {
            Ok(())
        } else {
            Err(EventError::Needs(NeedsError::NoHash))
        }
    }

    /// Hive writes it, and the actor is a person.
    fn check(&self, event: &EventFields) -> Result<(), EventError> {
        by_hive(event)?;
        match event.actor {
            Some(Actor::Person { .. }) => Ok(()),
            _ => Err(EventError::Actor),
        }
    }
}

/// Only Hive writes the events that say what a person confirmed and which standing rules lapsed
/// ([`NeedsError::NotHive`]).
pub(super) fn by_hive(event: &EventFields) -> Result<(), EventError> {
    if event.source == Source::Hive {
        Ok(())
    } else {
        Err(EventError::Needs(NeedsError::NotHive))
    }
}

/// `needs_you.rules_lapsed`: rules of a confirmation went out of force until the next one.
///
/// A rule that answers for the person is out of force as soon as its file declares it no more, or
/// with other words, and for the other causes of [`LapseCause`]. Were its old words written back,
/// the list would equal the confirmed one again, and the rule would answer with nobody asked. So
/// Hive writes that it lapsed: from then on it waits for the next confirmation, whatever the files
/// say. That confirmation counts anew, also where it names the same body.
///
/// It names the confirmation, and the rules with the project whose files declare them, which today
/// is none, as only the installation's own file declares a rule that answers. Rules that lapsed for
/// different causes are in an event each. Hive alone writes it, so its source is `hive`, and nobody
/// acts in it, so it names no actor. It sits at the installation, as the confirmation does.
///
/// A reader that cannot read one in full does not know which rules went, so it lets none answer
/// until a confirmation that it reads ([`RulesConfirmed`]). Serialised as
/// `{"confirmation":"<event id>","project":null,"rules":["tests"],"because":{"kind":"taken_out"}}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RulesLapsed {
    /// The event of the confirmation, `needs_you.rules_confirmed`.
    pub confirmation: EventId,
    /// The project whose files declare the rules, or `None` for rules of the installation's own.
    pub project: Option<ProjectId>,
    /// The rules that lapsed, one at least and each once. Each is a rule that answers. One that
    /// asks never lapses: it stays in force until the next confirmation, since without it another
    /// would answer more.
    #[schemars(length(min = 1), extend("uniqueItems" = true))]
    pub rules: Vec<RuleName>,
    /// Why they lapsed.
    pub because: LapseCause,
}

impl Kind for RulesLapsed {
    const NAME: &'static str = "needs_you.rules_lapsed";
    const VERSION: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = (Depth::Installation, Depth::Installation);
    const WHO: Who = Who::Absent;
    const KEYING: Keying = Keying::Unkeyed;

    /// Hive writes it, a rule at least lapsed, and each is named once.
    fn check(&self, event: &EventFields) -> Result<(), EventError> {
        by_hive(event)?;
        if self.rules.is_empty() {
            return Err(EventError::NoParts);
        }
        let once: BTreeSet<&RuleName> = self.rules.iter().collect();
        if once.len() == self.rules.len() {
            Ok(())
        } else {
            Err(EventError::Duplicate)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::event::tests::{AGENT, EVENT, OTHER, PERSON, made, read, round_trip, text};
    use crate::strategy::HARNESS_SOURCES;

    const BODY: &str = "sha256:9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08";
    const RULE: &str = r#"{"kind":"rule","rule":"take-recommendation","project":null}"#;

    #[test]
    fn an_item_is_raised_by_nobody_and_answered_by_a_person_or_a_rule() {
        let raised = |recommended: u32| {
            let option = format!(r#"{{"text":"{BODY}","then":"{BODY}"}}"#);
            format!(
                r#"{{"id":"{OTHER}","kind":{{"kind":"question"}},"question":"{BODY}","options":[{option}],"recommended":{recommended},"deadline":null}}"#
            )
        };
        round_trip(&text(
            EVENT,
            "needs_you.raised",
            &raised(0),
            "null",
            Depth::Run,
        ));
        let past = read(&text(
            EVENT,
            "needs_you.raised",
            &raised(1),
            "null",
            Depth::Run,
        ));
        assert!(matches!(past.unwrap_err(), EventError::Data { .. }));
        round_trip(&text(
            EVENT,
            "needs_you.raised",
            &raised(0),
            "null",
            Depth::Installation,
        ));
        let expired = format!(r#"{{"item":"{OTHER}"}}"#);
        round_trip(&text(
            EVENT,
            "needs_you.expired",
            &expired,
            "null",
            Depth::Run,
        ));
        let by_person = read(&text(
            EVENT,
            "needs_you.expired",
            &expired,
            PERSON,
            Depth::Run,
        ));
        assert_eq!(by_person.unwrap_err(), EventError::Actor);
    }

    #[test]
    fn a_crashed_session_is_raised_at_the_session_and_a_gate_in_its_run() {
        let raised = |kind: &str, depth: Depth| {
            let data = format!(
                r#"{{"id":"{OTHER}","kind":{kind},"question":"{BODY}","options":[],"recommended":null,"deadline":null}}"#
            );
            read(&text(EVENT, "needs_you.raised", &data, "null", depth)).map(|_| ())
        };
        let crashed = r#"{"kind":"failure","cause":{"kind":"crashed"}}"#;
        let gate = r#"{"kind":"gate","step":{"step":"publish","visit":1,"item":[]}}"#;
        let stopped = format!(
            r#"{{"kind":"failure","cause":{{"kind":"loop_stopped","iteration":"{EVENT}"}}}}"#
        );
        for depth in [Depth::Session, Depth::Turn] {
            assert_eq!(raised(crashed, depth), Ok(()), "{depth:?}");
        }
        for depth in [Depth::Installation, Depth::Run, Depth::Agent] {
            assert_eq!(
                raised(crashed, depth),
                Err(EventError::TooShallow),
                "needs_you.raised for a crashed session at the depth {depth:?} is read. A crash is of a session, so its item sits in that session: hold that in the kind's check in src/event/needs.rs and refuse a breach with EventError::TooShallow"
            );
        }
        for depth in [Depth::Run, Depth::Agent, Depth::Session, Depth::Turn] {
            assert_eq!(raised(gate, depth), Ok(()), "{depth:?}");
        }
        assert_eq!(
            raised(gate, Depth::Installation),
            Err(EventError::TooShallow),
            "needs_you.raised for a gate in no run is read. A gate is of a workflow's step, so its item sits in the workflow's run: hold that in the kind's check in src/event/needs.rs and refuse a breach with EventError::TooShallow"
        );
        // Any other kind may sit at any depth, a held firing or a limit at the installation.
        for depth in [Depth::Installation, Depth::Run, Depth::Turn] {
            assert_eq!(raised(&stopped, depth), Ok(()), "{depth:?}");
        }
    }

    #[test]
    fn an_answer_is_made_from_the_envelope_and_keeps_the_rules_of_an_answer() {
        let answered = |choice: &str, words: &str, actor: &str| {
            let data = format!(r#"{{"item":"{OTHER}","choice":{choice},"text":{words}}}"#);
            read(&text(EVENT, "needs_you.answered", &data, actor, Depth::Run))
        };
        let words = format!(r#""{BODY}""#);
        round_trip(&serde_json::to_string(&answered("0", &words, PERSON).unwrap()).unwrap());
        assert!(answered("null", &words, PERSON).is_ok());
        assert!(answered("0", "null", RULE).is_ok());
        let rule_words = answered("0", &words, RULE).unwrap_err();
        assert_eq!(rule_words, EventError::Needs(NeedsError::RuleWords));
        let empty = answered("null", "null", PERSON).unwrap_err();
        assert_eq!(empty, EventError::Needs(NeedsError::Empty));
        let agent = format!(r#"{{"kind":"agent","agent":"{AGENT}"}}"#);
        assert_eq!(
            answered("0", "null", &agent).unwrap_err(),
            EventError::Actor
        );
        assert_eq!(
            answered("0", "null", "null").unwrap_err(),
            EventError::NoActor
        );
    }

    #[test]
    fn an_answer_made_by_the_constructor_is_the_one_that_is_read() {
        let item: NeedsYouId = OTHER.parse().unwrap();
        let body = BodyRef::try_from(BODY.to_owned()).unwrap();
        for (choice, words, said) in [
            (Some(3), None, r#""choice":3,"text":null"#.to_owned()),
            (
                None,
                Some(body),
                format!(r#""choice":null,"text":"{BODY}""#),
            ),
        ] {
            let data = serde_json::to_string(&Answered::new(item, choice, words)).unwrap();
            assert_eq!(data, format!(r#"{{"item":"{OTHER}",{said}}}"#));
        }
    }

    /// The text of an event as [`text`] gives it, from Hive.
    fn of_hive(id: &str, kind: &str, data: &str, actor: &str, depth: Depth) -> String {
        text(id, kind, data, actor, depth).replace(r#""source":"hook""#, r#""source":"hive""#)
    }

    #[test]
    fn the_standing_rules_are_confirmed_by_a_person_at_the_installation() {
        let confirmed = |rules: &str, actor: &str, depth: Depth| {
            let data = format!(r#"{{"rules":"{rules}"}}"#);
            of_hive(EVENT, "needs_you.rules_confirmed", &data, actor, depth)
        };
        round_trip(&confirmed(BODY, PERSON, Depth::Installation));
        let agent = format!(r#"{{"kind":"agent","agent":"{AGENT}"}}"#);
        for actor in [RULE, agent.as_str()] {
            assert_eq!(
                read(&confirmed(BODY, actor, Depth::Installation)).unwrap_err(),
                EventError::Actor,
                "needs_you.rules_confirmed with the actor {actor} is read. Only a person confirms the rules that answer for them: hold that in the kind's check in src/event/needs.rs"
            );
        }
        assert_eq!(
            read(&confirmed(BODY, "null", Depth::Installation)).unwrap_err(),
            EventError::NoActor
        );
        for depth in [Depth::Run, Depth::Agent, Depth::Session, Depth::Turn] {
            assert_eq!(
                read(&confirmed(BODY, PERSON, depth)).unwrap_err(),
                EventError::TooDeep,
                "{depth:?}"
            );
        }
        for more in [r#","rule":"take-recommendation""#, r#","text":null"#] {
            let data = format!(r#"{{"rules":"{BODY}"{more}}}"#);
            let depth = Depth::Installation;
            let whole = of_hive(EVENT, "needs_you.rules_confirmed", &data, PERSON, depth);
            assert!(
                matches!(read(&whole).unwrap_err(), EventError::Data { .. }),
                "{more}"
            );
        }
    }

    /// A confirmation gives a right, and what a hook, a transcript or a source of a later build
    /// says gives none. A lapse that Hive did not write says nothing either.
    #[test]
    fn hive_alone_says_which_rules_were_confirmed_and_which_lapsed() {
        let confirmed = format!(r#"{{"rules":"{BODY}"}}"#);
        let lapsed = format!(
            r#"{{"confirmation":"{OTHER}","project":null,"rules":["tests"],"because":{{"kind":"changed"}}}}"#
        );
        for (kind, data, actor) in [
            ("needs_you.rules_confirmed", confirmed, PERSON),
            ("needs_you.rules_lapsed", lapsed, "null"),
        ] {
            let whole = of_hive(EVENT, kind, &data, actor, Depth::Installation);
            round_trip(&whole);
            let sources = HARNESS_SOURCES.iter().map(Source::as_str);
            for source in sources.chain(["api"]) {
                let other = whole.replace(r#""source":"hive""#, &format!(r#""source":"{source}""#));
                assert_eq!(
                    read(&other).unwrap_err(),
                    EventError::Needs(NeedsError::NotHive),
                    "{kind} from the source {source} is read. Only Hive writes it: hold that in the kind's check in src/event/needs.rs"
                );
            }
        }
    }

    #[test]
    fn what_was_confirmed_is_named_by_the_hash_of_its_text() {
        let whole = |rules: &str| {
            let data = format!(r#"{{"rules":"{rules}"}}"#);
            let depth = Depth::Installation;
            of_hive(EVENT, "needs_you.rules_confirmed", &data, PERSON, depth)
        };
        assert!(made(&whole(BODY)).is_ok());
        for scheme in ["withheld", "sha256-of", "blake3"] {
            let other = whole(&BODY.replace("sha256", scheme));
            assert_eq!(
                made(&other).unwrap_err(),
                EventError::Needs(NeedsError::NoHash),
                "a confirmation of rules under {scheme} is made. Nobody can tell later what it confirmed: hold that in the kind's check_making in src/event/needs.rs"
            );
            round_trip(&other);
        }
    }

    #[test]
    fn rules_lapse_by_nobody_at_the_installation_each_named_once() {
        let taken_out = r#"{"kind":"taken_out"}"#;
        let causes = [
            taken_out.to_owned(),
            r#"{"kind":"changed"}"#.to_owned(),
            format!(r#"{{"kind":"project_left","project":"{OTHER}"}}"#),
            r#"{"kind":"asking_rule_went","rule":"never-quietly","project":null}"#.to_owned(),
        ];
        let lapsed_by = |because: &str, rules: &str, actor: &str, depth: Depth| {
            let data = format!(
                r#"{{"confirmation":"{OTHER}","project":null,"rules":{rules},"because":{because}}}"#
            );
            of_hive(EVENT, "needs_you.rules_lapsed", &data, actor, depth)
        };
        let lapsed = |rules: &str, actor: &str, depth| lapsed_by(taken_out, rules, actor, depth);
        let two = r#"["tests","questions"]"#;
        for because in &causes {
            round_trip(&lapsed_by(because, two, "null", Depth::Installation));
        }
        for actor in [PERSON, RULE] {
            assert_eq!(
                read(&lapsed(two, actor, Depth::Installation)).unwrap_err(),
                EventError::Actor,
                "{actor}"
            );
        }
        assert_eq!(
            read(&lapsed(two, "null", Depth::Run)).unwrap_err(),
            EventError::TooDeep
        );
        assert_eq!(
            read(&lapsed("[]", "null", Depth::Installation)).unwrap_err(),
            EventError::NoParts,
            "needs_you.rules_lapsed with no rule is read. It says which rules lapsed: hold that in the kind's check in src/event/needs.rs"
        );
        assert_eq!(
            read(&lapsed(r#"["tests","tests"]"#, "null", Depth::Installation)).unwrap_err(),
            EventError::Duplicate,
            "needs_you.rules_lapsed with one rule twice is read. Hold that each is named once in the kind's check in src/event/needs.rs"
        );
    }

    #[test]
    fn an_item_is_withdrawn_by_nobody_and_put_aside_by_a_person() {
        let withdrawn = format!(r#"{{"item":"{OTHER}","cause":"{EVENT}"}}"#);
        let withdraw = |actor: &str| {
            read(&text(
                EVENT,
                "needs_you.withdrawn",
                &withdrawn,
                actor,
                Depth::Turn,
            ))
        };
        round_trip(&serde_json::to_string(&withdraw("null").unwrap()).unwrap());
        assert_eq!(withdraw(PERSON).unwrap_err(), EventError::Actor);
        let deferred = format!(r#"{{"item":"{OTHER}","until":"2026-12-02T10:30:00.000Z"}}"#);
        let defer = |actor: &str| {
            read(&text(
                EVENT,
                "needs_you.deferred",
                &deferred,
                actor,
                Depth::Run,
            ))
        };
        round_trip(&serde_json::to_string(&defer(PERSON).unwrap()).unwrap());
        let agent = format!(r#"{{"kind":"agent","agent":"{AGENT}"}}"#);
        for actor in [RULE, agent.as_str()] {
            assert_eq!(
                defer(actor).unwrap_err(),
                EventError::Actor,
                "needs_you.deferred with the actor {actor} is read. Only a person puts an item aside: hold that in the kind's check in src/event/needs.rs"
            );
        }
        assert_eq!(defer("null").unwrap_err(), EventError::NoActor);
    }
}
