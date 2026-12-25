//! The turn family: a turn started, a turn ended, and what a source reports of a turn.
//!
//! The envelope's turn is the turn the event is about. Who prompted a turn is not on its start,
//! since the sources of a start differ in knowing it. Where Hive prompted, the kind that Hive wrote
//! when it did says who: a loop's iteration names its rule, a message between agents its sender, a
//! firing its schedule and the launch of a session who asked for it. Where a source saw a person or
//! another agent prompt, that source's report says so ([`Reported`]). A turn that neither gives a
//! prompter was prompted by the harness or by Hive itself, such as with the note that a background
//! worker finished. [`prompter`] makes the prompter of the turn's record from that actor.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::value::RawValue;

use super::kind::{read_kind, sealed};
use super::{Depth, EventError, EventFields, EventId, Keying, Kind, Version, Who};
use crate::actor::Actor;
use crate::cost::Count;
use crate::id::ExternalId;
use crate::spine::{Prompter, TurnEndCause};

/// `turn.started`: a prompt went in.
///
/// Every source of a turn's start reports it alike: the turn and the harness's own id of its
/// prompt, where the harness gives one, from which the event's id is derived. It names no actor,
/// because the sources differ in knowing who prompted. Who did is said by a kind that Hive wrote
/// when it prompted, such as `loop.iteration`, `agent.message_sent`, `schedule.fired` or
/// `session.launched`, and by `turn.reported` where a source saw a person or another agent prompt
/// (see the module). Serialised as `{"harness_id":"..."}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Started {
    /// The harness's own id of the turn's prompt, where the harness gives one.
    pub harness_id: Option<ExternalId>,
}

impl Kind for Started {
    const NAME: &'static str = "turn.started";
    const VERSION: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = (Depth::Turn, Depth::Turn);
    const WHO: Who = Who::Absent;
    const KEYING: Keying = Keying::Occurrence;

    fn key(&self) -> Option<&ExternalId> {
        self.harness_id.as_ref()
    }
}

/// Who prompted a turn, as the turn's record says it, from the actor of the event that says who:
/// `turn.reported`, or the kind that Hive wrote when it prompted. No actor is the harness or Hive.
///
/// It says what the log was told, which a source can have wrong, and is no ground for a right: what somebody
/// may do follows from the credential of their request.
pub fn prompter(actor: Option<&Actor>) -> Prompter {
    match actor {
        None => Prompter::System {},
        Some(Actor::Person { person }) => Prompter::Person { person: *person },
        Some(Actor::Agent { agent }) => Prompter::Agent { agent: *agent },
        Some(Actor::Schedule { schedule, project }) => Prompter::Schedule {
            schedule: schedule.clone(),
            project: *project,
        },
        Some(Actor::Rule { rule, project }) => Prompter::Rule {
            rule: rule.clone(),
            project: *project,
        },
    }
}

/// `turn.reported`: what a source saw of a turn that its start does not say, a source's report.
///
/// It names the turn's start by its event's id. The actor is a person or another agent: who the
/// source saw prompt the turn, a person who typed into the harness, or another agent where the
/// harness reports that one agent prompted another without Hive, as a parent that starts a worker
/// inside the harness. A schedule or a rule prompts through Hive, which says so in its own kinds,
/// so neither is the actor here, and neither is the turn's own agent. It names the kind of the
/// event it is about, a start, and carries no fact beside its actor. Serialised as
/// `{"about":"<id>","on":{"kind":"started"}}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Reported {
    /// The id of the event that this report adds to.
    pub about: EventId,
    /// The kind of that event.
    pub on: ReportOn,
}

/// The kind of the event of the turn family that a report is about, by the second word of its
/// name, with the facts that fit it. A turn's start is the one kind reported on, with no fact.
/// Serialised as `{"kind":"started"}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
#[schemars(rename = "TurnReportOn")]
pub enum ReportOn {
    /// A `turn.started`.
    Started {},
}

impl Kind for Reported {
    const NAME: &'static str = "turn.reported";
    const VERSION: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = (Depth::Turn, Depth::Turn);
    const WHO: Who = Who::Needed;
    const KEYING: Keying = Keying::Report;

    /// The prompter that a source saw is a person or another agent.
    fn check(&self, event: &EventFields) -> Result<(), EventError> {
        match &event.actor {
            Some(Actor::Person { .. }) => Ok(()),
            Some(Actor::Agent { agent }) if event.agent != Some(*agent) => Ok(()),
            _ => Err(EventError::Actor),
        }
    }

    fn about(&self) -> Option<EventId> {
        Some(self.about)
    }
}

/// `turn.ended`: a turn finished, was interrupted, or its session ended under it.
///
/// The actor is none, a person, an agent, a schedule or a rule. Where its `cause` is `finished` or
/// `session_ended`, the actor is none. Where its `cause` is `interrupted`, the actor is none, a
/// person, an agent, a schedule or a rule: who interrupted it, where the harness says. The kind has
/// no key: one source writes it for its occurrence, the one that the adapter of the harness names.
///
/// The second version says what the harness counted at the end of a turn that finished: the work that
/// goes on in the background of the session, and the prompts that wait in it for their time
/// ([`GoesOn`]). An end is written in the lowest version that holds it, so one that does not say it is
/// written in the first, byte for byte as before the second. That it is not said never means that
/// nothing goes on. Serialised as `{"cause":{"kind":"interrupted"}}`, and in the second version as
/// `{"cause":{"kind":"finished"},"goes_on":{"background":[{"kind":"command","count":1}],"timed_prompts":0}}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Ended {
    /// Why the turn ended.
    pub cause: TurnEndCause,
    /// What goes on or waits in the session after the turn, or `None` where the harness did not say. It
    /// stands only in the second version, which this build writes for an end that has it alone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "GoesOn")]
    pub goes_on: Option<GoesOn>,
}

/// The second version of `turn.ended`, which says what goes on after the turn.
const SECOND: Version = match Version::new(2) {
    Some(version) => version,
    None => Version::FIRST,
};

impl Ended {
    /// An end by this cause, of which nobody said what goes on after it.
    ///
    /// Who makes an end makes it here and not by its fields, so that a later version of the kind adds a
    /// field without a change to them.
    pub const fn of(cause: TurnEndCause) -> Self {
        Self {
            cause,
            goes_on: None,
        }
    }

    /// The same end, after which this goes on or waits.
    #[must_use]
    pub fn with(self, goes_on: GoesOn) -> Self {
        Self {
            goes_on: Some(goes_on),
            ..self
        }
    }
}

impl Kind for Ended {
    const NAME: &'static str = "turn.ended";
    const VERSION: Version = SECOND;
    const OLDEST: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = (Depth::Turn, Depth::Turn);
    const WHO: Who = Who::Either;
    const KEYING: Keying = Keying::Unkeyed;

    /// What goes on is said of a turn that finished, and names each kind of work once and in the order of
    /// the kinds.
    fn check(&self, event: &EventFields) -> Result<(), EventError> {
        if self.cause != (TurnEndCause::Interrupted {}) && event.actor.is_some() {
            return Err(EventError::Actor);
        }
        match &self.goes_on {
            Some(goes_on) if self.cause != (TurnEndCause::Finished {}) || !goes_on.in_order() => {
                Err(EventError::GoesOn)
            }
            _ => Ok(()),
        }
    }

    /// The first version for an end that does not say what goes on, and the second for one that does.
    fn version(&self) -> Version {
        if self.goes_on.is_none() {
            Version::FIRST
        } else {
            SECOND
        }
    }

    /// The second version says what goes on, as this build writes it for an end that does alone.
    fn schema(generator: &mut schemars::SchemaGenerator) -> schemars::Schema {
        let mut schema = Self::json_schema(generator);
        if let Some(required) = schema
            .get_mut("required")
            .and_then(serde_json::Value::as_array_mut)
        {
            required.push("goes_on".into());
        }
        schema
    }

    /// The first version, which this build writes for every end that does not say what goes on.
    fn older_schemas(
        generator: &mut schemars::SchemaGenerator,
    ) -> Vec<(Version, schemars::Schema)> {
        vec![(Version::FIRST, EndedV1::json_schema(generator))]
    }

    /// The first version: nobody said what goes on.
    fn upcast(version: Version, data: &RawValue) -> Result<Self, EventError> {
        let old: EndedV1 = read_kind(version, data)?;
        Ok(Self::of(old.cause))
    }
}

/// The first version of `turn.ended`, which this build writes for every end that does not say what goes on
/// after it and reads through the upcast of the second. Serialised as `{"cause":{"kind":"interrupted"}}`.
#[derive(Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct EndedV1 {
    /// Why the turn ended.
    cause: TurnEndCause,
}

// The list names the second version alone, so the first says by hand that it is of the list.
impl sealed::Listed for EndedV1 {}

impl Kind for EndedV1 {
    const NAME: &'static str = Ended::NAME;
    const VERSION: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = Ended::DEPTH;
    const WHO: Who = Ended::WHO;
    const KEYING: Keying = Ended::KEYING;
}

/// What goes on or waits in a session after a turn of it, as the harness counted it at the end of that
/// turn. A leaf type.
///
/// It holds counts and the words of a closed list alone: no command, no description, no prompt, no name and
/// no id of the harness. Serialised as
/// `{"background":[{"kind":"command","count":1},{"kind":"worker","count":2}],"timed_prompts":0}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GoesOn {
    /// The work in the background of the session that the harness counts, each kind once and in the order of
    /// the kinds. An empty list says that it counted none.
    #[schemars(extend("uniqueItems" = true))]
    pub background: Vec<InBackground>,
    /// How many prompts wait in the session for their time, those that come once and those that come again.
    pub timed_prompts: Count,
}

/// How much work of one kind goes on in the background of a session. Serialised as
/// `{"kind":"command","count":1}`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct InBackground {
    /// The kind of the work.
    pub kind: BackgroundKind,
    /// How much of it there is.
    pub count: Count<1>,
}

/// What a harness runs in the background of a session.
///
/// Serialised as `"command"`, `"worker"`, `"monitor"`, `"workflow"`, `"teammate"`, `"cloud_session"`,
/// `"tool_task"` or `"other"`.
#[derive(
    Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum BackgroundKind {
    /// A command of a shell.
    Command,
    /// A worker of the agent.
    Worker,
    /// Something that is watched, whose news wake the agent.
    Monitor,
    /// A workflow of the harness's own.
    Workflow,
    /// An agent beside this one, in a team of the harness's own.
    Teammate,
    /// A session on a machine of the provider.
    CloudSession,
    /// Work that a tool of a server began and that goes on after its call.
    ToolTask,
    /// Work of a kind that the adapter does not know.
    Other,
}

impl GoesOn {
    /// What goes on, from the kind of each piece of work in the background, in any order, and the number of
    /// the prompts that wait.
    pub fn counted(work: impl IntoIterator<Item = BackgroundKind>, timed_prompts: Count) -> Self {
        let mut background: Vec<InBackground> = Vec::new();
        for kind in work {
            match background.binary_search_by_key(&kind, |one| one.kind) {
                // A count that is full stays as it is, which no harness reaches.
                Ok(at) => {
                    let count = background[at].count;
                    background[at].count = count.checked_add(Count::ONE).unwrap_or(count);
                }
                Err(at) => background.insert(
                    at,
                    InBackground {
                        kind,
                        count: Count::ONE,
                    },
                ),
            }
        }
        Self {
            background,
            timed_prompts,
        }
    }

    /// Whether the harness said that nothing goes on and nothing waits.
    pub fn is_nothing(&self) -> bool {
        self.background.is_empty() && self.timed_prompts == Count::ZERO
    }

    /// Whether each kind stands once and in the order of the kinds.
    fn in_order(&self) -> bool {
        self.background
            .is_sorted_by(|one, next| one.kind < next.kind)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::event::tests::{AGENT, EVENT, OTHER, PERSON, made, read, round_trip, text};
    use crate::event::{KindName, ReportKey, Source};

    #[test]
    fn a_turn_is_written_with_why_it_ended_and_no_prompter_on_its_start() {
        let start = |actor| {
            read(&text(
                EVENT,
                "turn.started",
                r#"{"harness_id":null}"#,
                actor,
                Depth::Turn,
            ))
            .map(|_| ())
        };
        assert_eq!(start("null"), Ok(()));
        let schedule = r#"{"kind":"schedule","schedule":"nightly-import","project":null}"#;
        for actor in [PERSON, schedule] {
            assert_eq!(start(actor), Err(EventError::Actor));
        }
        round_trip(&text(
            EVENT,
            "turn.started",
            r#"{"harness_id":"msg_01"}"#,
            "null",
            Depth::Turn,
        ));
        let project = Some(OTHER.parse().unwrap());
        let until_green = Prompter::Rule {
            rule: "until-green".parse().unwrap(),
            project,
        };
        let rule = Actor::Rule {
            rule: "until-green".parse().unwrap(),
            project,
        };
        assert_eq!(prompter(Some(&rule)), until_green);
        assert_eq!(prompter(None), Prompter::System {});
        let ended = |cause: &str, actor| {
            let data = format!(r#"{{"cause":{{"kind":"{cause}"}}}}"#);
            read(&text(EVENT, "turn.ended", &data, actor, Depth::Turn)).map(|_| ())
        };
        assert_eq!(ended("interrupted", PERSON), Ok(()));
        assert_eq!(ended("interrupted", "null"), Ok(()));
        for cause in ["finished", "session_ended"] {
            assert_eq!(ended(cause, "null"), Ok(()));
            assert_eq!(ended(cause, PERSON), Err(EventError::Actor));
        }
    }

    /// The text of the end of a turn in this version, with what goes on after it where that is said.
    fn end(version: u32, cause: &str, goes_on: Option<&str>) -> String {
        let goes_on = goes_on.map_or_else(String::new, |on| format!(r#","goes_on":{on}"#));
        let data = format!(r#"{{"cause":{{"kind":"{cause}"}}{goes_on}}}"#);
        let first = text(EVENT, "turn.ended", &data, "null", Depth::Turn);
        first.replace(r#""version":1,"#, &format!(r#""version":{version},"#))
    }

    const NOTHING: &str = r#"{"background":[],"timed_prompts":0}"#;
    const WORK: &str = r#"{"background":[{"kind":"command","count":2},{"kind":"worker","count":1},{"kind":"other","count":1}],"timed_prompts":3}"#;

    #[test]
    fn what_goes_on_after_a_turn_is_said_in_the_second_version_alone() {
        let said = |event: &crate::event::Event| match &event.data {
            crate::event::Data::TurnEnded(ended) => ended.goes_on.clone(),
            other => panic!("{other:?} is no end of a turn"),
        };
        let event = round_trip(&end(2, "finished", Some(NOTHING)));
        assert_eq!(event.data.version(), SECOND);
        let nothing = said(&event).expect("the harness said it");
        assert!(nothing.is_nothing());
        assert_eq!(nothing, GoesOn::counted([], Count::ZERO));

        let event = round_trip(&end(2, "finished", Some(WORK)));
        let kinds = [
            BackgroundKind::Other,
            BackgroundKind::Command,
            BackgroundKind::Worker,
            BackgroundKind::Command,
        ];
        let work = GoesOn::counted(kinds, Count::new(3).unwrap());
        assert_eq!(said(&event), Some(work.clone()));
        assert!(!work.is_nothing());
        let waits = GoesOn::counted([], Count::new(1).unwrap());
        assert!(!waits.is_nothing(), "a prompt that waits is something");
        let runs = GoesOn::counted([BackgroundKind::Command], Count::ZERO);
        assert!(
            !runs.is_nothing(),
            "work with no prompt that waits is something"
        );

        // Not said is not the same as nothing, and is written as it always was.
        for cause in ["finished", "interrupted", "session_ended"] {
            let event = round_trip(&end(1, cause, None));
            assert_eq!(event.data.version(), Version::FIRST);
            assert_eq!(said(&event), None);
        }
        assert!(read(&end(1, "finished", Some(NOTHING))).is_err());
        assert!(read(&end(2, "finished", None)).is_err(), "one stored form");
        assert!(read(&end(2, "finished", Some("null"))).is_err());
    }

    #[test]
    fn what_goes_on_is_said_whole_in_order_and_of_a_turn_that_finished() {
        let refused = |cause, on: &str| read(&end(2, cause, Some(on))).map(|_| ());
        assert_eq!(refused("finished", WORK), Ok(()));
        for cause in ["interrupted", "session_ended"] {
            assert_eq!(refused(cause, NOTHING), Err(EventError::GoesOn), "{cause}");
        }
        let two = |one: &str, next: &str| {
            format!(
                r#"{{"background":[{{"kind":"{one}","count":1}},{{"kind":"{next}","count":1}}],"timed_prompts":0}}"#
            )
        };
        assert_eq!(refused("finished", &two("command", "worker")), Ok(()));
        for (one, next) in [("worker", "command"), ("command", "command")] {
            assert_eq!(
                refused("finished", &two(one, next)),
                Err(EventError::GoesOn),
                "{one}, {next}"
            );
        }
        for unread in [
            // One of the two alone says too little to be taken for the whole.
            r#"{"background":[]}"#,
            r#"{"timed_prompts":0}"#,
            r#"{"background":null,"timed_prompts":0}"#,
            r#"{"background":[{"kind":"command","count":0}],"timed_prompts":0}"#,
            r#"{"background":[{"kind":"shell","count":1}],"timed_prompts":0}"#,
            r#"{"background":[{"kind":"command","count":1,"command":"make"}],"timed_prompts":0}"#,
            r#"{"background":[],"timed_prompts":0,"prompt":"look again"}"#,
        ] {
            assert!(read(&end(2, "finished", Some(unread))).is_err(), "{unread}");
        }
    }

    #[test]
    fn a_source_reports_a_person_or_another_agent_as_the_prompter_of_a_turn() {
        let data = format!(r#"{{"about":"{EVENT}","on":{{"kind":"started"}}}}"#);
        let reported = |actor: &str| {
            read(&text(EVENT, "turn.reported", &data, actor, Depth::Turn)).map(|_| ())
        };
        let agent = |id: &str| format!(r#"{{"kind":"agent","agent":"{id}"}}"#);
        assert_eq!(reported(PERSON), Ok(()));
        assert_eq!(reported(&agent(OTHER)), Ok(()));
        for actor in [
            agent(AGENT),
            r#"{"kind":"rule","rule":"until-green","project":null}"#.to_owned(),
            r#"{"kind":"schedule","schedule":"nightly-import","project":null}"#.to_owned(),
        ] {
            assert_eq!(reported(&actor), Err(EventError::Actor), "{actor}");
        }
        assert_eq!(reported("null"), Err(EventError::NoActor));
        let on_an_end = data.replace("started", "ended");
        assert!(matches!(
            read(&text(
                EVENT,
                "turn.reported",
                &on_an_end,
                PERSON,
                Depth::Turn
            )),
            Err(EventError::Data { .. })
        ));
    }

    #[test]
    fn a_report_has_the_id_derived_from_its_event_kind_and_source() {
        let data = format!(r#"{{"about":"{EVENT}","on":{{"kind":"started"}}}}"#);
        let id = EventId::reported(&ReportKey {
            about: EVENT.parse().unwrap(),
            kind: KindName::known("turn.reported"),
            source: Source::Hook,
        })
        .to_string();
        let event = text(&id, "turn.reported", &data, PERSON, Depth::Turn);
        assert!(made(&event).is_ok());
        let made_id = text(EVENT, "turn.reported", &data, PERSON, Depth::Turn);
        assert!(read(&made_id).is_ok());
        assert_eq!(made(&made_id).unwrap_err(), EventError::Id);
        let other_source = event.replace(r#""source":"hook""#, r#""source":"telemetry""#);
        assert_eq!(made(&other_source).unwrap_err(), EventError::Id);
    }
}
