//! The session family: a session started, was launched, ended, was compacted, was resumed, what a
//! source reports of its start, and how it stood at one moment as its harness reported it.
//!
//! The envelope's session is the session the event is about, and the envelope's agent is the agent
//! it belongs to. The time is the envelope's time.
//!
//! The start of a session says only what every source of it reports alike: the harness, the
//! workspace and the harness's own id of the session, with the node in the envelope. What only
//! some sources saw, the model, the effort, the account and the harness's lineage of the session,
//! is each source's report, `session.reported`. What only Hive knows, because Hive did it, is
//! `session.launched`: that Hive launched the session, who asked, and for a later generation the
//! cause of the rotation, how the state was carried and the session it continues. The number of a
//! generation is in no event: the projection of the tree numbers the sessions of an agent from the
//! sessions they continue and from the lineage that sources report.
//!
//! A rotation is said where it happens: the old session ends as `rotated`, and the new generation's
//! `session.launched` carries the cause, how the state was carried and the session it continues. A
//! session that comes back does so in one of two ways: a resume in place is `session.resumed`, as
//! where the context is small or the cache warm, and a fresh context is a new generation, as with
//! the cause `cache` and a pack (`docs/concepts/rotation.md`). A harness that continues a
//! conversation under a new id of its own gives a new session, linked to the one it continues by
//! the lineage of the sources that see both ids.
//!
//! A reading of the status of a session, `session.status_read`, is a sample and no occurrence: what
//! the harness itself showed of the session at one moment, as its status line does. It stands
//! beside the report on the start, which says what the session started with, and beside the
//! requests of a model, which say what each request used.

use core::fmt;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::{Depth, EventError, EventFields, EventId, Keying, Kind, Source, Version, Who};
use crate::account::{LimitReading, LimitWindow};
use crate::body::BodyRef;
use crate::cost::{CacheLifetime, Count, Money};
use crate::finding::ProposalId;
use crate::id::{ExternalId, ProfileKey, SessionId, WorkspaceId, sha256};
use crate::name::HarnessName;
use crate::placement::{AccountRef, DialSetting, Placement};
use crate::spine::{EndCause, RotationCause};
use crate::time::Timestamp;

/// `session.started`: a session of an agent began.
///
/// It says what every source of a start reports alike: the harness, the workspace, and the
/// harness's own id of the session where the harness gives one. The node is the envelope's. It
/// names no actor: who asked Hive to launch the session is in `session.launched`.
///
/// Where the harness gives its own id of the session, the start is written once that id is known.
/// The session's id is then derived from it ([`SessionId::derived`]), and the event's id from the
/// key, so that the start seen through a hook and through the launch stream is one event. A writer
/// refuses a start whose session is not the one derived from the harness's id, with or without the
/// node, which the adapter of the harness chooses. A session of a harness that gives no id keeps the
/// id that Hive made, and one source writes its start: a writer refuses a start without the
/// harness's id under a derived session, which would be a second start of a session that the
/// harness named. A reader keeps either, as the rules are a writer's.
///
/// A session starts once. A harness reports a start again for a session that it takes up again,
/// as Claude Code does for a resume and for a compaction, and the folder may have moved in
/// between. The workspace of a session is that of the first start of it that Hive takes, and no
/// writer writes a start of a session whose start Hive holds, so a later start is no difference.
/// Serialised as `{"harness":"claude-code","workspace":"<id>","harness_id":"..."}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Started {
    /// The harness the session runs in.
    pub harness: HarnessName,
    /// The workspace the session runs in, as the first start of it that Hive takes says it.
    pub workspace: WorkspaceId,
    /// The harness's own id of the session, where the harness gives one.
    pub harness_id: Option<ExternalId>,
}

impl Kind for Started {
    const NAME: &'static str = "session.started";
    const VERSION: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = (Depth::Session, Depth::Session);
    const WHO: Who = Who::Absent;
    const KEYING: Keying = Keying::Occurrence;

    fn key(&self) -> Option<&ExternalId> {
        self.harness_id.as_ref()
    }

    /// A session that the harness named has the id derived from the harness's name and id, and a
    /// session that it did not name has the id that Hive made.
    fn check_making(&self, event: &EventFields) -> Result<(), EventError> {
        let Some(harness_id) = &self.harness_id else {
            return match event.session {
                Some(session) if session.is_derived() => Err(EventError::SessionId),
                _ => Ok(()),
            };
        };
        let derived = |node| SessionId::derived(&self.harness, node, harness_id);
        match event.session {
            Some(session) if session == derived(None) || session == derived(Some(event.node)) => {
                Ok(())
            }
            _ => Err(EventError::SessionId),
        }
    }
}

/// `session.launched`: Hive launched a session, a kind that only Hive writes.
///
/// Hive writes it for every session that it launches, the first generation included, beside the
/// session's start. The actor is none, a person, an agent, a schedule or a rule: who asked for the
/// launch or for the rotation, as a coordinator may send `rotate`, and none where a step of a
/// workflow or the run itself launched the first generation. A later generation names the cause of
/// the rotation that started it, how the state was carried into it, a handoff or a pack, with that
/// body, and the session it continues: the three are there exactly when the generation is not the
/// first, and then the actor is there. A session continues another, never itself. The end `rotated`
/// of the session before names the same actor, since one command writes both.
///
/// What the router chose is `placement.decided`'s, at the same session, and is not repeated here.
/// That the first generation did not keep the account of a generation before it, and that a
/// generation after one that crashed, was killed or was lost names the cause `loss`, are rules
/// between records, which the projection reports and this event does not check. The kind has no
/// key and a made id. Serialised as
/// `{"rotation":"context","carry":{"how":"handoff","body":"sha256:..."},"continues":"<id>"}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Launched {
    /// What made the rotation that started this session necessary, or `None` for a first
    /// generation.
    pub rotation: Option<RotationCause>,
    /// How the state of the generation before was carried into this one, or `None` for a first
    /// generation.
    pub carry: Option<Carry>,
    /// The session of the same agent that this one continues, or `None` for a first generation.
    pub continues: Option<SessionId>,
}

impl Kind for Launched {
    const NAME: &'static str = "session.launched";
    const VERSION: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = (Depth::Session, Depth::Session);
    const WHO: Who = Who::Either;
    const KEYING: Keying = Keying::Unkeyed;

    /// The cause, the carry and the session continued come together, a session continues another,
    /// and a rotation names who asked for it.
    fn check(&self, event: &EventFields) -> Result<(), EventError> {
        let later = [
            self.rotation.is_some(),
            self.carry.is_some(),
            self.continues.is_some(),
        ];
        if later.iter().any(|&one| one != later[0]) {
            return Err(EventError::Launch);
        }
        if self.continues.is_some() && self.continues == event.session {
            return Err(EventError::Launch);
        }
        if later[0] && event.actor.is_none() {
            return Err(EventError::NoActor);
        }
        Ok(())
    }
}

/// How the state of one generation was carried into the next, with that body.
///
/// The events stand. The front matter of a handoff (`docs/concepts/rotation.md`, one handoff
/// format), which names the agent, the run, the generation, where it ran and the cause, is a copy
/// that Hive writes from them, and is never read back. Serialised as
/// `{"how":"handoff","body":"sha256:..."}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Carry {
    /// A handoff or a pack.
    pub how: CarryHow,
    /// The handoff or the pack, as a body.
    pub body: BodyRef,
}

/// The two ways to carry state into a new generation. Serialised as `"handoff"` or `"pack"`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum CarryHow {
    /// A document the agent wrote itself.
    Handoff,
    /// A digest built from the transcript, with no model call, as after a loss.
    Pack,
}

/// `session.reported`: what a source saw of a session's start that the start does not say, a
/// source's report.
///
/// It names the event that it adds to by that event's id, and the kind of that event, a start,
/// under which its facts sit. Every fact is optional, and an absent fact means that this source
/// does not say. A report whose kind differs from the kind of its event is a difference that a
/// projection counts; no rule between two events is checked here. A projection that needs one
/// value of a fact that several sources report picks it by a precedence that the projection states.
/// Serialised as
/// `{"about":"<id>","on":{"kind":"started","model":"claude-opus-4-5","effort":"high","account":null,"derived_from":[]}}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Reported {
    /// The id of the event that this report adds to.
    pub about: EventId,
    /// The kind of that event, with the facts that the source adds to it.
    pub on: ReportOn,
}

/// The kind of the event of the session family that a report is about, by the second word of its
/// name, with the facts that fit it. A session's start is the one kind reported on. Serialised as
/// `{"kind":"started","model":null,"effort":null,"account":null,"derived_from":null}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
#[schemars(rename = "SessionReportOn")]
pub enum ReportOn {
    /// A `session.started`.
    Started {
        /// The model that the source saw the session start with.
        model: Option<DialSetting>,
        /// The effort that the source saw the session start with.
        effort: Option<DialSetting>,
        /// The account that the source saw the session run on.
        account: Option<AccountRef>,
        /// The earlier conversations of the harness that this session came from, by the harness's
        /// own ids, nearest first (`docs/concepts/session.md`). `None` where the source does not
        /// say, and an empty list where the harness started the session afresh. They are the
        /// harness's lineage as reported: the projection of the tree reads them to link sessions
        /// and to number generations.
        derived_from: Option<Vec<Derivation>>,
    },
}

impl Kind for Reported {
    const NAME: &'static str = "session.reported";
    const VERSION: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = (Depth::Session, Depth::Session);
    const WHO: Who = Who::Absent;
    const KEYING: Keying = Keying::Report;

    /// The lineage names no earlier session twice.
    fn check(&self, _event: &EventFields) -> Result<(), EventError> {
        let ReportOn::Started {
            derived_from: Some(derived_from),
            ..
        } = &self.on
        else {
            return Ok(());
        };
        let mut earlier: Vec<&ExternalId> = derived_from.iter().map(|d| &d.session).collect();
        earlier.sort();
        if earlier.windows(2).any(|pair| pair[0] == pair[1]) {
            return Err(EventError::Duplicate);
        }
        Ok(())
    }

    fn about(&self) -> Option<EventId> {
        Some(self.about)
    }
}

/// An earlier session of the harness that a session was derived from, and how.
///
/// Serialised as `{"how":"resumed","session":"<the harness's id>"}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Derivation {
    /// How the session was derived from the earlier one.
    pub how: DerivedHow,
    /// The harness's own id of the earlier session. It may be a session that Hive never saw, such
    /// as one that ran before Hive was installed.
    pub session: ExternalId,
}

/// How a session of the harness was derived from an earlier one.
///
/// Serialised as `"resumed"` or `"forked"`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum DerivedHow {
    /// The harness continued the earlier conversation under a new id of its own. It is a new
    /// session, and this link is how the projection of the tree makes it the next generation of
    /// the earlier one. A resume under the same id is `session.resumed`, never a new session.
    Resumed,
    /// The harness forked the earlier session: both may go on.
    Forked,
}

/// `session.ended`: a session ended, and why.
///
/// The actor is none, a person, an agent, a schedule or a rule. Where its `cause` is `rotated` or
/// `stopped`, the actor is a person, an agent, a schedule or a rule: an end that Hive caused names
/// who caused it, and a budget that stopped it is named as a rule. A session that was rotated names
/// who asked for the rotation, the actor of the `session.launched` of the next generation, since
/// one command writes both. Where its `cause` is `closed`, `crashed`, `killed` or `lost`, the actor
/// is none. An end that Hive caused is written as what Hive meant, `rotated` or `stopped`, whatever
/// a watcher of the process saw. A terminal that the person closed ends the session as `closed`
/// where the harness shut down in order, and as `killed` where its process was killed. The end is
/// what the record says until a session of the agent goes on.
///
/// The kind is keyed by its occurrence, which is one end of the session. A session that had ended
/// may go on under the same id of the harness and end again, and each of its ends is an event of
/// its own. So an end that a harness reported at a prompt names the harness's own id of that
/// prompt (`harness_id`), which no other end of the session bears, and the id of the event is
/// derived from the session, the kind and that id, so that every source that names the end alike
/// writes one event, and a hook sent again writes nothing new. A source that cannot name the
/// prompt that another source of its harness names would write a second event of one end, so
/// such a source writes no end. Two ends that name one prompt are one event: the store holds the
/// first and keeps out the later one, or counts a difference.
///
/// An end that the harness reported at no prompt names no id of the harness and has a made id,
/// as of a session that took no input since it started or since it was taken up again, and of a
/// harness that gives its prompts no id. One source of the harness writes it, the one that the
/// declaration of its adapter names for this kind (`Writers::unidentified`). The harness's own id
/// of the session is no key of an end: every end of the session bears it, so the store would hold
/// the first end and keep out every later one, and a session that was taken up and closed again
/// would read as going on. [`Ended::reported`] gives the id of an end, the one way for every
/// adapter. Hive writes an end that it caused with no id of the harness and a made id.
///
/// The form of the data is the same for every end, and so is its version. What an end names as
/// its id is a rule for its writer alone: the id of an event is what its writer gave it, and a
/// reader derives none, so a reader takes an end that names an id as it takes one that names
/// none. Serialised as `{"cause":{"kind":"rotated"},"harness_id":null}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Ended {
    /// Why the session ended.
    pub cause: EndCause,
    /// The id of the harness that keys an end that the harness reported: its own id of the prompt
    /// at which the session ended, or `None` for an end that Hive caused, or that the harness
    /// reported at no prompt. It tells the end from the other ends of the session and joins
    /// nothing, since the session of an end is the envelope's.
    pub harness_id: Option<ExternalId>,
}

impl Ended {
    /// An end that a harness reported, keyed the one way for every adapter: by the harness's own
    /// id of the prompt at which the session ended, where the harness reports one, and by no id
    /// where it reports none, so that the end has a made id. The harness's own id of the session,
    /// `_session`, keys no end, since every end of the session bears it. An adapter makes the end
    /// with this and with nothing else, so that two adapters cannot key one end in two ways.
    pub fn reported(cause: EndCause, _session: &ExternalId, prompt: Option<&ExternalId>) -> Self {
        Self {
            cause,
            harness_id: prompt.cloned(),
        }
    }
}

impl Kind for Ended {
    const NAME: &'static str = "session.ended";
    const VERSION: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = (Depth::Session, Depth::Session);
    const WHO: Who = Who::Either;
    const KEYING: Keying = Keying::Occurrence;

    fn key(&self) -> Option<&ExternalId> {
        self.harness_id.as_ref()
    }

    fn check(&self, event: &EventFields) -> Result<(), EventError> {
        let caused = matches!(self.cause, EndCause::Rotated {} | EndCause::Stopped {});
        match (caused, &event.actor) {
            (true, None) => Err(EventError::NoActor),
            (false, Some(_)) => Err(EventError::Actor),
            _ => Ok(()),
        }
    }
}

/// `session.compacted`: the harness compacted the session's context.
///
/// The actor is none, a person, an agent, a schedule or a rule: who asked for the compaction, and
/// none where the harness began it by itself. What the compaction cost is the model request that
/// made it, an event of its own. The kind has no key: one source writes it for its occurrence, the
/// one that the adapter of the harness names. Serialised as
/// `{"context_before":171000,"context_after":21000}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Compacted {
    /// The tokens in the context before the compaction, as the harness reported them, from 0 to
    /// 2^53 - 1.
    pub context_before: Option<Count>,
    /// The tokens in the context after the compaction, as the harness reported them, from 0 to
    /// 2^53 - 1.
    pub context_after: Option<Count>,
}

impl Kind for Compacted {
    const NAME: &'static str = "session.compacted";
    const VERSION: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = (Depth::Session, Depth::Turn);
    const WHO: Who = Who::Either;
    const KEYING: Keying = Keying::Unkeyed;
}

/// `session.resumed`: a session that had ended goes on under the same id of the harness, with its
/// whole context.
///
/// What the harness reports under the id of a session belongs to that session, whenever it comes.
/// So a resume is never a new generation, for every generation of the agent and every kind of end,
/// a presumed loss included (`docs/concepts/rotation.md`, on coming back). The projection takes
/// the session's end back to `None` when it sees this event, and the end of its agent with it, and
/// the end of its run unless a template started the agent. A conversation that the harness continues under a new id of its own is a new session
/// (see [`DerivedHow::Resumed`]). A session that is packed and continued instead starts a new
/// generation with the cause `cache`, which is `session.launched`. That the agent then has two
/// live sessions, as when a node that was presumed lost comes back after a later generation
/// started, is a finding of the projection and never a reason to refuse this event.
///
/// Hive writes one too where it sees that a stop was not carried out. A stop is recorded with the end of
/// its session before it is done, so the harness of such a session never ended, and the end is taken back
/// until a later one stands. Nobody asked for that resume, so it names no actor.
///
/// The actor is none, a person, an agent, a schedule or a rule: who asked for the resume, where
/// someone did. The kind has no key: Hive writes a resume that it made, and one source writes any
/// other for its occurrence, the one that the adapter of the harness names. Serialised as
/// `{"rotation":"context","placement":null}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Resumed {
    /// The cause that led to the resume, where one did, as the chart of a rotation ends in a resume
    /// in place for a small context.
    pub rotation: Option<RotationCause>,
    /// The placement the session runs with from now on, where the resume changed it, as after a
    /// change of account.
    pub placement: Option<Placement>,
}

impl Kind for Resumed {
    const NAME: &'static str = "session.resumed";
    const VERSION: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = (Depth::Session, Depth::Session);
    const WHO: Who = Who::Either;
    const KEYING: Keying = Keying::Unkeyed;
}

/// The state of the prompt cache of a session, as a reading of its status says it
/// (`docs/concepts/cache.md`): warm, with when it expires and how long an entry lives, or cold.
///
/// The flag alone would hold only at the moment of the reading, so a warm cache says when it goes
/// cold, and a reader counts down from that. Serialised with its kind:
/// `{"kind":"warm","expires_at":"...","lifetime":3600000}` or `{"kind":"cold"}`. A kind without
/// fields is an empty struct variant, so that it refuses an unknown field as the other does.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum CacheReading {
    /// The cache holds the context of the session, and the next request in time reads it.
    Warm {
        /// When the cache goes cold where no request renews it before, or `None` where the harness
        /// does not say.
        expires_at: Option<Timestamp>,
        /// How long an entry of the cache lives after its last use, by which a write to it is
        /// priced, or `None` where the harness does not say.
        lifetime: Option<CacheLifetime>,
    },
    /// The cache holds nothing of the session that a request could read: the next request writes
    /// the whole context again.
    Cold {},
}

/// `session.status_read`: how a session stood at one moment, as its harness reported it.
///
/// A harness shows the person how a session stands, as on its status line, and a reading is what
/// a source took from that at one moment: the version of the harness, the model and the effort
/// that the session is set to, what the harness itself counts as the cost of the session, how
/// full its context is, the limits of the account that it runs on, the state of its prompt cache,
/// and the profile that it runs under. Every fact is the harness's own word at the envelope's
/// time. Every fact is optional and stands by itself: an absent fact means that this reading does
/// not say, and never that the fact is gone, so a reader that wants the latest word on a fact
/// takes it from the latest reading that states it.
///
/// A reading is neither of the two that stand beside it. The report on the start of a session,
/// `session.reported`, says what a source saw the session start with, once for each source. A
/// request of a model, `model_request.completed`, says which model answered and what it used. A
/// reading says how the dials and the meters of the session stood when it was taken, and a
/// session has as many readings as its harness drew.
///
/// A reading takes no end back. It says how the session stood, and nothing that the session did,
/// and a harness may report it a moment after the session ended. So a reading after an end does
/// not say that the session went on: a session that goes on after its end says so through
/// `session.resumed`.
///
/// A reading is an observation and names no actor. The kind has no key: a reading is a sample, not
/// an occurrence that two sources share, so one source writes it, the one that the declaration of
/// its adapter names, each reading with a made id. A harness draws its status again and again, and
/// that source may leave out a reading that says what the one before it said. So the time between
/// two readings says nothing, and a reading that was lost is stood in for by the next.
/// Serialised as
/// `{"harness_version":"2.1.332","model":"claude-opus-4-5","effort":"medium","harness_cost":416248,"context":51383,"context_window":1000000,"limits":[{"window":{"kind":"weekly"},"used":300000,"resets_at":"..."}],"cache":{"kind":"warm","expires_at":"...","lifetime":3600000},"profile":"44729f2ac1c0c193"}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct StatusRead {
    /// The version of the harness that ran the session at the reading, as the harness reports it,
    /// such as `2.1.332`. A session that is resumed may go on under a later version than it
    /// started under. `None` where the reading does not say.
    pub harness_version: Option<ExternalId>,
    /// The model that the session was set to at the reading: the dial as it stood, which the
    /// person may have turned since the start. `None` where the reading does not say.
    pub model: Option<DialSetting>,
    /// The effort that the session was set to at the reading. `None` where the reading does not
    /// say, as for a model that has no such dial.
    pub effort: Option<DialSetting>,
    /// The harness's own figure for the cost of the session so far, by its own prices and its own
    /// count of what belongs to the session: a claim of the harness, and never what Hive works
    /// out, which is priced from the requests and stands in no event. It is a running total. A
    /// reader takes the latest reading, and adds neither two readings nor this figure to the
    /// `harness_cost` of the requests of the session, which it holds already. A figure below the
    /// one before it is the harness counting anew, as one may where it takes a session up again.
    /// `None` where the reading does not say.
    pub harness_cost: Option<Money>,
    /// The tokens in the context of the session at the reading, as the harness reported them, from
    /// 0 to 2^53 - 1. `None` where the reading does not say, as before the first answer of a
    /// model.
    pub context: Option<Count>,
    /// The size of the context window of the session in tokens, as the harness reported it, from
    /// 1 to 2^53 - 1. The share of the window that is used is `context` over this, which a reader
    /// works out. A percentage of the harness's own is not kept, since a harness may count it
    /// against another whole, such as the point at which it compacts. `None` where the reading
    /// does not say.
    pub context_window: Option<Count<1>>,
    /// The readings of the limits that the status named, each window once, in any order. A window
    /// that Hive knows by name, the five-hour or the weekly one, is written as that window, such as
    /// `{"kind":"weekly"}`, and never as one that the harness reported under that name, such as
    /// `{"kind":"reported","name":"weekly"}`, which would name it a second way. The readings are
    /// of the account that the session runs on, which a status does not name: a reader that knows
    /// that account, from a report on the start of the session or from the profile, takes each as
    /// a limit of it ([`LimitReading::of`]). A reading of a status has this one home, and no
    /// `account.limit_observed` is written from it. A window that is not named was not read, which
    /// says nothing of it. A harness learns the limits from the answers that this session got, so
    /// a reading may be as old as the last of them, and a session that waits may report an old
    /// share at a new time. Until its window resets a share only grows, so of two readings of one
    /// window and one reset time the larger share is the later state, whichever event is later.
    pub limits: Vec<LimitReading>,
    /// The state of the prompt cache of the session, as the harness reported it, or `None` where
    /// the reading does not say.
    pub cache: Option<CacheReading>,
    /// The profile that the session ran under, by its key: the configuration directory of the
    /// harness on the envelope's node, hashed and never stored. By it a reader finds the account
    /// that the limits of the reading are of, where no report on the session names that account.
    /// `None` where the source does not know it.
    pub profile: Option<ProfileKey>,
}

impl Kind for StatusRead {
    const NAME: &'static str = "session.status_read";
    const VERSION: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = (Depth::Session, Depth::Session);
    const WHO: Who = Who::Absent;
    const KEYING: Keying = Keying::Unkeyed;

    /// The reading names no window twice: no two windows of one name, and no window that Hive
    /// knows by name as one that the harness reported under that name.
    fn check(&self, _event: &EventFields) -> Result<(), EventError> {
        let mut windows: Vec<&LimitWindow> = self.limits.iter().map(|read| &read.window).collect();
        windows.sort();
        let twice = windows.windows(2).any(|pair| pair[0] == pair[1]);
        if twice || windows.into_iter().any(StatusRead::names_a_known_window) {
            return Err(EventError::Duplicate);
        }
        Ok(())
    }
}

/// The names of the windows of a limit that Hive knows, each the kind of a [`LimitWindow`] of its
/// own.
const KNOWN_WINDOWS: [&str; 2] = ["five_hour", "weekly"];

impl StatusRead {
    /// Whether a window is one that the harness reported under the name of a window that Hive
    /// knows, which names that window a second way, and which no reading of a status holds.
    pub(crate) fn names_a_known_window(window: &LimitWindow) -> bool {
        matches!(window, LimitWindow::Reported { name } if KNOWN_WINDOWS.contains(&name.as_str()))
    }
}

/// `session.prompted`: Hive gave a live session a prompt, a kind that only Hive writes.
///
/// Hive writes it for every prompt that it sends into a session, the brief of a launch and each
/// follow-up, before it sends it. The actor is none, a person, an agent, a schedule or a rule:
/// who prompted, and none where a step of a workflow or the run itself gave the brief of a first
/// generation. The prompt names the id that Hive gave the harness for it, where the harness takes
/// one, by which a reader joins to it that it reached the session (`session.prompt_reached`), and
/// the turn that it starts where the harness names the turn by that id, and never by its place. The
/// text is a body, which passed the door of the sanitizer for what Hive sends into a harness, or
/// the person typed it. The kind has no key and a made id. Serialised as
/// `{"prompt":"prompt-01","body":"sha256:..."}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Prompted {
    /// The id that Hive gave the harness for the prompt, or `None` where the harness takes no id
    /// of a prompt.
    pub prompt: Option<ExternalId>,
    /// The prompt, as a body.
    pub body: BodyRef,
}

impl Kind for Prompted {
    const NAME: &'static str = "session.prompted";
    const VERSION: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = (Depth::Session, Depth::Session);
    const WHO: Who = Who::Either;
    const KEYING: Keying = Keying::Unkeyed;
}

impl Prompted {
    /// A prompt with its text, under the id that Hive gave the harness for it.
    pub fn new(prompt: Option<ExternalId>, body: BodyRef) -> Self {
        Self { prompt, body }
    }
}

/// `session.prompt_reached`: a prompt that Hive gave a live session reached it, as the harness
/// itself said.
///
/// A harness that takes an id with a prompt gives the prompt back under that id when the agent
/// takes it in, and this is that sign. It is written for a prompt that Hive gave the session, and
/// for no other. The time is that at which it came back, and not that at which it was sent: a prompt
/// that comes while a turn runs waits in the harness, the turn that runs takes it in, and no turn
/// begins with it. So the envelope names the session and no turn, and no actor, since who prompted
/// is on `session.prompted`, which a reader joins by the id in the same session. A prompt without
/// this event was handed over and no more, and nothing says that it was lost. Its id is derived
/// from the session and the id of the prompt, so a line that a source reads again gives the same
/// event. Serialised as `{"harness_id":"prompt-01"}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PromptReached {
    /// The id under which the harness gave the prompt back: the one that Hive gave it with the
    /// prompt.
    pub harness_id: ExternalId,
}

impl Kind for PromptReached {
    const NAME: &'static str = "session.prompt_reached";
    const VERSION: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = (Depth::Session, Depth::Session);
    const WHO: Who = Who::Absent;
    const KEYING: Keying = Keying::Occurrence;

    fn key(&self) -> Option<&ExternalId> {
        Some(&self.harness_id)
    }
}

/// `session.interrupted`: Hive interrupted the turn of a live session, a kind that only Hive
/// writes.
///
/// The actor is a person, an agent, a schedule or a rule: who asked for the interrupt. The
/// session goes on and waits for its next prompt, so an interrupt is no end. A stop interrupts the
/// turn as well, and is written as the end `stopped` and not as this kind. The kind has no key and
/// a made id. Serialised as `{}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Interrupted {}

impl Kind for Interrupted {
    const NAME: &'static str = "session.interrupted";
    const VERSION: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = (Depth::Session, Depth::Turn);
    const WHO: Who = Who::Needed;
    const KEYING: Keying = Keying::Unkeyed;
}

/// `session.given`: what a session was given at its start, a source's report on the start.
///
/// It names the start that it adds to by that event's id, and under the kind of that event says
/// what the harness offered the session as it started: its tools, its servers of the Model
/// Context Protocol, its skills and the mode of its permissions, each as the harness names it.
/// What the session used is in the calls of its tools and the loads of its skills, so a reader
/// compares the two. Every fact is optional, and an absent fact means that this source does not
/// say; a list names each thing once, in the order of the harness. Serialised as
/// `{"about":"<id>","on":{"kind":"started","tools":["Bash","Read"],"servers":["tracker"],"skills":["review"],"permission_mode":"default"}}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Given {
    /// The id of the start that this report adds to.
    pub about: EventId,
    /// The kind of that event, with what the session was given.
    pub on: GivenOn,
}

/// The kind of the event of the session family that a report of what a session was given is
/// about, by the second word of its name, with what the session was given. A session's start is
/// the one kind reported on. Serialised as
/// `{"kind":"started","tools":null,"servers":null,"skills":null,"permission_mode":null}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
#[schemars(rename = "SessionGivenOn")]
pub enum GivenOn {
    /// A `session.started`.
    Started {
        /// The tools that the session was given, as the harness names them, such as `Bash` or
        /// the name of a tool of a server.
        #[schemars(extend("uniqueItems" = true))]
        tools: Option<Vec<ExternalId>>,
        /// The servers of the Model Context Protocol that the session was given, by the names
        /// under which the harness knows them.
        #[schemars(extend("uniqueItems" = true))]
        servers: Option<Vec<ExternalId>>,
        /// The skills offered to the session, by the names under which the harness knows them.
        #[schemars(extend("uniqueItems" = true))]
        skills: Option<Vec<ExternalId>>,
        /// The mode of the session's permissions at its start, as the harness names it.
        permission_mode: Option<ExternalId>,
    },
}

impl Kind for Given {
    const NAME: &'static str = "session.given";
    const VERSION: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = (Depth::Session, Depth::Session);
    const WHO: Who = Who::Absent;
    const KEYING: Keying = Keying::Report;

    /// Each list names each thing once.
    fn check(&self, _event: &EventFields) -> Result<(), EventError> {
        let GivenOn::Started {
            tools,
            servers,
            skills,
            ..
        } = &self.on;
        let once = |list: &Option<Vec<ExternalId>>| {
            let mut sorted: Vec<&ExternalId> = list.iter().flatten().collect();
            sorted.sort();
            sorted.windows(2).all(|pair| pair[0] != pair[1])
        };
        if [tools, servers, skills].into_iter().all(once) {
            Ok(())
        } else {
            Err(EventError::Duplicate)
        }
    }

    fn about(&self) -> Option<EventId> {
        Some(self.about)
    }
}

/// `session.instructed`: which of the changes that a person accepted in their instruction files the
/// checkout of a session held as the session started. It is a report on the start.
///
/// The daemon writes it, beside its other work, once it takes the start of a session, for the
/// proposals that a person accepted not long before, and writes none where there is no such proposal.
/// Only Hive writes the kind, from the source `hive`, which its check holds.
/// By it a reader tells the sessions that ran with the text before a change from those that ran with
/// the text after it. The time of the change does not tell them apart: another checkout, or a session
/// that was running, holds the old text long after.
///
/// It says what the checkout held and not what the session loaded: a file in a folder below, or a
/// rule for some paths, is loaded later or never. Hive looks at the `at` of the report, a little later than the
/// start and a minute later at most, and an edit in between is taken for what the session started with. It
/// names the file by the proposal alone, and holds no text of it and no path. A proposal changes one file,
/// so one entry says it all.
///
/// It names at least one proposal, each once, and [`Instructed::MOST`] at most: the writer names those
/// first that were accepted last, and leaves the older ones out. Of a proposal that it does not name
/// it says nothing, so the session is neither one with that change nor one without it. Serialised as
/// `{"about":"<id>","on":{"kind":"started","changes":[{"proposal":"<id>","held":{"kind":"text","hash":"sha256:...","stands":"after"}}]}}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Instructed {
    /// The id of the start that this report adds to.
    pub about: EventId,
    /// The kind of that event, with the changes.
    pub on: InstructedOn,
}

/// The kind of the event of the session family that a report of accepted changes is about, by the
/// second word of its name, with the changes. A session's start is the one kind reported on.
/// Serialised as `{"kind":"started","changes":[...]}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
#[schemars(rename = "SessionInstructedOn")]
pub enum InstructedOn {
    /// A `session.started`.
    Started {
        /// The accepted proposals, each named once, those that were accepted last first.
        #[schemars(length(min = 1, max = Instructed::MOST), extend("uniqueItems" = true))]
        changes: Vec<InstructedChange>,
    },
}

/// An accepted proposal and what a checkout held of the file that it changed. Serialised as its
/// fields.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct InstructedChange {
    /// The proposal, whose event names the project and the repository of the file, and whose diff names
    /// its path.
    pub proposal: ProposalId,
    /// What the checkout held at that path.
    pub held: InstructionHeld,
}

/// What a checkout held at the path of an instruction file. Serialised as
/// `{"kind":"text","hash":"sha256:...","stands":"after"}`, `{"kind":"absent","stands":"neither"}` or
/// `{"kind":"unread"}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum InstructionHeld {
    /// A text.
    Text {
        /// The hash that names its version.
        hash: TextHash,
        /// Whether it is the text before the change or after it.
        stands: ChangeStands,
    },
    /// No file. It is a version like any other, since a change can take a file away or make one.
    Absent {
        /// Where no file is there, that is `before` for a change that makes the file, `after` for one that
        /// takes it away, and `neither` for one that changes its lines.
        stands: ChangeStands,
    },
    /// Nobody can say, since the file could not be read. It is no version.
    Unread {},
}

/// Whether a file stands as before a change or as after it.
///
/// Of a text it is judged by the lines of the change alone, so an edit elsewhere in the file does not
/// matter. Each hunk of the diff has two sides: the old one is its lines that stay and those that go,
/// the new one its lines that stay and those that come. A side is found where its lines stand in the
/// text one behind the other, wherever that is, whatever ends each line. Where a change adds or takes
/// lines at an end of the file, the shorter side is a part of the longer one, and is not counted where
/// it is found within that. Where neither side of a hunk is found, both are looked for again with one
/// line less of those that stay at either end, and so on while each side has a line left that is not
/// empty. So where a change only takes lines out, a line that stays beside them has to show that they
/// are gone, and where a line stands twice in the file, the lines around it tell which of the two is
/// meant.
///
/// The hash beside it stays true should a later build judge by a better rule. Serialised as
/// `"before"`, `"after"` or `"neither"`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ChangeStands {
    /// The old side of every hunk is found, and the new side of none.
    Before,
    /// The new side of every hunk is found, and the old side of none.
    After,
    /// Anything else, as where somebody rewrote the lines since, or undid a part of the change.
    Neither,
}

/// The hash of a text by which two versions of it are told apart: the SHA-256 of its bytes, with
/// each end of a line read as one line feed, since git writes one version with other ends of lines on
/// another system.
///
/// It names no body: Hive holds no text for it. Serialised as `sha256:` with 64 lowercase
/// hexadecimal digits.
#[derive(
    Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Serialize, Deserialize, JsonSchema,
)]
#[serde(try_from = "String", into = "String")]
#[schemars(schema_with = "text_hash_schema")]
pub struct TextHash(String);

impl TextHash {
    /// What stands before the digits.
    const SCHEME: &'static str = "sha256:";
    /// How many digits it has.
    const DIGITS: usize = 64;

    /// The hash of a text.
    pub fn of(text: &str) -> Self {
        let digest = sha256(text.replace("\r\n", "\n").as_bytes());
        let digits: String = digest.iter().map(|byte| format!("{byte:02x}")).collect();
        Self(format!("{}{digits}", Self::SCHEME))
    }

    /// The hash as text.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for TextHash {
    type Error = TextHashError;

    fn try_from(text: String) -> Result<Self, TextHashError> {
        let fits = text.strip_prefix(Self::SCHEME).is_some_and(|digits| {
            let is_one = |b: u8| b.is_ascii_digit() || (b'a'..=b'f').contains(&b);
            digits.len() == Self::DIGITS && digits.bytes().all(is_one)
        });
        if fits {
            Ok(Self(text))
        } else {
            Err(TextHashError)
        }
    }
}

impl From<TextHash> for String {
    fn from(hash: TextHash) -> Self {
        hash.0
    }
}

/// The schema of the hash of a text: `sha256:` and 64 lowercase hexadecimal digits.
fn text_hash_schema(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
    let long = TextHash::SCHEME.len() + TextHash::DIGITS;
    crate::schema::text("^sha256:[0-9a-f]{64}$", long, long)
}

/// A text that is no hash of a text.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct TextHashError;

impl fmt::Display for TextHashError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("the hash of a text is sha256: and 64 lowercase hexadecimal digits")
    }
}

impl core::error::Error for TextHashError {}

impl Instructed {
    /// The most proposals that one report names.
    pub const MOST: usize = 32;
}

impl Kind for Instructed {
    const NAME: &'static str = "session.instructed";
    const VERSION: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = (Depth::Session, Depth::Session);
    const WHO: Who = Who::Absent;
    const KEYING: Keying = Keying::Report;

    /// Only Hive looks at the checkout, so the source is `hive`. The report names at least one proposal, each
    /// once, and no more than fit.
    fn check(&self, event: &EventFields) -> Result<(), EventError> {
        let InstructedOn::Started { changes } = &self.on;
        let mut names: Vec<ProposalId> = changes.iter().map(|change| change.proposal).collect();
        names.sort_unstable();
        let is_twice = names.windows(2).any(|pair| pair[0] == pair[1]);
        let by_hive = event.source == Source::Hive;
        if by_hive && !names.is_empty() && names.len() <= Self::MOST && !is_twice {
            Ok(())
        } else {
            Err(EventError::Changes)
        }
    }

    fn about(&self) -> Option<EventId> {
        Some(self.about)
    }
}

/// `session.met`: Hive met a session first in an event that is not its start, a kind that only
/// Hive writes.
///
/// The ingest opens the run and the root agent of a session that a person started by hand at the
/// first event of it that Hive takes, whatever its source. Where that event comes from a source
/// that names no folder, as telemetry, and neither the log nor the batch holds a start of the
/// session, the ingest writes this kind right after the start of the run and of its root agent, at
/// the time of the event that opens them: the session is then a session of the log, under its root
/// agent, and its requests count in it. It says what such a source knows of every session: the
/// harness and the harness's own id of the session. The folder and the start are a start's to say
/// (`session.started`), and the first start of the session that Hive takes says them for it, so a
/// hook that comes later fills them in without a second session: the session's id is derived from
/// the harness and the harness's id in both ([`SessionId::derived`]). Until a start comes, a
/// reader shows the session in the workspace of no folder of its node ([`WorkspaceId::unplaced`])
/// and as started when Hive met it.
///
/// The kind has no key and a made id, comes from the source `hive` alone, and names no actor. A
/// writer refuses a session other than the one derived from the harness and the harness's id, with
/// the node of the event or without it, as for a start. Serialised as
/// `{"harness":"claude-code","harness_id":"..."}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Met {
    /// The harness the session runs in.
    pub harness: HarnessName,
    /// The harness's own id of the session.
    pub harness_id: ExternalId,
}

impl Kind for Met {
    const NAME: &'static str = "session.met";
    const VERSION: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = (Depth::Session, Depth::Session);
    const WHO: Who = Who::Absent;
    const KEYING: Keying = Keying::Unkeyed;

    /// The session is the one derived from the harness and the harness's id, with the node of the
    /// event or without it ([`EventError::SessionId`]).
    fn check_making(&self, event: &EventFields) -> Result<(), EventError> {
        let derived = |node| SessionId::derived(&self.harness, node, &self.harness_id);
        match event.session {
            Some(session) if session == derived(None) || session == derived(Some(event.node)) => {
                Ok(())
            }
            _ => Err(EventError::SessionId),
        }
    }
}

/// `session.handed_off`: a session wrote its handoff, and Hive kept the document as a body, a kind
/// that only Hive writes.
///
/// Hive asks the agent for the handoff in a prompt (`session.prompted`), and writes this kind once
/// the turn that answered has ended and the document is stored, after the sanitizer. A session can
/// hand off more than once, and the last one stands. **A handoff is current while no prompt of its
/// session comes after this event**: the session did nothing since, so the document says how it
/// stands. The turn that wrote the handoff ended before the event, and does not count against it.
///
/// The event says nothing of a rotation. A session can write a handoff and go on, as one that stood
/// idle, or end days later. Where a later generation starts from the document, its
/// `session.launched` names the same body in `carry`. A pack has no such event: it is built when it
/// is used.
///
/// The actor is none, a person, an agent, a schedule or a rule: who asked for the handoff. The kind
/// has no key and a made id. Serialised as `{"body":"sha256:...","complete":true}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct HandedOff {
    /// The handoff, as a body.
    pub body: BodyRef,
    /// Whether the agent wrote every section of it, and Hive filled none from the transcript.
    pub complete: bool,
}

impl Kind for HandedOff {
    const NAME: &'static str = "session.handed_off";
    const VERSION: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = (Depth::Session, Depth::Session);
    const WHO: Who = Who::Either;
    const KEYING: Keying = Keying::Unkeyed;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::event::tests::{EVENT, NODE, PERSON, SESSION, made, read, round_trip, text};
    use std::collections::BTreeMap;

    use crate::clock::{SeededEntropy, SimulatedClock, draw};
    use crate::event::{Data, Event, EventKey, KindName, ReportKey, Source};
    use crate::id::NodeId;
    use crate::strategy::{HARNESS_SOURCES, kinds_without_fields};

    const OBSERVED: &str = r#"{"kind":"observed","harness":"claude-code","node":"019af463-8f9b-7005-8203-040506070809","workspace":"019af463-8f9b-7006-8203-040506070809","model":null,"effort":null,"account":null}"#;
    const HANDOFF: &str = r#"{"how":"handoff","body":"sha256:9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08"}"#;
    const WORKSPACE: &str = "019af463-8f9b-7006-8203-040506070809";
    const CONTINUED: &str = "019af463-8f9b-7008-8203-040506070809";

    fn started(harness_id: &str) -> String {
        format!(
            r#"{{"harness":"claude-code","workspace":"{WORKSPACE}","harness_id":{harness_id}}}"#
        )
    }

    fn launched(rotation: &str, carry: &str, continues: &str) -> String {
        format!(r#"{{"rotation":{rotation},"carry":{carry},"continues":{continues}}}"#)
    }

    fn reported(derived: &str) -> String {
        format!(
            r#"{{"about":"{EVENT}","on":{{"kind":"started","model":"claude-opus-4-5","effort":null,"account":null,"derived_from":{derived}}}}}"#
        )
    }

    /// The constructor of a prompt gives the record that its two fields give, byte for byte.
    #[test]
    fn a_prompt_is_made_of_its_id_and_its_text() {
        let body = "sha256:9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08";
        let prompt = ExternalId::from_reported("prompt-01").unwrap();
        for (prompt, id) in [(Some(prompt), r#""prompt-01""#), (None, "null")] {
            let made = Prompted::new(prompt, BodyRef::try_from(body.to_owned()).unwrap());
            let written = format!(r#"{{"prompt":{id},"body":"{body}"}}"#);
            assert_eq!(serde_json::to_string(&made).unwrap(), written);
        }
    }

    /// A prompt is written with its id or none, by whoever prompted or by nobody, and an interrupt
    /// with who asked for it, at the session or at its turn; one with nobody is refused.
    #[test]
    fn a_prompt_and_an_interrupt_are_written_with_who_gave_them() {
        let body = "sha256:9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08";
        for prompt in [r#""prompt-01""#, "null"] {
            for actor in ["null", PERSON] {
                round_trip(&text(
                    EVENT,
                    "session.prompted",
                    &format!(r#"{{"prompt":{prompt},"body":"{body}"}}"#),
                    actor,
                    Depth::Session,
                ));
            }
        }
        for depth in [Depth::Session, Depth::Turn] {
            round_trip(&text(EVENT, "session.interrupted", "{}", PERSON, depth));
        }
        let nobody = read(&text(
            EVENT,
            "session.interrupted",
            "{}",
            "null",
            Depth::Session,
        ));
        assert_eq!(nobody.unwrap_err(), EventError::NoActor);
    }

    /// The sign that a prompt reached its session has the id of the session and of the prompt, so
    /// that a line read again gives no second event, and names nobody and no turn.
    #[test]
    fn a_prompt_reaches_its_session_once() {
        let reached = |id: &str, actor: &str, depth| {
            let data = r#"{"harness_id":"prompt-01"}"#;
            read(&text(id, "session.prompt_reached", data, actor, depth))
        };
        let read_back = reached(EVENT, "null", Depth::Session).unwrap();
        let fields = read_back.into_fields();
        let key = fields.key().expect("a prompt that reached has a key");
        assert_eq!(Some(key.session), fields.session);
        let made = |id| {
            EventFields {
                id,
                ..fields.clone()
            }
            .check()
        };
        assert_eq!(made(EventId::derived(&key)), Ok(()));
        assert_eq!(made(fields.id), Err(EventError::Id));
        assert_eq!(
            reached(EVENT, PERSON, Depth::Session).unwrap_err(),
            EventError::Actor
        );
        assert_eq!(
            reached(EVENT, "null", Depth::Turn).unwrap_err(),
            EventError::TooDeep
        );
    }

    /// A handoff is written at its session, by whoever asked for it or by nobody, and says whether the
    /// agent wrote the whole of it. One without its body, or without that word, does not read.
    #[test]
    fn a_handoff_names_its_body_and_whether_it_is_whole() {
        let body = "sha256:9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08";
        for complete in ["true", "false"] {
            for actor in ["null", PERSON] {
                round_trip(&text(
                    EVENT,
                    "session.handed_off",
                    &format!(r#"{{"body":"{body}","complete":{complete}}}"#),
                    actor,
                    Depth::Session,
                ));
            }
        }
        for data in [
            format!(r#"{{"body":"{body}"}}"#),
            r#"{"complete":true}"#.to_owned(),
            format!(r#"{{"body":"{body}","complete":null}}"#),
        ] {
            let read = read(&text(
                EVENT,
                "session.handed_off",
                &data,
                "null",
                Depth::Session,
            ));
            assert!(read.is_err(), "{data}");
        }
    }

    /// What a session was given is a report on its start, by no actor, in which a list names each
    /// thing once and an absent list says nothing.
    #[test]
    fn what_a_session_was_given_names_each_thing_once() {
        let given = |tools: &str, actor| {
            read(&text(
                EVENT,
                "session.given",
                &format!(
                    r#"{{"about":"{EVENT}","on":{{"kind":"started","tools":{tools},"servers":["tracker"],"skills":null,"permission_mode":"default"}}}}"#
                ),
                actor,
                Depth::Session,
            ))
            .map(|_| ())
        };
        for tools in ["null", "[]", r#"["Read","Bash"]"#] {
            assert_eq!(given(tools, "null"), Ok(()), "{tools}");
        }
        round_trip(&text(
            EVENT,
            "session.given",
            &format!(
                r#"{{"about":"{EVENT}","on":{{"kind":"started","tools":["Read","Bash"],"servers":null,"skills":["review"],"permission_mode":null}}}}"#
            ),
            "null",
            Depth::Session,
        ));
        assert_eq!(
            given(r#"["Bash","Read","Bash"]"#, "null"),
            Err(EventError::Duplicate)
        );
        assert_eq!(given("null", PERSON), Err(EventError::Actor));
    }

    #[test]
    fn a_report_of_accepted_changes_names_each_proposal_once_and_at_least_one() {
        let said = |changes: &str| {
            text(
                EVENT,
                "session.instructed",
                &format!(
                    r#"{{"about":"{EVENT}","on":{{"kind":"started","changes":[{changes}]}}}}"#
                ),
                "null",
                Depth::Session,
            )
            .replace(r#""source":"hook""#, r#""source":"hive""#)
        };
        let hash = TextHash::of("- Run it.\n");
        let stands = |stands: &str| {
            format!(
                r#"{{"kind":"text","hash":"{}","stands":"{stands}"}}"#,
                hash.as_str()
            )
        };
        let change = |at: usize, held: &str| {
            let proposal = format!("019af463-8f9b-7{at:03}-8203-040506070809");
            format!(r#"{{"proposal":"{proposal}","held":{held}}}"#)
        };
        let held = [
            stands("before"),
            stands("after"),
            stands("neither"),
            r#"{"kind":"absent","stands":"after"}"#.to_owned(),
            r#"{"kind":"unread"}"#.to_owned(),
        ];
        let all: Vec<String> = (0..5).map(|at| change(at, &held[at])).collect();
        let full = said(&all.join(","));
        round_trip(&full);
        // Every other source, a named one and one that a later build may name.
        let sources = HARNESS_SOURCES.map(|source| source.as_str().to_owned());
        for source in sources.into_iter().chain(["api".to_owned()]) {
            let elsewhere = full.replace(r#""source":"hive""#, &format!(r#""source":"{source}""#));
            assert_eq!(
                read(&elsewhere).unwrap_err(),
                EventError::Changes,
                "{source}"
            );
        }
        let refused = |changes: &str| read(&said(changes)).map(|_| ()).unwrap_err();
        assert_eq!(refused(""), EventError::Changes);
        let twice = [
            change(0, &held[0]),
            change(1, &held[1]),
            change(0, &held[3]),
        ];
        assert_eq!(refused(&twice.join(",")), EventError::Changes);
        let many = |most: usize| -> String {
            let all: Vec<String> = (0..most).map(|at| change(at, &held[1])).collect();
            all.join(",")
        };
        round_trip(&said(&many(Instructed::MOST)));
        assert_eq!(refused(&many(Instructed::MOST + 1)), EventError::Changes);
        let unsaid = format!(r#"{{"kind":"text","hash":"{}"}}"#, hash.as_str());
        for unsaid in [
            &*unsaid,
            r#"{"kind":"absent"}"#,
            r#"{"kind":"unread","stands":"after"}"#,
        ] {
            let refused = refused(&change(0, unsaid));
            assert!(
                matches!(refused, EventError::Data { .. }),
                "{unsaid}: {refused:?}"
            );
        }
    }

    #[test]
    fn a_text_has_one_hash_whatever_ends_its_lines() {
        let hash = TextHash::of("- Run it.\n- Say it.\n");
        assert_eq!(hash, TextHash::of("- Run it.\r\n- Say it.\r\n"));
        assert_ne!(hash, TextHash::of("- Run it.\n- Say it."));
        // The known answer of FIPS 180-4 for `abc`.
        let known = "sha256:ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        assert_eq!(TextHash::of("abc").as_str(), known);
        assert_eq!(
            TextHash::try_from(known.to_owned()),
            Ok(TextHash::of("abc"))
        );
        for text in [
            &known[7..],
            &known[..70],
            &known.to_uppercase(),
            "",
            "sha256:",
        ] {
            assert_eq!(
                TextHash::try_from(text.to_owned()),
                Err(TextHashError),
                "{text}"
            );
        }
    }

    #[test]
    fn a_session_is_written_with_its_start_its_launch_and_what_sources_report() {
        round_trip(&text(
            EVENT,
            "session.started",
            &started("null"),
            "null",
            Depth::Session,
        ));
        let later = launched(r#""cache""#, HANDOFF, &format!(r#""{CONTINUED}""#));
        let coordinator = r#"{"kind":"agent","agent":"019af463-8f9b-7009-8203-040506070809"}"#;
        for actor in [PERSON, coordinator] {
            round_trip(&text(
                EVENT,
                "session.launched",
                &later,
                actor,
                Depth::Session,
            ));
        }
        let first = launched("null", "null", "null");
        for actor in ["null", PERSON] {
            round_trip(&text(
                EVENT,
                "session.launched",
                &first,
                actor,
                Depth::Session,
            ));
        }
        for derived in ["null", "[]", r#"[{"how":"resumed","session":"sess-1"}]"#] {
            round_trip(&text(
                EVENT,
                "session.reported",
                &reported(derived),
                "null",
                Depth::Session,
            ));
        }
        for (kind, data) in [
            (
                "session.ended",
                r#"{"cause":{"kind":"rotated"},"harness_id":null}"#,
            ),
            (
                "session.resumed",
                r#"{"rotation":"context","placement":null}"#,
            ),
            (
                "session.resumed",
                &format!(r#"{{"rotation":null,"placement":{OBSERVED}}}"#),
            ),
        ] {
            round_trip(&text(EVENT, kind, data, PERSON, Depth::Session));
        }
        let compacted = r#"{"context_before":171000,"context_after":null}"#;
        round_trip(&text(
            EVENT,
            "session.compacted",
            compacted,
            "null",
            Depth::Turn,
        ));
        round_trip(&text(
            EVENT,
            "session.compacted",
            compacted,
            PERSON,
            Depth::Session,
        ));
    }

    #[test]
    fn a_session_start_names_no_actor_and_a_report_lists_each_earlier_session_once() {
        let start = read(&text(
            EVENT,
            "session.started",
            &started("null"),
            PERSON,
            Depth::Session,
        ));
        assert_eq!(start.unwrap_err(), EventError::Actor);
        let twice = r#"[{"how":"resumed","session":"s"},{"how":"forked","session":"s"}]"#;
        let report = |derived: &str, actor| {
            read(&text(
                EVENT,
                "session.reported",
                &reported(derived),
                actor,
                Depth::Session,
            ))
            .map(|_| ())
        };
        assert_eq!(report(twice, "null"), Err(EventError::Duplicate));
        assert_eq!(report("[]", PERSON), Err(EventError::Actor));
        let generation = reported("[]").replace(
            r#""kind":"started","#,
            r#""kind":"started","generation":2,"#,
        );
        let on_an_end = reported("[]").replace(r#""kind":"started""#, r#""kind":"ended""#);
        for data in [generation, on_an_end] {
            assert!(matches!(
                read(&text(
                    EVENT,
                    "session.reported",
                    &data,
                    "null",
                    Depth::Session
                )),
                Err(EventError::Data { .. })
            ));
        }
    }

    #[test]
    fn a_later_generation_names_its_cause_its_carry_and_the_session_it_continues_together() {
        let launch = |data: &str, actor| {
            read(&text(
                EVENT,
                "session.launched",
                data,
                actor,
                Depth::Session,
            ))
            .map(|_| ())
        };
        let continued = format!(r#""{CONTINUED}""#);
        let pack = HANDOFF.replace("handoff", "pack");
        assert_eq!(
            launch(&launched(r#""cache""#, &pack, &continued), PERSON),
            Ok(())
        );
        assert_eq!(
            launch(&launched(r#""loss""#, HANDOFF, &continued), PERSON),
            Ok(())
        );
        for data in [
            launched(r#""cache""#, "null", &continued),
            launched("null", HANDOFF, &continued),
            launched(r#""cache""#, HANDOFF, "null"),
            launched("null", "null", &continued),
            launched("null", HANDOFF, "null"),
            launched(r#""cache""#, HANDOFF, &format!(r#""{SESSION}""#)),
        ] {
            assert_eq!(launch(&data, PERSON), Err(EventError::Launch), "{data}");
        }
        assert_eq!(
            launch(&launched(r#""cache""#, HANDOFF, &continued), "null"),
            Err(EventError::NoActor)
        );
        let no_body = r#"{"how":"pack","body":null}"#;
        assert!(matches!(
            launch(&launched(r#""cache""#, no_body, &continued), PERSON),
            Err(EventError::Data { .. })
        ));
    }

    /// The text of a start named by the harness, under the session given, with the id derived
    /// from its key.
    fn named_start(session: SessionId) -> String {
        let harness_id = ExternalId::try_from("sess-9f86d081".to_owned()).unwrap();
        let id = EventId::derived(&EventKey {
            session,
            kind: KindName::known("session.started"),
            harness_id,
        });
        text(
            &id.to_string(),
            "session.started",
            &started(r#""sess-9f86d081""#),
            "null",
            Depth::Session,
        )
        .replace(SESSION, &session.to_string())
    }

    /// A meeting of a session comes from Hive, with a made id, under the session derived from its
    /// harness and the harness's id, with the node or without it, and is read as it is written.
    #[test]
    fn hive_meets_a_session_under_the_id_derived_from_its_harness() {
        let harness = HarnessName::try_from("claude-code".to_owned()).unwrap();
        let harness_id = ExternalId::try_from("sess-9f86d081".to_owned()).unwrap();
        let node: NodeId = NODE.parse().unwrap();
        let data = r#"{"harness":"claude-code","harness_id":"sess-9f86d081"}"#;
        let met = |session: &str, source: &str| {
            text(EVENT, "session.met", data, "null", Depth::Session)
                .replace(SESSION, session)
                .replace(r#""source":"hook""#, &format!(r#""source":"{source}""#))
        };
        for session in [
            SessionId::derived(&harness, None, &harness_id),
            SessionId::derived(&harness, Some(node), &harness_id),
        ] {
            let event = round_trip(&met(&session.to_string(), "hive"));
            assert_eq!(
                event.data,
                Data::from(Met {
                    harness: harness.clone(),
                    harness_id: harness_id.clone(),
                })
            );
            assert!(
                made(&met(&session.to_string(), "hive")).is_ok(),
                "{session}"
            );
        }
        assert_eq!(
            made(&met(SESSION, "hive")).unwrap_err(),
            EventError::SessionId,
            "a session that the harness and its id do not derive"
        );
    }

    #[test]
    fn a_session_start_that_the_harness_named_has_the_ids_derived_from_it() {
        let data = started(r#""sess-9f86d081""#);
        let derived = "03fef864-0b70-88db-a27c-a26abdf7faf9";
        let key = EventKey {
            session: SESSION.parse().unwrap(),
            kind: KindName::known("session.started"),
            harness_id: ExternalId::try_from("sess-9f86d081".to_owned()).unwrap(),
        };
        assert_eq!(EventId::derived(&key).to_string(), derived);
        let event = text(derived, "session.started", &data, "null", Depth::Session);
        round_trip(&event);
        assert_eq!(made(&event).unwrap_err(), EventError::SessionId);
        let with_made_id = text(EVENT, "session.started", &data, "null", Depth::Session);
        assert!(read(&with_made_id).is_ok());
        assert_eq!(made(&with_made_id).unwrap_err(), EventError::Id);

        let harness = HarnessName::try_from("claude-code".to_owned()).unwrap();
        let harness_id = ExternalId::try_from("sess-9f86d081".to_owned()).unwrap();
        let node: NodeId = NODE.parse().unwrap();
        for session in [
            SessionId::derived(&harness, None, &harness_id),
            SessionId::derived(&harness, Some(node), &harness_id),
        ] {
            assert!(made(&named_start(session)).is_ok(), "{session}");
        }
        let other_node = SessionId::derived(&harness, Some(SESSION.parse().unwrap()), &harness_id);
        assert_eq!(
            made(&named_start(other_node)).unwrap_err(),
            EventError::SessionId
        );
        let unnamed = text(
            EVENT,
            "session.started",
            &started("null"),
            "null",
            Depth::Session,
        );
        assert!(made(&unnamed).is_ok());
        // A start that names no id of the harness, under a session derived from one: a second
        // start of a session that the harness named, under a made event id. A writer refuses it,
        // and a reader keeps it.
        for session in [
            SessionId::derived(&harness, None, &harness_id),
            SessionId::derived(&harness, Some(node), &harness_id),
            other_node,
        ] {
            let second = unnamed.replace(SESSION, &session.to_string());
            assert!(read(&second).is_ok(), "{session}");
            assert_eq!(
                made(&second).unwrap_err(),
                EventError::SessionId,
                "{session}"
            );
        }
    }

    #[test]
    fn a_report_on_a_session_start_has_the_id_derived_from_it() {
        let id = EventId::reported(&ReportKey {
            about: EVENT.parse().unwrap(),
            kind: KindName::known("session.reported"),
            source: Source::Hook,
        });
        let event = text(
            &id.to_string(),
            "session.reported",
            &reported("[]"),
            "null",
            Depth::Session,
        );
        assert!(made(&event).is_ok());
        let made_id = text(
            EVENT,
            "session.reported",
            &reported("[]"),
            "null",
            Depth::Session,
        );
        assert_eq!(made(&made_id).unwrap_err(), EventError::Id);
    }

    /// An end that a harness reported is keyed by the id of the harness that it names: its id is
    /// derived from the session, the kind and that id, so that the end sent twice is one event. An
    /// end that Hive caused names no id of the harness and has a made id.
    #[test]
    fn an_end_that_the_harness_reported_is_keyed_by_the_id_that_it_names() {
        let data = r#"{"cause":{"kind":"closed"},"harness_id":"prompt-01"}"#;
        let id = EventId::derived(&EventKey {
            session: SESSION.parse().unwrap(),
            kind: KindName::known("session.ended"),
            harness_id: ExternalId::try_from("prompt-01".to_owned()).unwrap(),
        });
        let event = text(
            &id.to_string(),
            "session.ended",
            data,
            "null",
            Depth::Session,
        );
        round_trip(&event);
        assert!(made(&event).is_ok());
        let made_id = text(EVENT, "session.ended", data, "null", Depth::Session);
        assert!(read(&made_id).is_ok());
        assert_eq!(made(&made_id).unwrap_err(), EventError::Id);
        let caused = r#"{"cause":{"kind":"stopped"},"harness_id":null}"#;
        let by_hive = text(EVENT, "session.ended", caused, PERSON, Depth::Session);
        round_trip(&by_hive);
        assert!(made(&by_hive).is_ok());
    }

    /// A session that ends, goes on and ends again has two ends: each names the prompt at which
    /// the session ended, so the two have two ids and the store keeps both, and the same end made
    /// twice is one event. An end at no prompt names no id of the harness, and never the id of
    /// its session.
    #[test]
    fn two_ends_of_one_session_at_two_prompts_are_two_events() {
        let external = |text: &str| ExternalId::from_reported(text).unwrap();
        let (session, first, second) = (
            external("sess-9f86d081"),
            external("prompt-01"),
            external("prompt-02"),
        );
        let id_of = |end: &Ended| {
            EventId::derived(&EventKey {
                session: SESSION.parse().unwrap(),
                kind: KindName::known("session.ended"),
                harness_id: end.harness_id.clone().expect("an end at a prompt names it"),
            })
        };
        let at =
            |prompt: Option<&ExternalId>| Ended::reported(EndCause::Closed {}, &session, prompt);
        let (one, two) = (at(Some(&first)), at(Some(&second)));
        assert_eq!(one.harness_id.as_ref(), Some(&first));
        assert_eq!(two.harness_id.as_ref(), Some(&second));
        assert_eq!(at(None).harness_id, None, "an end at no prompt");
        let ids = [id_of(&one), id_of(&two)];
        assert_ne!(ids[0], ids[1]);
        assert_eq!(id_of(&at(Some(&first))), ids[0], "one end made twice");
        // Each is made and read as an end of the one version of the kind.
        for (end, id) in [one, two].iter().zip(ids) {
            let data = serde_json::to_string(end).unwrap();
            let event = text(
                &id.to_string(),
                "session.ended",
                &data,
                "null",
                Depth::Session,
            );
            assert!(made(&event).is_ok(), "{data}");
            let read_back = round_trip(&event);
            assert_eq!(read_back.id, id);
            assert_eq!(read_back.data, Data::SessionEnded(end.clone()));
        }
        assert_eq!(Ended::VERSION, Version::FIRST);
    }

    /// A session that is taken up and closed twice before any input ends twice at no prompt. Each
    /// end names no id of the harness and has a made id, so the two ends are two events under two
    /// ids, and a store, which holds one event for each id, holds both. Under the id derived from
    /// the harness's id of the session, which both ends bear, they would be one event and the
    /// store would keep the second out: an end that names no id is refused under that id.
    #[test]
    fn two_ends_of_one_session_before_any_input_are_two_events() {
        let session = ExternalId::from_reported("sess-9f86d081").unwrap();
        let clock = SimulatedClock::new("2026-12-06T15:25:00.000Z".parse().unwrap());
        let entropy = SeededEntropy::new(7);
        let mut held: BTreeMap<EventId, Event> = BTreeMap::new();
        for end in 0..2 {
            let ended = Ended::reported(EndCause::Closed {}, &session, None);
            assert_eq!(ended.harness_id, None, "end {end}");
            let data = serde_json::to_string(&ended).unwrap();
            assert_eq!(data, r#"{"cause":{"kind":"closed"},"harness_id":null}"#);
            let id = draw(&clock, &entropy).unwrap().id(EventId::new);
            let event = text(
                &id.to_string(),
                "session.ended",
                &data,
                "null",
                Depth::Session,
            );
            let made = made(&event).unwrap_or_else(|why| panic!("end {end}: {why:?}"));
            assert_eq!(made.data.key(), None, "end {end}");
            assert!(
                held.insert(made.id, made).is_none(),
                "end {end}: its id is held"
            );
        }
        assert_eq!(held.len(), 2, "both ends are held");
        let by_session = EventId::derived(&EventKey {
            session: SESSION.parse().unwrap(),
            kind: KindName::known("session.ended"),
            harness_id: session.clone(),
        });
        let data = serde_json::to_string(&Ended::reported(EndCause::Closed {}, &session, None));
        let keyed = text(
            &by_session.to_string(),
            "session.ended",
            &data.unwrap(),
            "null",
            Depth::Session,
        );
        assert_eq!(made(&keyed).unwrap_err(), EventError::Id);
    }

    #[test]
    fn an_end_that_hive_caused_names_who_and_any_other_end_names_nobody() {
        let ended = |cause: &str, actor| {
            let data = format!(r#"{{"cause":{{"kind":"{cause}"}}}}"#);
            read(&text(EVENT, "session.ended", &data, actor, Depth::Session)).map(|_| ())
        };
        let budget = r#"{"kind":"rule","rule":"daily-budget","project":null}"#;
        for cause in ["rotated", "stopped"] {
            assert_eq!(ended(cause, PERSON), Ok(()), "{cause}");
            assert_eq!(ended(cause, budget), Ok(()), "{cause}");
            assert_eq!(ended(cause, "null"), Err(EventError::NoActor), "{cause}");
        }
        for cause in ["closed", "crashed", "killed", "lost"] {
            assert_eq!(ended(cause, "null"), Ok(()), "{cause}");
            assert_eq!(ended(cause, PERSON), Err(EventError::Actor), "{cause}");
        }
    }

    /// The data of a reading of a status with these limits, as text.
    fn reading(limits: &str) -> String {
        format!(
            r#"{{"harness_version":"2.1.332","model":"claude-opus-4-5","effort":"medium","harness_cost":416248,"context":51383,"context_window":1000000,"limits":{limits},"cache":{{"kind":"warm","expires_at":"2030-01-08T03:00:01.000Z","lifetime":3600000}},"profile":"44729f2ac1c0c193"}}"#
        )
    }

    const WEEKLY: &str =
        r#"{"window":{"kind":"weekly"},"used":300000,"resets_at":"2030-01-11T09:27:35.000Z"}"#;
    const FIVE_HOUR: &str = r#"{"window":{"kind":"five_hour"},"used":1000000,"resets_at":null}"#;

    /// A reading sits in its session and no deeper, names no actor and has a made id: it is a
    /// sample of its source, and no key makes two readings one.
    #[test]
    fn a_reading_of_a_status_is_a_sample_of_its_session_that_nobody_caused() {
        let data = reading(&format!("[{FIVE_HOUR},{WEEKLY}]"));
        let event = text(EVENT, "session.status_read", &data, "null", Depth::Session);
        let read_back = round_trip(&event);
        assert!(made(&event).is_ok());
        let Data::SessionStatusRead(status) = &read_back.data else {
            panic!("a reading of a status: {read_back:?}");
        };
        assert_eq!(status.harness_version.as_ref().unwrap().as_str(), "2.1.332");
        assert_eq!(
            status.harness_cost,
            Some(Money::from_dollars("0.4162476000000001").unwrap())
        );
        assert_eq!(status.context.map(Count::get), Some(51_383));
        assert_eq!(status.context_window.map(Count::get), Some(1_000_000));
        assert_eq!(status.limits.len(), 2);
        assert_eq!(
            status.profile.as_ref().unwrap().as_str(),
            "44729f2ac1c0c193"
        );
        assert_eq!(read_back.data.key(), None);
        let in_turn = text(EVENT, "session.status_read", &data, "null", Depth::Turn);
        assert_eq!(read(&in_turn).unwrap_err(), EventError::TooDeep);
        let in_agent = text(EVENT, "session.status_read", &data, "null", Depth::Agent);
        assert_eq!(read(&in_agent).unwrap_err(), EventError::TooShallow);
        let by_person = text(EVENT, "session.status_read", &data, PERSON, Depth::Session);
        assert_eq!(read(&by_person).unwrap_err(), EventError::Actor);
        let derived = EventId::derived(&EventKey {
            session: SESSION.parse().unwrap(),
            kind: KindName::known("session.status_read"),
            harness_id: ExternalId::try_from("sess-9f86d081".to_owned()).unwrap(),
        });
        let keyed = text(
            &derived.to_string(),
            "session.status_read",
            &data,
            "null",
            Depth::Session,
        );
        assert_eq!(made(&keyed).unwrap_err(), EventError::Id);
    }

    /// Every fact of a reading is optional and stands by itself: a reading that states nothing
    /// but that the status was drawn is read, and so is one that states a single fact. The list of
    /// the limits is always written, and an empty one says that the reading named no window.
    #[test]
    fn every_fact_of_a_reading_stands_by_itself() {
        let empty = r#"{"harness_version":null,"model":null,"effort":null,"harness_cost":null,"context":null,"context_window":null,"limits":[],"cache":null,"profile":null}"#;
        let event = text(EVENT, "session.status_read", empty, "null", Depth::Session);
        let read_back = round_trip(&event);
        let Data::SessionStatusRead(nothing) = &read_back.data else {
            panic!("a reading of a status: {read_back:?}");
        };
        let facts = [
            ("harness_version", r#""2.1.332""#),
            ("model", r#""claude-opus-4-5""#),
            ("effort", r#""medium""#),
            ("harness_cost", "0"),
            ("context", "0"),
            ("context_window", "1"),
            ("cache", r#"{"kind":"cold"}"#),
            (
                "cache",
                r#"{"kind":"warm","expires_at":null,"lifetime":null}"#,
            ),
            ("profile", r#""44729f2ac1c0c193""#),
        ];
        for (fact, value) in facts {
            let one = empty.replace(
                &format!(r#""{fact}":null"#),
                &format!(r#""{fact}":{value}"#),
            );
            assert_ne!(one, empty, "{fact}");
            let event = text(EVENT, "session.status_read", &one, "null", Depth::Session);
            let read_back = round_trip(&event);
            assert_ne!(
                read_back.data,
                Data::SessionStatusRead(nothing.clone()),
                "{fact}"
            );
        }
        let refused = [
            ("context_window", "0"),
            ("harness_cost", "-1"),
            ("harness_cost", "0.5"),
            ("harness_version", r#""2.1 beta""#),
            ("profile", r#""/home/dev/.claude""#),
            ("cache", r#"{"kind":"lukewarm"}"#),
            ("cache", r#"{"kind":"cold","expires_at":null}"#),
            ("cache", r#"{"kind":"warm","expires_at":null,"lifetime":0}"#),
            ("cache", "true"),
        ];
        for (fact, value) in refused {
            let one = empty.replace(
                &format!(r#""{fact}":null"#),
                &format!(r#""{fact}":{value}"#),
            );
            let event = text(EVENT, "session.status_read", &one, "null", Depth::Session);
            assert!(
                matches!(
                    read(&event),
                    Err(EventError::Data {
                        kind: "session.status_read",
                        ..
                    })
                ),
                "{fact} {value}"
            );
        }
        let without = empty.replace(r#""limits":[],"#, "");
        let event = text(
            EVENT,
            "session.status_read",
            &without,
            "null",
            Depth::Session,
        );
        assert!(matches!(read(&event), Err(EventError::Data { .. })));
    }

    /// Whether a reading of a status with these limits reads.
    fn status(limits: &str) -> Result<(), EventError> {
        let data = reading(limits);
        read(&text(
            EVENT,
            "session.status_read",
            &data,
            "null",
            Depth::Session,
        ))
        .map(|_| ())
    }

    /// Refusal: a reading that names one window twice. Two windows are read in either order, and
    /// a share past the whole is no share.
    #[test]
    fn a_reading_that_names_a_window_twice_is_refused() {
        let opus =
            r#"{"window":{"kind":"reported","name":"seven_day_opus"},"used":0,"resets_at":null}"#;
        let spend =
            r#"{"window":{"kind":"reported","name":"spend_limit"},"used":628000,"resets_at":null}"#;
        assert_eq!(status(&format!("[{WEEKLY},{FIVE_HOUR}]")), Ok(()));
        assert_eq!(
            status(&format!("[{FIVE_HOUR},{opus},{WEEKLY},{spend}]")),
            Ok(())
        );
        assert_eq!(status("[]"), Ok(()));
        for twice in [
            format!("[{WEEKLY},{WEEKLY}]"),
            format!(
                "[{WEEKLY},{FIVE_HOUR},{}]",
                WEEKLY.replace("300000", "310000")
            ),
            format!("[{opus},{spend},{opus}]"),
        ] {
            assert_eq!(status(&twice), Err(EventError::Duplicate), "{twice}");
        }
        let past = WEEKLY.replace("300000", "1000001");
        assert!(matches!(
            status(&format!("[{past}]")),
            Err(EventError::Data { .. })
        ));
        let with_account = WEEKLY.replacen('{', r#"{"account":null,"#, 1);
        assert!(matches!(
            status(&format!("[{with_account}]")),
            Err(EventError::Data { .. })
        ));
    }

    /// Refusal: a reading that names a window that Hive knows by name as one that the harness
    /// reported under that name, alone or beside that window, since it names the window a second
    /// way. The names are those of the windows of the core that read by their kind alone. A
    /// reported name that differs from them in any letter is a window of its own.
    #[test]
    fn a_reading_that_names_a_known_window_as_reported_is_refused() {
        assert_eq!(
            kinds_without_fields::<LimitWindow>(),
            KNOWN_WINDOWS.into(),
            "a window that Hive knows by name is refused as reported"
        );
        let window =
            |window: &str| format!(r#"{{"window":{window},"used":300000,"resets_at":null}}"#);
        for known in KNOWN_WINDOWS {
            let by_kind = window(&format!(r#"{{"kind":"{known}"}}"#));
            let as_reported = window(&format!(r#"{{"kind":"reported","name":"{known}"}}"#));
            assert_eq!(status(&format!("[{by_kind}]")), Ok(()), "{known}");
            for named in [
                format!("[{as_reported}]"),
                format!("[{by_kind},{as_reported}]"),
                format!("[{as_reported},{by_kind}]"),
            ] {
                assert_eq!(status(&named), Err(EventError::Duplicate), "{named}");
            }
        }
        for other in [
            "seven_day",
            "Weekly",
            "five-hour",
            "weekly_opus",
            "reported",
        ] {
            let reported = window(&format!(r#"{{"kind":"reported","name":"{other}"}}"#));
            assert_eq!(
                status(&format!("[{WEEKLY},{FIVE_HOUR},{reported}]")),
                Ok(()),
                "{other}"
            );
        }
    }
}
