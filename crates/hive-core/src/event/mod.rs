//! Events: the envelope that every event shares, and the kinds of event in their families.
//!
//! An event is an immutable record of one thing that happened, in a shape that is the same for
//! every harness (`docs/concepts/event.md`). Every view of Hive is computed from events and from
//! nothing else, so the records of the spine are projections of them.
//!
//! The envelope says what every event says: its id, when it happened, on which node, how Hive
//! learned of it, where it belongs in the tree, who caused it, and its kind with the kind's
//! version. The data says the facts of that kind, and none of the fields that the envelope owns.
//! An event carries facts about what happened: ids, names, numbers and durations. Text that an
//! agent or a person wrote is a body, stored apart and referred to.
//!
//! Each kind sits at a depth of the tree, from the installation down to a turn, and its envelope
//! carries every id down to that depth. A kind names its actor, as a command, an answer or a
//! source's report of who prompted does; or names none, as an observation that nobody caused does,
//! or an occurrence that not every source of it knows the cause of; or either, as its data says
//! ([`Who`]). The envelope checks both for every kind in one place, [`EventFields::check`].
//!
//! What is written is strict, and what is read is kept. A node makes an event through
//! [`Event::new`], which checks every rule and the id. A node that reads an event of another node
//! or another version never drops it and never refuses it for a rule ([`ReadEvent`]): it reads it
//! in full where it can, and otherwise keeps the whole text as it came ([`Unread`]), so that it is
//! stored and forwarded unchanged. A field that a later version adds to the envelope never changes
//! what the other fields mean, so a read event keeps such a field and writes it back.
//!
//! Each kind declares how the id of its event is given ([`Keying`]): made, derived from the key of
//! its occurrence, or, for a source's report, derived from the event it is about. Two events with
//! one id say the same, in everything but the source and its time, so a kind that more than one
//! source can write for one occurrence carries only what every such source reports alike, and what
//! only some sources know is each source's report.
//!
//! A kind's data never changes in place. A change is a new version of the kind, and reading an
//! older version brings it up to the new one (an upcast, [`Kind::upcast`]).
//!
//! Late events are normal, and projections accept events in any order. So the data of a kind is
//! checked only for what the one event may say: its shape, the rules of its leaf types, and the
//! rules among the facts that it carries together. A rule between two events is checked before the
//! event of a command is written, and a record reports it as a contradiction where late events
//! produce it all the same.

use core::fmt;

use serde::ser::SerializeMap;
use serde::{Serialize, Serializer};
use serde_json::value::RawValue;

use crate::actor::Actor;
use crate::finding::FindingError;
use crate::id::{AgentId, ExternalId, NodeId, RunId, SessionId, TurnId};
use crate::needs::NeedsError;
use crate::plan::PlanError;
use crate::spine::SpineError;
use crate::task::TaskError;
use crate::time::Timestamp;

pub mod account;
pub mod agent;
pub mod analysis;
pub mod artifact;
pub mod bounds;
pub mod budget;
mod id;
pub mod import;
mod kind;
pub mod log;
pub mod model_request;
pub mod needs;
pub mod permission;
pub mod placement;
pub mod plan;
mod read;
pub mod route;
pub mod rule;
pub mod run;
pub mod schedule;
pub mod secret;
pub mod session;
pub mod skill;
pub mod steer;
pub mod task;
pub mod template;
pub mod timer;
pub mod tool;
pub mod turn;
pub mod workspace;

pub use id::{EventId, EventKey, ReportKey};
pub use kind::{Depth, Keying, Kind, KindName, Version, Who};
pub use read::{NotAnEvent, ReadEvent, Stated, Unread, Why};

use kind::read_kind;

/// Lists every kind of event that this build reads and writes, and makes [`Data`] from them.
///
/// The kinds after `; tests:` are kinds of the tests of this crate alone, such as a kind in its
/// second version with an upcast from its first, made for the tests of the reader. The reader
/// reads them in a build of the tests and in no other, and they are in neither [`Data::KINDS`] nor
/// the exported schema, so no golden file, ledger or page names them.
macro_rules! kinds {
    (
        $($(#[$doc:meta])* $variant:ident($kind:ty),)*
        ; tests: $($(#[$test_doc:meta])* $test_variant:ident($test_kind:ty),)*
    ) => {
        /// The data of an event of a kind that this build knows, one variant per kind.
        ///
        /// Serialised as the data of its kind alone. The envelope writes the kind's stored name and
        /// version beside it.
        #[derive(Clone, PartialEq, Eq, Debug, Serialize)]
        #[serde(untagged)]
        pub enum Data {
            $($(#[$doc])* $variant($kind),)*
            // A kind of the tests is a type of the tests, which no other crate can name.
            $(#[cfg(test)] #[allow(private_interfaces)] $(#[$test_doc])* $test_variant($test_kind),)*
        }

        impl Data {
            /// The stored name of every kind, in the order of the list below.
            pub const KINDS: &'static [&'static str] = &[$(<$kind as Kind>::NAME,)*];

            /// The stored name of the kind.
            pub fn name(&self) -> &'static str {
                match self {
                    $(Self::$variant(_) => <$kind as Kind>::NAME,)*
                    $(#[cfg(test)] Self::$test_variant(_) => <$test_kind as Kind>::NAME,)*
                }
            }

            /// The version in which this build writes the data: the lowest of the versions it
            /// writes of the kind that holds it ([`Kind::version`]), which for most kinds is the
            /// latest.
            pub fn version(&self) -> Version {
                match self {
                    $(Self::$variant(data) => data.version(),)*
                    $(#[cfg(test)] Self::$test_variant(data) => data.version(),)*
                }
            }

            /// The least and the most depth at which the kind sits.
            pub fn depth(&self) -> (Depth, Depth) {
                match self {
                    $(Self::$variant(_) => <$kind as Kind>::DEPTH,)*
                    $(#[cfg(test)] Self::$test_variant(_) => <$test_kind as Kind>::DEPTH,)*
                }
            }

            /// Whether the kind is caused by someone.
            pub fn who(&self) -> Who {
                match self {
                    $(Self::$variant(_) => <$kind as Kind>::WHO,)*
                    $(#[cfg(test)] Self::$test_variant(_) => <$test_kind as Kind>::WHO,)*
                }
            }

            /// How the id of the kind's event is given.
            pub fn keying(&self) -> Keying {
                match self {
                    $(Self::$variant(_) => <$kind as Kind>::KEYING,)*
                    $(#[cfg(test)] Self::$test_variant(_) => <$test_kind as Kind>::KEYING,)*
                }
            }

            /// The harness's own id of the occurrence, where the kind carries one.
            pub fn key(&self) -> Option<&ExternalId> {
                match self {
                    $(Self::$variant(data) => data.key(),)*
                    $(#[cfg(test)] Self::$test_variant(data) => data.key(),)*
                }
            }

            /// The session that the key of the occurrence belongs to, where the data names it
            /// ([`Kind::key_session`]).
            pub fn key_session(&self) -> Option<SessionId> {
                match self {
                    $(Self::$variant(data) => data.key_session(),)*
                    $(#[cfg(test)] Self::$test_variant(data) => data.key_session(),)*
                }
            }

            /// The id of the event that a source's report is about, for a report.
            pub fn about(&self) -> Option<EventId> {
                match self {
                    $(Self::$variant(data) => data.about(),)*
                    $(#[cfg(test)] Self::$test_variant(data) => data.about(),)*
                }
            }

            fn check(&self, event: &EventFields) -> Result<(), EventError> {
                match self {
                    $(Self::$variant(data) => data.check(event),)*
                    $(#[cfg(test)] Self::$test_variant(data) => data.check(event),)*
                }
            }

            fn check_making(&self, event: &EventFields) -> Result<(), EventError> {
                match self {
                    $(Self::$variant(data) => data.check_making(event),)*
                    $(#[cfg(test)] Self::$test_variant(data) => data.check_making(event),)*
                }
            }

            /// The latest version that this build writes of the kind with this name, or `None`
            /// for a kind it does not know.
            pub(crate) fn current(name: &str) -> Option<Version> {
                $(if name == <$kind as Kind>::NAME {
                    return Some(<$kind as Kind>::VERSION);
                })*
                $(#[cfg(test)]
                if name == <$test_kind as Kind>::NAME {
                    return Some(<$test_kind as Kind>::VERSION);
                })*
                None
            }

            /// The oldest version that this build writes of the kind with this name
            /// ([`Kind::OLDEST`]), or `None` for a kind it does not know.
            #[cfg(test)]
            pub(crate) fn oldest(name: &str) -> Option<Version> {
                $(if name == <$kind as Kind>::NAME {
                    return Some(<$kind as Kind>::OLDEST);
                })*
                None
            }

            /// What every kind declares, with the schema of its data, in the order of the list:
            /// for each kind, every version that this build writes, the oldest first.
            pub(crate) fn schemas(
                generator: &mut schemars::SchemaGenerator,
            ) -> Vec<KindSchema> {
                let mut schemas = Vec::new();
                $(
                    for (version, data) in <$kind as Kind>::older_schemas(generator) {
                        schemas.push(KindSchema {
                            name: <$kind as Kind>::NAME,
                            version,
                            depth: <$kind as Kind>::DEPTH,
                            who: <$kind as Kind>::WHO,
                            data,
                        });
                    }
                    schemas.push(KindSchema {
                        name: <$kind as Kind>::NAME,
                        version: <$kind as Kind>::VERSION,
                        depth: <$kind as Kind>::DEPTH,
                        who: <$kind as Kind>::WHO,
                        data: <$kind as Kind>::schema(generator),
                    });
                )*
                schemas
            }

            /// Reads the data of a known kind in a version this build knows, from its text.
            fn read(name: &str, version: Version, data: &RawValue) -> Result<Self, EventError> {
                $(if name == <$kind as Kind>::NAME {
                    return read_kind::<$kind>(version, data).map(Self::$variant);
                })*
                $(#[cfg(test)]
                if name == <$test_kind as Kind>::NAME {
                    return read_kind::<$test_kind>(version, data).map(Self::$test_variant);
                })*
                Err(EventError::KindName)
            }

            /// The name of every kind by its type, with its stored name, in the order of the list.
            #[cfg(test)]
            pub(crate) fn names_by_type() -> Vec<(KindName, &'static str)> {
                vec![$((KindName::of::<$kind>(), <$kind as Kind>::NAME),)*]
            }
        }

        // A kind is a type that this list names: see `kind::sealed`.
        $(impl kind::sealed::Listed for $kind {})*
        $(#[cfg(test)] impl kind::sealed::Listed for $test_kind {})*

        $(impl From<$kind> for Data {
            fn from(data: $kind) -> Self {
                Self::$variant(data)
            }
        })*
    };
}

kinds! {
    /// `run.started`
    RunStarted(run::Started),
    /// `run.ended`
    RunEnded(run::Ended),
    /// `agent.started`
    AgentStarted(agent::Started),
    /// `agent.finished`
    AgentFinished(agent::Finished),
    /// `session.started`
    SessionStarted(session::Started),
    /// `session.launched`
    SessionLaunched(session::Launched),
    /// `session.reported`
    SessionReported(session::Reported),
    /// `session.ended`
    SessionEnded(session::Ended),
    /// `session.compacted`
    SessionCompacted(session::Compacted),
    /// `session.resumed`
    SessionResumed(session::Resumed),
    /// `turn.started`
    TurnStarted(turn::Started),
    /// `turn.ended`
    TurnEnded(turn::Ended),
    /// `turn.reported`
    TurnReported(turn::Reported),
    /// `tool.called`
    ToolCalled(tool::Called),
    /// `tool.finished`
    ToolFinished(tool::Finished),
    /// `tool.reported`
    ToolReported(tool::Reported),
    /// `permission.requested`
    PermissionRequested(permission::Requested),
    /// `permission.decided`
    PermissionDecided(permission::Decided),
    /// `permission.reported`
    PermissionReported(permission::Reported),
    /// `permission.mode_set`
    PermissionModeSet(permission::ModeSet),
    /// `placement.decided`
    PlacementDecided(placement::Decided),
    /// `schedule.fired`
    ScheduleFired(schedule::Fired),
    /// `workflow.step_started`
    WorkflowStepStarted(schedule::StepStarted),
    /// `route.checked`
    RouteChecked(route::Checked),
    /// `model_request.completed`
    ModelRequestCompleted(model_request::Completed),
    /// `model_request.failed`
    ModelRequestFailed(model_request::Failed),
    /// `model_request.retried`
    ModelRequestRetried(model_request::Retried),
    /// `model_request.refused`
    ModelRequestRefused(model_request::Refused),
    /// `model_request.fell_back`
    ModelRequestFellBack(model_request::FellBack),
    /// `model_request.reported`
    ModelRequestReported(model_request::Reported),
    /// `account.limit_observed`
    AccountLimitObserved(crate::account::Limit),
    /// `account.profile_changed`
    AccountProfileChanged(account::ProfileChanged),
    /// `secret.used`
    SecretUsed(secret::Used),
    /// `secret.denied`
    SecretDenied(secret::Denied),
    /// `secret.caught`
    SecretCaught(secret::Caught),
    /// `secret.exposed`
    SecretExposed(secret::Exposed),
    /// `rule.decided`
    RuleDecided(rule::Decided),
    /// `secret.stored`
    SecretStored(secret::Stored),
    /// `secret.rotated`
    SecretRotated(secret::Rotated),
    /// `secret.scoped`
    SecretScoped(secret::Scoped),
    /// `secret.removed`
    SecretRemoved(secret::Removed),
    /// `needs_you.raised`
    NeedsYouRaised(crate::needs::RaisedItem),
    /// `needs_you.answered`
    NeedsYouAnswered(needs::Answered),
    /// `needs_you.expired`
    NeedsYouExpired(needs::Expired),
    /// `needs_you.withdrawn`
    NeedsYouWithdrawn(needs::Withdrawn),
    /// `needs_you.deferred`
    NeedsYouDeferred(needs::Deferred),
    /// `task.created`
    TaskCreated(task::Created),
    /// `task.updated`
    TaskUpdated(task::Updated),
    /// `task.item_checked`
    TaskItemChecked(task::ItemChecked),
    /// `task.check_failed`
    TaskCheckFailed(task::CheckFailed),
    /// `plan.matched`
    PlanMatched(plan::Matched),
    /// `plan.checked`
    PlanChecked(crate::plan::ProposedPlan),
    /// `plan.question_asked`
    PlanQuestionAsked(plan::QuestionAsked),
    /// `plan.question_answered`
    PlanQuestionAnswered(plan::QuestionAnswered),
    /// `plan.approved`
    PlanApproved(plan::Approved),
    /// `plan.rejected`
    PlanRejected(plan::Rejected),
    /// `analysis.finding_recorded`
    AnalysisFindingRecorded(crate::finding::Finding),
    /// `analysis.proposal_made`
    AnalysisProposalMade(crate::finding::ProposedChange),
    /// `analysis.proposal_decided`
    AnalysisProposalDecided(analysis::ProposalDecided),
    /// `loop.iteration`
    LoopIteration(schedule::Iteration),
    /// `workflow.step_finished`
    WorkflowStepFinished(schedule::StepFinished),
    /// `template.ran`
    TemplateRan(template::Ran),
    /// `agent.message_sent`
    AgentMessageSent(agent::MessageSent),
    /// `artifact.produced`
    ArtifactProduced(artifact::Produced),
    /// `workspace.recorded`
    WorkspaceRecorded(workspace::Recorded),
    /// `session.status_read`
    SessionStatusRead(session::StatusRead),
    /// `skill.loaded`
    SkillLoaded(skill::Loaded),
    /// `import.progressed`
    ImportProgressed(import::Progressed),
    /// `timer.set`
    TimerSet(timer::Set),
    /// `timer.fired`
    TimerFired(timer::Fired),
    /// `timer.cancelled`
    TimerCancelled(timer::Cancelled),
    /// `session.prompted`
    SessionPrompted(session::Prompted),
    /// `session.interrupted`
    SessionInterrupted(session::Interrupted),
    /// `session.given`
    SessionGiven(session::Given),
    /// `session.instructed`
    SessionInstructed(session::Instructed),
    /// `run.defined`
    RunDefined(run::Defined),
    /// `session.met`
    SessionMet(session::Met),
    /// `session.handed_off`
    SessionHandedOff(session::HandedOff),
    /// `budget.set`
    BudgetSet(budget::Set),
    /// `budget.reached`
    BudgetReached(budget::Reached),
    /// `budget.refused`
    BudgetRefused(budget::Refused),
    /// `needs_you.rules_confirmed`
    NeedsYouRulesConfirmed(needs::RulesConfirmed),
    /// `needs_you.rules_lapsed`
    NeedsYouRulesLapsed(needs::RulesLapsed),
    /// `secret.passed`
    SecretPassed(secret::Unchecked),
    /// `secret.allowed`
    SecretAllowed(secret::Allowed),
    /// `task.retitled`
    TaskRetitled(task::Retitled),
    /// `task.item_unchecked`
    TaskItemUnchecked(task::ItemUnchecked),
    /// `steer.switched`
    SteerSwitched(steer::Switched),
    /// `account.skip_set`
    AccountSkipSet(account::SkipSet),
    /// `account.reordered`
    AccountReordered(account::Reordered),
    /// `session.prompt_reached`
    SessionPromptReached(session::PromptReached),
    /// `template.confirmed`
    TemplateConfirmed(template::Confirmed),
    /// `secret.searched`
    SecretSearched(secret::Searched),
    /// `secret.allowance_ended`
    SecretAllowanceEnded(secret::AllowanceEnded),
    /// `secret.file_allowed`
    SecretFileAllowed(secret::FileAllowed),
    /// `log.loss_accepted`
    LogLossAccepted(log::LossAccepted),
    /// `run.bounded`
    RunBounded(bounds::Bounded),
    /// `run.paused`
    RunPaused(bounds::Paused),
    /// `run.resumed`
    RunResumed(bounds::Resumed),
    /// `run.stopping`
    RunStopping(bounds::Stopping),
    /// `agent.worker_allowed`
    AgentWorkerAllowed(bounds::WorkerAllowed),
    /// `agent.worker_refused`
    AgentWorkerRefused(bounds::WorkerRefused),
    /// `agent.worker_messaged`
    AgentWorkerMessaged(bounds::WorkerMessaged),
    /// `agent.review_started`
    AgentReviewStarted(bounds::ReviewStarted),
    /// `agent.review_finished`
    AgentReviewFinished(bounds::ReviewFinished),
    ; tests:
    /// `probe.made`, in its second version, which the tests read from its first by its upcast.
    Probe(tests::Probe),
}

/// What a kind declares in one version that this build writes, with the schema of its data in that
/// version: what the exported schema says of the kind in that version.
pub(crate) struct KindSchema {
    /// The stored name.
    pub name: &'static str,
    /// The version.
    pub version: Version,
    /// The least and the most depth at which the kind sits.
    pub depth: (Depth, Depth),
    /// Whether the kind is caused by someone.
    pub who: Who,
    /// The schema of the data.
    pub data: schemars::Schema,
}

impl KindSchema {
    /// The name of the schema of the data under `$defs`: the stored name for the latest version
    /// of the kind, and the stored name with `.v` and the number for an older one that this build
    /// still writes, as `model_request.completed.v1`.
    pub fn definition(&self) -> String {
        if Data::current(self.name) == Some(self.version) {
            self.name.to_owned()
        } else {
            format!("{}.v{}", self.name, self.version.get())
        }
    }
}

/// How Hive learned of an event (`docs/concepts/event.md`).
///
/// Serialised as `"launch_stream"`, `"hook"`, `"telemetry"`, `"status_line"`,
/// `"transcript_import"` or `"hive"`. A source is open: a later build may name a new one, such as
/// a new surface of a harness, and this build keeps any name of the same grammar as it came
/// ([`Source::Other`]): 1 to 64 of `a` to `z`, `0` to `9` and `_`, with a letter first.
#[derive(
    Clone, PartialEq, Eq, Hash, Debug, Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(try_from = "String", into = "String")]
#[schemars(schema_with = "source_schema")]
pub enum Source {
    /// The event stream of a session that Hive launched.
    LaunchStream,
    /// A hook of the harness, as for a session that the person started by hand.
    Hook,
    /// The telemetry that the harness exports.
    Telemetry,
    /// The status line that the harness feeds.
    StatusLine,
    /// A transcript, read by the importer for history and for gaps.
    TranscriptImport,
    /// Hive itself: the router, the scheduler, the inbox, the planner and every command.
    Hive,
    /// A source that this build has no name for, by the name it came with.
    Other(SourceName),
}

/// The name of a source that this build does not know, kept as it came.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct SourceName(String);

impl SourceName {
    /// The name as text.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl Source {
    /// The sources that this build names, with their stored names.
    const NAMED: [(Self, &'static str); 6] = [
        (Self::LaunchStream, "launch_stream"),
        (Self::Hook, "hook"),
        (Self::Telemetry, "telemetry"),
        (Self::StatusLine, "status_line"),
        (Self::TranscriptImport, "transcript_import"),
        (Self::Hive, "hive"),
    ];

    /// The stored name of the source.
    pub fn as_str(&self) -> &str {
        match self {
            Self::Other(name) => name.as_str(),
            known => Self::NAMED
                .iter()
                .find(|(source, _)| source == known)
                .map_or("", |(_, name)| name),
        }
    }
}

/// A text that is no name of a source.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct NotSource(String);

impl fmt::Display for NotSource {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{:?} is no name of a source: 1 to 64 of a to z, 0 to 9 and _, with a letter first",
            self.0
        )
    }
}

impl std::error::Error for NotSource {}

impl TryFrom<String> for Source {
    type Error = NotSource;

    fn try_from(text: String) -> Result<Self, NotSource> {
        if let Some((source, _)) = Self::NAMED.iter().find(|(_, name)| *name == text) {
            return Ok(source.clone());
        }
        if KindName::is_word(&text) && text.len() <= KindName::MAX_LEN {
            Ok(Self::Other(SourceName(text)))
        } else {
            Err(NotSource(text))
        }
    }
}

impl From<Source> for String {
    fn from(source: Source) -> Self {
        match source {
            Source::Other(name) => name.0,
            known => known.as_str().to_owned(),
        }
    }
}

/// The schema of a source: a word of the grammar of a stored name, at most 64 characters, which
/// the names of this build follow as well.
fn source_schema(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
    crate::schema::text(&format!("^{}$", kind::WORD_PATTERN), 1, KindName::MAX_LEN)
}

/// An event that keeps the rules of its envelope and of its kind. [`Event::new`] makes one and
/// checks every rule, and reading makes one through [`ReadEvent`] where this build can read the
/// event in full.
///
/// Serialised flat, as the envelope's fields and the data of the kind:
/// `{"id":"<id>","at":"...","node":"<id>","source":"hook","run":"<id>","agent":null,"session":null,"turn":null,"actor":{...},"kind":"run.ended","version":1,"data":{...}}`.
/// An id or an actor that is `null` may be left out, and reads as `null`. A field of the envelope
/// that this build does not know, which a later build wrote, is kept as it came and written after
/// the others, in the order it came.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Event(EventFields, Extra);

/// The fields of the envelope that this build does not know, each as its text, in their order.
#[derive(Clone, Debug, Default)]
struct Extra(Vec<(String, Box<RawValue>)>);

impl PartialEq for Extra {
    fn eq(&self, other: &Self) -> bool {
        let texts = |extra: &Self| -> Vec<(String, String)> {
            extra
                .0
                .iter()
                .map(|(name, text)| (name.clone(), text.get().to_owned()))
                .collect()
        };
        texts(self) == texts(other)
    }
}

impl Eq for Extra {}

impl Event {
    /// Makes the event from its fields, or says which rule they break: every rule of the envelope
    /// and of its kind, and its id, derived from the key where the kind names one and made
    /// otherwise.
    pub fn new(fields: EventFields) -> Result<Self, EventError> {
        fields.check()?;
        Ok(Self(fields, Extra::default()))
    }

    /// The fields, to change them and make the event again. A field of the envelope that this
    /// build does not know is not among them.
    pub fn into_fields(self) -> EventFields {
        self.0
    }

    /// The fields of the envelope that this build does not know, by name and text.
    pub fn unknown_fields(&self) -> impl Iterator<Item = (&str, &str)> {
        self.1
            .0
            .iter()
            .map(|(name, text)| (name.as_str(), text.get()))
    }
}

impl core::ops::Deref for Event {
    type Target = EventFields;

    fn deref(&self) -> &EventFields {
        &self.0
    }
}

impl Serialize for Event {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut event = serializer.serialize_map(None)?;
        self.0.write(&mut event)?;
        for (name, text) in &self.1.0 {
            event.serialize_entry(name, text)?;
        }
        event.end()
    }
}

/// The fields of an event: the envelope and the data. [`Event::new`] checks them.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct EventFields {
    /// The event's id, unique and stable.
    pub id: EventId,
    /// When it happened, from the source's clock.
    pub at: Timestamp,
    /// The node where it happened.
    pub node: NodeId,
    /// How Hive learned of it.
    pub source: Source,
    /// The run it belongs to, or `None` for a fact of the installation.
    pub run: Option<RunId>,
    /// The agent it belongs to.
    pub agent: Option<AgentId>,
    /// The session it belongs to.
    pub session: Option<SessionId>,
    /// The turn it belongs to.
    pub turn: Option<TurnId>,
    /// Who caused it: a person, an agent, a schedule or a rule, or `None` where nobody did.
    pub actor: Option<Actor>,
    /// The kind, by its data, which knows its name and its version.
    pub data: Data,
}

/// How deep ids of the tree sit, given which of `run`, `agent`, `session` and `turn` are there:
/// the deepest of them, once each has the ids above it.
fn depth_of(ids: [bool; 4]) -> Result<Depth, EventError> {
    let present = ids.iter().take_while(|present| **present).count();
    if ids[present..].contains(&true) {
        return Err(EventError::TreeGap);
    }
    Ok([
        Depth::Installation,
        Depth::Run,
        Depth::Agent,
        Depth::Session,
        Depth::Turn,
    ][present])
}

impl EventFields {
    /// How deep the envelope sits: the deepest of its ids, once each id has the ids above it.
    pub fn depth(&self) -> Result<Depth, EventError> {
        depth_of([
            self.run.is_some(),
            self.agent.is_some(),
            self.session.is_some(),
            self.turn.is_some(),
        ])
    }

    /// The rules of the envelope and of the kind, for every kind in one place: an id implies the
    /// ids above it, the ids reach the depth of the kind and go no deeper, the envelope names an
    /// actor where its kind names one and none where its kind names none ([`Who`]), and then the
    /// kind's own rules. Reading holds an event to these, and keeps it unread where it breaks one.
    pub fn rules(&self) -> Result<(), EventError> {
        let depth = self.depth()?;
        let (least, most) = self.data.depth();
        if depth < least {
            return Err(EventError::TooShallow);
        }
        if depth > most {
            return Err(EventError::TooDeep);
        }
        match (self.data.who(), &self.actor) {
            (Who::Needed, None) => return Err(EventError::NoActor),
            (Who::Absent, Some(_)) => return Err(EventError::Actor),
            _ => {}
        }
        self.data.check(self)
    }

    /// The key of the occurrence, for an event of a kind keyed by its occurrence that names the
    /// harness's own id of it: the session that the key belongs to, the envelope's or the one that
    /// the data names ([`Kind::key_session`]), the kind, and that id. `None` for an event of
    /// another kind, and for one that names no id of the harness, whose id is made.
    pub fn key(&self) -> Option<EventKey> {
        if self.data.keying() != Keying::Occurrence {
            return None;
        }
        let harness_id = self.data.key()?;
        let session = self.data.key_session().or(self.session)?;
        Some(EventKey {
            session,
            kind: KindName::known(self.data.name()),
            harness_id: harness_id.clone(),
        })
    }

    /// Every rule of [`EventFields::rules`], the id, and the rules that only a writer holds
    /// ([`Kind::check_making`]). The id follows the kind's [`Keying`]: an event of a kind keyed by
    /// its occurrence that names the harness's own id of it has the id derived from its key, a
    /// source's report has the id derived from the event it is about, its kind and its source, and
    /// every other event a made id. Making an event holds it to these. Reading does not derive an
    /// id again and holds none of them: an id is what its writer gave it.
    pub fn check(&self) -> Result<(), EventError> {
        self.rules()?;
        let kind = KindName::known(self.data.name());
        let derived = match self.data.keying() {
            Keying::Unkeyed => None,
            Keying::Occurrence => self.key().map(|key| EventId::derived(&key)),
            Keying::Report => self.data.about().map(|about| {
                EventId::reported(&ReportKey {
                    about,
                    kind,
                    source: self.source.clone(),
                })
            }),
        };
        let id_fits = match derived {
            Some(derived) => derived == self.id,
            None => !self.id.is_derived(),
        };
        if !id_fits {
            return Err(EventError::Id);
        }
        self.data.check_making(self)
    }

    /// Writes the fields that this build knows into a map, in their order.
    fn write<M: SerializeMap>(&self, event: &mut M) -> Result<(), M::Error> {
        event.serialize_entry("id", &self.id)?;
        event.serialize_entry("at", &self.at)?;
        event.serialize_entry("node", &self.node)?;
        event.serialize_entry("source", &self.source)?;
        event.serialize_entry("run", &self.run)?;
        event.serialize_entry("agent", &self.agent)?;
        event.serialize_entry("session", &self.session)?;
        event.serialize_entry("turn", &self.turn)?;
        event.serialize_entry("actor", &self.actor)?;
        event.serialize_entry("kind", self.data.name())?;
        event.serialize_entry("version", &self.data.version())?;
        event.serialize_entry("data", &self.data)
    }
}

impl Serialize for EventFields {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut event = serializer.serialize_map(None)?;
        self.write(&mut event)?;
        event.end()
    }
}

/// A rule of an event that its fields break.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum EventError {
    /// A text that is not the stored name of a kind.
    KindName,
    /// A version of 0. The first version is 1.
    VersionZero,
    /// A version of a known kind older than the one this build writes, with no way to bring it up.
    NoUpcast(&'static str),
    /// Data that does not read as the data of its kind and version.
    Data {
        /// The kind.
        kind: &'static str,
        /// What the reader said.
        reason: String,
    },
    /// A field of the envelope that is missing, written twice, or of a form this build does not
    /// read, with the reader's word on it.
    Envelope(String),
    /// A kind that this build does not know.
    UnknownKind,
    /// A version that is no whole number from 1 that a version holds.
    NotVersion,
    /// A version of a known kind later than the one this build writes.
    LaterVersion,
    /// An id of the tree without the ids above it, such as a session without its agent.
    TreeGap,
    /// An envelope that lacks an id the kind needs.
    TooShallow,
    /// An envelope with an id deeper than the kind sits.
    TooDeep,
    /// No actor, where the kind, or the case of the kind that the data says, names one.
    NoActor,
    /// An actor that the kind does not admit, such as one on an observation that nobody caused.
    Actor,
    /// An id that does not fit its kind's [`Keying`]: a derived id where the event has no key, or
    /// an id other than the one derived from its key or, for a report, from the event it is about.
    Id,
    /// Facts of the event that break a rule of the spine.
    Spine(SpineError),
    /// A list that names one thing twice, such as an earlier session.
    Duplicate,
    /// A start of a session that the harness named, under a session other than the one derived
    /// from the harness's name and id, or a start that names no id of the harness under a derived
    /// session. Only a writer holds it.
    SessionId,
    /// A start or an end of a worker that a harness named, about an agent other than the one
    /// derived from the session that the harness reported it in and the harness's id of it. Only a
    /// writer holds it.
    Worker,
    /// A task of a harness's own list under an id other than the one derived from the envelope's
    /// session and the harness's id of the task. Only a writer holds it.
    Mirror,
    /// A launch of a session with some but not all of a cause, a carry and the session it
    /// continues, or that continues itself.
    Launch,
    /// A list that must name at least one thing and names none, such as the parts of a route.
    NoParts,
    /// A retry that names the first attempt, which is no retry, or no attempt at all.
    Attempt,
    /// A status code of an answer outside 100 to 599.
    Status,
    /// A fallback to the model that was asked for.
    SameModel,
    /// An action of the sanitizer that its door does not allow, such as a typed prompt rewritten.
    Door,
    /// A rewrite that does not fit what matched: a known value masked, or a pattern's replaced.
    Match,
    /// Facts of the event that break a rule of a needs-you item or an answer.
    Needs(NeedsError),
    /// Facts of the event that break a rule of a task or a check.
    Task(TaskError),
    /// A script that failed by its event and passed by its end, the exit code 0.
    Passed,
    /// Facts of the event that break a rule of a plan or of a decision on it.
    Plan(PlanError),
    /// A question of an interview that recommends no option it offers.
    Question,
    /// Facts of the event that break a rule of a proposal or of a decision on it.
    Finding(FindingError),
    /// The end of a step that does not fit its kind: an exit or an output that is not a script's,
    /// an exit that does not fit the outcome, an answer that is not a gate's, or outputs out of
    /// order or named twice.
    Step,
    /// A script's exit that does not fit the condition of an iteration, or a stop rule after a
    /// condition that held.
    Iteration,
    /// A use of a template that names an agent where its rung is no agent, or gives outputs where
    /// it was not answered or acted as a workflow step, or gives them out of order or named twice.
    Rung,
    /// A firing whose unmet conditions do not fit its outcome: none where it was deferred or held,
    /// some where it was not, or out of their order or named twice.
    Firing,
    /// A change of a profile whose account before is the account after.
    Profile,
    /// A skip of an account that is taken back and has an end. Or a new order that does not hold the
    /// accounts of the one before, each once, or that is the one before.
    Accounts,
    /// A report of the accepted changes that a session started with that names none, one twice, or more
    /// than fit.
    Changes,
    /// A message from an agent to itself.
    Message,
    /// An artifact that says neither where it is nor what it holds, or that names its tasks out of
    /// order or twice.
    Artifact,
    /// A record of a workspace from a source other than Hive, with a checkout and a repository
    /// apart, or with a source of a mount on a system other than Linux or without a resolved
    /// folder.
    Workspace,
    /// A progress of an import from a source other than Hive, with more whole lines than bytes,
    /// with bytes and no whole line, or with a head where no whole line was read or none where one
    /// was.
    Import,
    /// An event of a timer from a source other than Hive, or a firing that began before its timer
    /// was due or after the time of the event, or that was late by other than the time from when it
    /// was due to when it began.
    Timer,
    /// A change to the vault whose scope names more than the most of a list, or one twice.
    Scope,
    /// A record of the definitions of a run from a source other than Hive, or that names its
    /// definitions out of their order or one twice.
    Defined,
    /// A budget of a run outside a run or with a day, a budget of a day inside a run or without its
    /// day, or a day that does not start before it ends. Also refused work that names no reached
    /// budget where a higher cap would help, that names one where it would not, or that only waits.
    Budget,
    /// The limits of a decision that name a budget that lowered the tier where nothing lowered it, or
    /// none where something did, or more than two, or a pin with one, that leave out the account that
    /// was chosen, or that name what nobody could weigh out of its order or twice.
    Limits,
    /// A turn of the setting steer from a source other than Hive, or one that turns it on and names no
    /// home.
    Steer,
    /// A yes to lost events from a source other than Hive, or one that names no row of the log and no index,
    /// too many rows, or its rows or its indexes out of their order or one twice.
    Loss,
    /// What goes on after a turn that did not finish, or that names its kinds out of their order or one
    /// twice.
    GoesOn,
    /// That nobody knows who stopped an agent, said of one that was not stopped or that Hive started, or
    /// beside an actor. Also an end that is made of a stopped worker of a harness and names its actor.
    StoppedBy,
    /// An event of the bounds of a run from a source other than Hive. Bounds that name no role or one
    /// twice, that give a worktree to a worker inside a session, or with a check that nobody can make.
    /// A refusal whose numbers, role or worker do not fit what refused. Or a worker that an agent
    /// messages, asks for again or reviews, and that is the agent itself.
    Bounds,
}

impl fmt::Display for EventError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::KindName => f.write_str("a kind is named family.kind, in a-z, 0-9 and _"),
            Self::VersionZero => f.write_str("a version is 1 or more"),
            Self::NoUpcast(kind) => write!(f, "{kind} has no older version to read"),
            Self::Data { kind, reason } => write!(f, "the data of {kind}: {reason}"),
            Self::Envelope(reason) => write!(f, "the envelope: {reason}"),
            Self::UnknownKind => f.write_str("this build does not know the kind"),
            Self::NotVersion => f.write_str("a version is a whole number from 1"),
            Self::LaterVersion => f.write_str("the version is later than this build writes"),
            Self::TreeGap => f.write_str("an id of the tree comes with the ids above it"),
            Self::TooShallow => f.write_str("the envelope lacks an id that the kind needs"),
            Self::TooDeep => f.write_str("the envelope holds an id deeper than the kind sits"),
            Self::NoActor => f.write_str("the kind names its actor"),
            Self::Actor => f.write_str("the kind does not admit this actor"),
            Self::Id => f.write_str(
                "a keyed occurrence has the id derived from its key, a report the id derived from its event, and any other event a made id",
            ),
            Self::Spine(error) => fmt::Display::fmt(error, f),
            Self::Artifact => f.write_str(
                "an artifact says where it is or holds a body, and names each task once, in order",
            ),
            Self::Workspace => f.write_str(
                "only Hive records a workspace, with its checkout and its repository together or neither, and a source of a mount only on Linux beside a resolved folder",
            ),
            Self::Scope => f.write_str(
                "a list of a scope names at most 64, and none twice",
            ),
            Self::Import => f.write_str(
                "only Hive records how far an import read a transcript, with no more whole lines than bytes, bytes only with a whole line, and a head exactly where a whole line was read",
            ),
            Self::Defined => f.write_str(
                "only Hive records the definitions of a run, in the order of their kind, their origin, the name of a role and their version, each once",
            ),
            Self::Budget => f.write_str(
                "a budget of a run stands in that run and has no day, a budget of a day stands in no run and names the day, which starts before it ends, and refused work names a reached budget exactly where a higher cap would let it through",
            ),
            Self::Limits => f.write_str(
                "the limits of a decision name one or two budgets exactly where the tier was lowered, none of them with a pin, leave out no account that was chosen, and name what nobody could weigh in its order, each once",
            ),
            Self::Timer => f.write_str(
                "only Hive sets, fires and cancels a timer, and a firing begins no earlier than its timer was due and no later than its event, late by the time between the two",
            ),
            Self::Steer => f.write_str(
                "only Hive says that steer was turned, and one that turns it on names its home",
            ),
            Self::Loss => f.write_str(
                "only Hive says that lost events were accepted, and it names a row or an index at least, the rows in the order of the log and the indexes in theirs, each once",
            ),
            Self::GoesOn => f.write_str(
                "what goes on after a turn is said of one that finished, each kind of work once and in the order of the kinds",
            ),
            Self::StoppedBy => f.write_str(
                "that nobody knows who stopped an agent is said of a stopped worker of a harness, and beside no actor. An end of such a worker that names who stopped it is not made in the first version, which the second would replace: who knows it writes it in a later version of the kind",
            ),
            Self::Bounds => f.write_str(
                "only Hive bounds a run and lets its workers through, with each role once and each check by another role, a refusal has its numbers exactly where its bound is one, and no agent messages or reviews itself",
            ),
            Self::Message => f.write_str("an agent sends a message to another agent"),
            Self::Iteration => f.write_str(
                "an iteration's condition fits its script, and a condition that held stops no loop by a rule",
            ),
            Self::Rung => f.write_str(
                "only the agent rung of a template names an agent, and only an answered use that is no workflow step gives outputs, sorted by name and each once",
            ),
            Self::Firing => f.write_str(
                "a firing names the conditions that did not hold, in the order node, account, budget and each once, exactly when it was deferred or held",
            ),
            Self::Profile => f.write_str(
                "a profile changes from one account to another, signed out being one of them",
            ),
            Self::Accounts => f.write_str(
                "only a skip that is not taken back has an end, and a new order holds the accounts of the one before, each once, in another order",
            ),
            Self::Changes => f.write_str(
                "only Hive reports the accepted changes that a session started with, and names at least one proposal, each once, and 32 at most",
            ),
            Self::Step => f.write_str(
                "a step ends as its kind does: only a script names an exit and an output, and only a gate an answer",
            ),
            Self::Finding(error) => fmt::Display::fmt(error, f),
            Self::Question => f.write_str("a question recommends an option it offers"),
            Self::Plan(error) => fmt::Display::fmt(error, f),
            Self::Passed => {
                f.write_str("a failed script ended otherwise than with the exit code 0")
            }
            Self::Task(error) => fmt::Display::fmt(error, f),
            Self::Needs(error) => fmt::Display::fmt(error, f),
            Self::Duplicate => f.write_str("a list names each thing once"),
            Self::SessionId => f.write_str(
                "a session that the harness named has the id derived from the harness's name and id, and any other session a made id",
            ),
            Self::Worker => f.write_str(
                "a start or an end of a worker that the harness named is about the agent derived from the worker",
            ),
            Self::Mirror => f.write_str(
                "a task of a harness's own list has the id derived from its session and the harness's id of the task",
            ),
            Self::Launch => f.write_str(
                "a later generation names its cause, its carry and the session it continues, all three, and continues another session",
            ),
            Self::NoParts => f.write_str("the list names at least one thing"),
            Self::Attempt => f.write_str("a retry is attempt 2 or later"),
            Self::Status => f.write_str("a status code of an answer is 100 to 599"),
            Self::SameModel => f.write_str("a fallback moves to another model"),
            Self::Door => f.write_str("the sanitizer does at a door what the door allows"),
            Self::Match => f.write_str("a known value is replaced and a pattern's value masked"),
        }
    }
}

impl std::error::Error for EventError {}

/// What an error of an event breaks ([`EventError::sort`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ErrorSort {
    /// The form of an event, which the exported schema of an event states as well.
    Form,
    /// A rule across fields, which the schema of one event cannot state, with the reason in words.
    Across(&'static str),
}

impl EventError {
    /// Whether the error is one of form or a rule across fields. The match names every variant and
    /// has no wildcard, so a new error is sorted here, where it is made.
    ///
    /// [`EventError::TooShallow`], [`EventError::TooDeep`], [`EventError::NoActor`] and
    /// [`EventError::Actor`] are sorted as the rules across the envelope and the data. The reader
    /// also gives them for an event that breaks what its kind declares whatever its data
    /// ([`Kind::DEPTH`], [`Kind::WHO`]), which the schema does state: a caller that has to tell the
    /// two apart holds the event against its kind as well.
    pub fn sort(&self) -> ErrorSort {
        use ErrorSort::{Across, Form};
        match self {
            Self::KindName
            | Self::VersionZero
            | Self::NoUpcast(_)
            | Self::Data { .. }
            | Self::Envelope(_)
            | Self::UnknownKind
            | Self::NotVersion
            | Self::LaterVersion
            | Self::NoParts
            | Self::Attempt
            | Self::Status
            | Self::Scope => Form,
            Self::TreeGap => Across(
                "the ids of the tree name a run, an agent and a session in order without a gap, a rule across fields of the envelope",
            ),
            Self::TooShallow => Across(
                "the data asks for an id of the tree that its kind does not ask of every event, such as a needs-you item for a crashed session, which sits in that session, a rule across the envelope and the data",
            ),
            Self::TooDeep => Across(
                "the actor asks for an envelope above the deepest that its kind allows, such as a finding by a rule, whose envelope names no agent, a rule across the envelope and the actor",
            ),
            Self::NoActor => Across(
                "the data asks for an actor where its kind names one only in some cases, such as an agent that was stopped or a decision, a rule across the envelope and the data",
            ),
            Self::Actor => Across(
                "the kind of the actor is asked by the data or by the check of its kind, such as the parent of an agent that it starts, a rule across the envelope and the data",
            ),
            Self::Id => Across(
                "the id of an event is derived exactly where its kind and its data give it a key or an event that it is about, a rule across the envelope and the data",
            ),
            Self::Spine(_) => {
                Across("the spine of a session holds across its fields, as the event page says")
            }
            Self::Duplicate => Across(
                "a list names each thing once, such as an earlier session, which the exported schema of a list does not state",
            ),
            Self::SessionId => Across("the session of the data is the session of the envelope"),
            Self::Worker => {
                Across("a worker is named where its kind asks for one, a rule across fields")
            }
            Self::Mirror => Across("a mirrored event names what it mirrors, a rule across fields"),
            Self::Launch => Across(
                "a launch of a session names some of a cause, a carry and the session it continues only with all three, and never continues itself, a rule across fields",
            ),
            Self::SameModel => Across(
                "a fallback goes to a model other than the one that was asked for, a rule across two fields",
            ),
            Self::Door => Across(
                "the action of the sanitizer is one that its door allows, a rule across two fields",
            ),
            Self::Match => Across(
                "a rewrite of the sanitizer fits what matched, a known value or a pattern, a rule across two fields",
            ),
            Self::Needs(_) => Across(
                "a needs-you item and its answer hold rules across their fields, such as an answer that chooses an option or says something",
            ),
            Self::Task(_) => Across(
                "a task or a check holds rules across its fields and lists each item once, such as the actor that ticks it by its kind",
            ),
            Self::Passed => Across(
                "a script that failed by its event did not pass by its end, the exit code 0, a rule across the outcome and the exit",
            ),
            Self::Plan(_) => Across(
                "a plan and a decision on it hold rules across their fields, such as a matched swarm or workflow that names its version",
            ),
            Self::Question => Across(
                "a question of an interview recommends an option that it offers, a rule across its fields",
            ),
            Self::Finding(_) => Across(
                "a proposal and a decision on it hold rules across their fields, such as the events it rests on, ascending and each once",
            ),
            Self::Step => Across(
                "the end of a step fits its kind: an exit and an output only for a script, an answer only for a gate, outputs in order and each once",
            ),
            Self::Iteration => Across(
                "the exit of a script fits the condition of an iteration, and a condition that held stops no loop by a rule, a rule across fields",
            ),
            Self::Rung => Across(
                "a use of a template names an agent only on the agent rung, and gives outputs only where it was answered or acted as a workflow step, in order and each once",
            ),
            Self::Firing => Across(
                "the unmet conditions of a firing fit its outcome, in their order and each once, a rule across fields",
            ),
            Self::Profile => Across(
                "a change of a profile goes from one account to another, a rule across the account before and the account after",
            ),
            Self::Accounts => Across(
                "a skip that is taken back has no end, and a new order holds the accounts of the one before, each once, in another order, rules across the fields of the data",
            ),
            Self::Changes => Across(
                "only Hive reports the accepted changes that a session started with, and names each proposal once, whatever was held of its file, a rule across the source and the entries of a list",
            ),
            Self::Message => Across(
                "an agent sends a message to an agent other than itself, a rule across the envelope and the data",
            ),
            Self::Artifact => Across(
                "an artifact says where it is or what it holds, and names its tasks in order and each once, a rule across fields",
            ),
            Self::Workspace => Across(
                "only Hive records a workspace, with its checkout and its repository together or neither, and a source of a mount only on Linux beside a resolved folder, a rule across the source and the data",
            ),
            Self::Import => Across(
                "only Hive records how far an import read, with no more whole lines than bytes and a head exactly where a whole line was read, a rule across the source and the data",
            ),
            Self::Steer => Across(
                "only Hive says that steer was turned, and one that turns it on names its home, a rule across the source and the data",
            ),
            Self::Loss => Across(
                "only Hive says that lost events were accepted, and it names a row or an index at least, the rows in the order of the log and the indexes in theirs, each once, a rule across the source and the data, across two lists and an order across the items of a list",
            ),
            Self::GoesOn => Across(
                "what goes on after a turn is said of one that finished, each kind of work once and in the order of the kinds, a rule across two fields and an order across the items of a list",
            ),
            Self::StoppedBy => Across(
                "that nobody knows who stopped an agent is said of a stopped worker of a harness, and beside no actor, a rule across two fields and the actor",
            ),
            Self::Bounds => Across(
                "only Hive bounds a run and lets its workers through, with each role once and each check by another role, a refusal has its numbers exactly where its bound is one, and no agent messages or reviews itself, rules across the envelope, the fields of the data and the items of its lists",
            ),
            Self::Defined => Across(
                "only Hive records the definitions of a run, and names them in the order of their kind, their origin, the name of a role and their version, each once, a rule across the source and the data and an order across the items of a list",
            ),
            Self::Budget => Across(
                "a budget of a run stands in that run and has no day, any other budget stands in no run and names its day, which starts before it ends, and refused work names a reached budget exactly where a higher cap would let it through, rules across the envelope and the data",
            ),
            Self::Limits => Across(
                "the limits of a decision name one or two budgets exactly where its reason says that the tier was lowered, none of them with a pin, leave out no account that was chosen, and name what nobody could weigh in its order, each once, rules across the data and an order across the items of a list",
            ),
            Self::Timer => Across(
                "only Hive sets, fires and cancels a timer, and a firing begins between the time its timer was due and the time of its event, a rule across the source, the times and the data",
            ),
        }
    }
}

impl From<SpineError> for EventError {
    fn from(error: SpineError) -> Self {
        Self::Spine(error)
    }
}

#[cfg(test)]
pub(crate) mod golden;
#[cfg(test)]
pub(crate) mod tests;
