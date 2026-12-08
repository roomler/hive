//! The session, its generation, and how a session starts and ends.

use core::fmt;
use core::num::NonZeroU32;
use std::collections::BTreeSet;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::{SpineError, checked};
use crate::id::{AgentId, ExternalId, SessionId};
use crate::placement::{HarnessSource, NodeSource, Placement, Reason, WorkspaceSource};
use crate::time::Timestamp;

/// The ordinal of a session within its agent: g1, then g2 after the first rotation.
///
/// A generation is never zero. It is an ordinal and not an id: the session has an id of its own.
/// Serialised as a whole number, `1` for g1.
#[derive(
    Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Serialize, Deserialize, JsonSchema,
)]
#[serde(try_from = "u32", into = "u32")]
#[schemars(schema_with = "generation_schema")]
pub struct Generation(NonZeroU32);

impl Generation {
    /// The generation of an agent's first session, g1.
    pub const FIRST: Self = Self(NonZeroU32::MIN);

    /// The generation with this ordinal, or `None` for zero.
    pub fn new(ordinal: u32) -> Option<Self> {
        NonZeroU32::new(ordinal).map(Self)
    }

    /// The ordinal: 1 for g1.
    pub const fn get(self) -> u32 {
        self.0.get()
    }

    /// The generation that a rotation starts next, or `None` past the last ordinal.
    pub fn next(self) -> Option<Self> {
        self.0.checked_add(1).map(Self)
    }

    /// Whether this generation is the one right after `before`.
    pub fn follows(self, before: Self) -> bool {
        before.next() == Some(self)
    }
}

impl fmt::Display for Generation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "g{}", self.0)
    }
}

impl TryFrom<u32> for Generation {
    type Error = SpineError;

    fn try_from(ordinal: u32) -> Result<Self, SpineError> {
        Self::new(ordinal).ok_or(SpineError::GenerationZero)
    }
}

impl From<Generation> for u32 {
    fn from(generation: Generation) -> Self {
        generation.get()
    }
}

/// The schema of a generation: a whole number from 1.
fn generation_schema(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
    crate::schema::whole(1, u32::MAX.into())
}

checked! {
    /// One conversation of one agent in one harness: one context window and one transcript.
    ///
    /// Hive adds to the harness's session which agent it belongs to, which generation of that
    /// agent it is, why it started where a rotation started it, and its placement. The run it
    /// serves is its agent's, kept once on the agent. An in-session worker has sessions of its own,
    /// hosted inside its parent's harness session.
    ///
    /// The first session names no rotation. A later one names the cause of the rotation that
    /// started it, and none where the harness continued the conversation under a new id of its
    /// own, which no rotation started. The first session cannot have kept the account of a
    /// generation before it. Serialised as its fields,
    /// `{"id":"<id>","agent":"<id>","generation":2,"rotation":"context","placement":{...},"harness_id":"...","started_at":"...","end":null}`,
    /// with `"rotation":null` for g1 and for a generation that no rotation started.
    Session(SessionFields) = "SessionFields"
}

/// The fields of a session, as they are written. [`Session::new`] checks them.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SessionFields {
    /// Hive's id of the session.
    pub id: SessionId,
    /// The agent the session belongs to.
    pub agent: AgentId,
    /// Which session of its agent this is: the order in which the sessions of the agent follow one
    /// another, each continuing the one before, as Hive launched them or as the harness reported
    /// them, and nothing more. A generation starts with a fresh context, from a handoff, from a
    /// pack or from nothing, or under a new id of the harness. A resume under the same id of the
    /// harness carries the whole context over and is never a generation.
    pub generation: Generation,
    /// What made the rotation that started this session necessary, or `None` where no rotation
    /// started it: g1, and a later generation that the harness began by continuing the
    /// conversation under a new id of its own. The session before records only that it ended, and
    /// how: a crash and the rotation that followed it are two facts on two sessions.
    pub rotation: Option<RotationCause>,
    /// Where the session runs, and why there. It is the placement that the router chose where it
    /// decided at the level `enforce`, and otherwise what the session's start and the reports of
    /// its sources observed. A `session.resumed` that names a placement replaces it. A decision at
    /// the level `shadow` or `advise` never enters the record: it is what the router would have
    /// chosen, or what it showed.
    pub placement: Placement,
    /// The harness's own id of the session, once the harness has reported it. What the harness
    /// reports under this id belongs to this session, whenever it comes. A conversation that the
    /// harness continues under a new id of its own is another session, the next generation of this
    /// one.
    pub harness_id: Option<ExternalId>,
    /// When the session started.
    pub started_at: Timestamp,
    /// How and when the session ended, or `None` while it goes on. A session that had ended and
    /// goes on is live again, and its end is taken back to `None`: it is the same session, resumed,
    /// and no new generation. That holds for every generation of the agent and for every kind of
    /// end, a presumed loss included.
    pub end: Option<SessionEnd>,
}

impl SessionFields {
    /// The session's own rules: g1 names no cause of a rotation, and kept neither the harness,
    /// the account, the node nor the workspace of a generation before it, because it has none. A
    /// later generation may name a cause or none.
    fn check(&self) -> Result<(), SpineError> {
        let first = self.generation == Generation::FIRST;
        if first && self.rotation.is_some() {
            return Err(SpineError::RotationCause);
        }
        let kept = self.placement.reason().is_some_and(Reason::keeps_any);
        if first && kept {
            return Err(SpineError::KeptOnFirst);
        }
        Ok(())
    }
}

impl Session {
    /// Whether the session's end comes before its start: a finding about the clocks, and no broken
    /// rule, because an end that Hive inferred, such as a lost process, comes from another clock.
    pub fn ends_before_start(&self) -> bool {
        self.end
            .as_ref()
            .is_some_and(|end| end.at < self.started_at)
    }
}

/// How a session ended: when, and why.
///
/// Serialised as `{"at":"...","cause":{"kind":"rotated"}}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SessionEnd {
    /// When the session ended.
    pub at: Timestamp,
    /// Why it ended.
    pub cause: EndCause,
}

/// Why a session ended.
///
/// Serialised with its kind: `{"kind":"rotated"}`, `{"kind":"stopped"}`, `{"kind":"closed"}`,
/// `{"kind":"crashed"}`, `{"kind":"killed"}` or `{"kind":"lost"}`. Each kind is an empty struct
/// variant, so that it refuses an unknown field, and a kind can gain a field in a later version.
///
/// A terminal that the person closes ends the session as `closed` where the harness shut down in
/// order, and as `killed` where its process was killed. An end that Hive caused is written as what
/// Hive meant, `rotated` or `stopped`, whatever a watcher of the process saw. Any end is taken
/// back when the session goes on.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum EndCause {
    /// Hive ended it to rotate. The next generation names the cause.
    Rotated {},
    /// A person, a rule or a budget stopped it.
    Stopped {},
    /// The session finished and was closed.
    Closed {},
    /// The harness crashed.
    Crashed {},
    /// The harness's process was killed.
    Killed {},
    /// The session was lost: its node no longer reports it, and nothing says how it ended.
    Lost {},
}

impl EndCause {
    /// Whether the session ended without being meant to end: it crashed, was killed or was lost.
    /// The generation that started after such an end names the rotation cause `loss`.
    pub fn is_loss(self) -> bool {
        matches!(self, Self::Crashed {} | Self::Killed {} | Self::Lost {})
    }
}

/// What ends a session before the work ends, so that the agent rotates. A later generation that a
/// rotation started names its cause, and one that the harness began by continuing the conversation
/// under a new id of its own names none.
///
/// Serialised as `"context"`, `"cache"`, `"account"`, `"tier"`, `"place"` or `"loss"`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum RotationCause {
    /// The context window is nearly full.
    Context,
    /// The prompt cache went cold, and the next request would rewrite a large context.
    Cache,
    /// The account's limit is reached or close.
    Account,
    /// The next part of the work calls for another model or effort.
    Tier,
    /// The work has to move to another node or workspace.
    Place,
    /// A crash, a killed process, a reboot or a node that went away ended the session before.
    Loss,
}

/// Checks the sessions of one agent: each belongs to the agent, no session appears twice, the
/// generations run 1, 2, 3 without a gap so that each follows the one before it, and at most one
/// session is live, whichever generation it is. A session of any generation can be resumed after
/// a later one started, so an earlier generation may be the live one.
///
/// A generation after one that crashed, was killed or was lost, and that names the cause of a
/// rotation, names `loss`. One that names none, as where the harness continued the conversation
/// under a new id of its own, is no finding: no rotation started it. That is held only where the
/// earlier end is not later than the start of the later generation: an end later than that belongs
/// to a resume after the later generation started, and says nothing about why that generation
/// started. A generation after one that rotated may name `loss` as well, as after a planned
/// reboot, and one after a session that was stopped or closed may name any cause. A generation
/// whose placement says it kept the harness, the node or the workspace runs on the one of the
/// generation before it. The sessions may come in any order.
pub fn check_generations(agent: AgentId, sessions: &[Session]) -> Result<(), SpineError> {
    if sessions.iter().any(|session| session.agent != agent) {
        return Err(SpineError::OtherAgent);
    }
    let mut ids = BTreeSet::new();
    if !sessions.iter().all(|session| ids.insert(session.id)) {
        return Err(SpineError::Duplicate);
    }
    if sessions
        .iter()
        .filter(|session| session.end.is_none())
        .count()
        > 1
    {
        return Err(SpineError::TwoLiveSessions);
    }
    let mut ordered: Vec<&Session> = sessions.iter().collect();
    ordered.sort_by_key(|session| session.generation);
    let mut before: Option<&Session> = None;
    for session in ordered {
        let follows = match before {
            None => session.generation == Generation::FIRST,
            Some(before) => session.generation.follows(before.generation),
        };
        if !follows {
            return Err(SpineError::GenerationGap);
        }
        let after_loss = before
            .and_then(|before| before.end.as_ref())
            .is_some_and(|end| end.cause.is_loss() && end.at <= session.started_at);
        let other_cause = session
            .rotation
            .is_some_and(|cause| cause != RotationCause::Loss);
        if after_loss && other_cause {
            return Err(SpineError::LossNotNamed);
        }
        if let Some(before) = before
            && moved_what_it_kept(session, before)
        {
            return Err(SpineError::KeptMoved);
        }
        before = Some(session);
    }
    Ok(())
}

/// Whether a session says that it kept the harness, the node or the workspace of the generation
/// before, and runs on another one. The account is checked against the list of accounts, by
/// `check_kept` of the account module, because one account may be named in two ways.
fn moved_what_it_kept(session: &Session, before: &Session) -> bool {
    let Some(reason) = session.placement.reason() else {
        return false;
    };
    let (now, then) = (&*session.placement, &*before.placement);
    (reason.harness == Some(HarnessSource::Kept {}) && now.harness() != then.harness())
        || (reason.node == Some(NodeSource::Kept {}) && now.node() != then.node())
        || (reason.workspace == Some(WorkspaceSource::Kept {})
            && now.workspace() != then.workspace())
}

/// The current session of an agent, among its sessions: the live one, and where none is live, the
/// one that ended last. Where two are live, or two ended at the same time, the higher generation,
/// so that the answer is always one. `None` where there are no sessions.
///
/// Two live sessions are a finding of [`check_generations`]. This function still answers, and it
/// is here so that two projections cannot answer differently.
pub fn current_session(sessions: &[Session]) -> Option<&Session> {
    sessions.iter().max_by_key(|session| {
        let ended_at = session.end.as_ref().map(|end| end.at);
        (ended_at.is_none(), ended_at, session.generation)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::strategy::{any_session_fields, config, kinds_without_fields};
    use proptest::prelude::*;

    const AGENT: &str = "019af463-8f9b-7002-8203-040506070809";
    const OTHER: &str = "019af463-8f9b-7003-8203-040506070809";
    const PLACEMENT: &str = r#"{"kind":"observed","harness":"claude-code","node":"019af463-8f9b-7005-8203-040506070809","workspace":"019af463-8f9b-7004-8203-040506070809","model":null,"effort":null,"account":null}"#;
    const ROTATED: &str = r#"{"at":"2026-12-06T16:00:00.000Z","cause":{"kind":"rotated"}}"#;

    fn json(generation: u32, end: &str) -> String {
        let rotation = if generation == 1 { "null" } else { r#""loss""# };
        session_json(generation, rotation, end)
    }

    fn session_json(generation: u32, rotation: &str, end: &str) -> String {
        format!(
            r#"{{"id":"019af463-8f9b-7{generation:03}-8203-040506070809","agent":"{AGENT}","generation":{generation},"rotation":{rotation},"placement":{PLACEMENT},"harness_id":"6ba7b810-9dad-11d1-80b4-00c04fd430c8","started_at":"2026-12-06T15:25:00.000Z","end":{end}}}"#
        )
    }

    fn session_of(generation: u32, ended: bool) -> Session {
        serde_json::from_str(&json(generation, if ended { ROTATED } else { "null" })).unwrap()
    }

    fn fields_of(generation: u32, ended: bool) -> SessionFields {
        session_of(generation, ended).into_fields()
    }

    #[test]
    fn a_session_is_written_with_its_generation_and_end() {
        let end = r#"{"at":"2026-12-06T16:00:00.000Z","cause":{"kind":"crashed"}}"#;
        for text in [
            json(1, "null"),
            json(3, end),
            session_json(2, "null", "null"),
        ] {
            let session: Session = serde_json::from_str(&text).unwrap();
            assert_eq!(serde_json::to_string(&session).unwrap(), text);
        }
        let first_with_cause = session_json(1, r#""cache""#, "null");
        assert!(serde_json::from_str::<Session>(&first_with_cause).is_err());
        let zero = serde_json::from_str::<Session>(&json(0, "null")).unwrap_err();
        assert!(
            zero.to_string().contains("a generation is 1 or more"),
            "{zero}"
        );
        let rotations = [
            RotationCause::Context,
            RotationCause::Cache,
            RotationCause::Account,
            RotationCause::Tier,
            RotationCause::Place,
            RotationCause::Loss,
        ];
        assert_eq!(
            serde_json::to_string(&rotations).unwrap(),
            r#"["context","cache","account","tier","place","loss"]"#
        );
        let run = json(1, "null").replace(
            r#""generation""#,
            &format!(r#""run":"{AGENT}","generation""#),
        );
        assert!(serde_json::from_str::<Session>(&run).is_err());
    }

    #[test]
    fn an_end_cause_refuses_an_unknown_field() {
        assert_eq!(
            kinds_without_fields::<EndCause>(),
            ["closed", "crashed", "killed", "lost", "rotated", "stopped"].into()
        );
        let with_cause = r#"{"kind":"rotated","rotation":"context"}"#;
        assert!(serde_json::from_str::<EndCause>(with_cause).is_err());
    }

    #[test]
    fn a_later_generation_names_the_cause_of_its_rotation_where_a_rotation_started_it() {
        let mut first = fields_of(1, false);
        first.rotation = Some(RotationCause::Loss);
        assert_eq!(Session::new(first), Err(SpineError::RotationCause));
        // A conversation that the harness continued under a new id of its own: no rotation
        // started it, and it names no cause.
        let mut continued = fields_of(2, false);
        continued.rotation = None;
        let continued = Session::new(continued).unwrap();
        let text = serde_json::to_string(&continued).unwrap();
        assert!(text.contains(r#""generation":2,"rotation":null"#), "{text}");
        assert_eq!(serde_json::from_str::<Session>(&text).unwrap(), continued);
    }

    #[test]
    fn a_generation_that_no_rotation_started_is_no_finding_after_a_loss() {
        let agent: AgentId = AGENT.parse().unwrap();
        let mut continued = fields_of(2, false);
        continued.rotation = None;
        let continued = Session::new(continued).unwrap();
        for cause in ["crashed", "killed", "lost", "rotated", "closed", "stopped"] {
            let line = [ended(1, cause, RotationCause::Loss), continued.clone()];
            assert_eq!(check_generations(agent, &line), Ok(()), "{cause}");
        }
    }

    /// A chosen placement on the node and in the workspace `at`, whose reason names the source
    /// `source` for the part `part`, and `parent` for the other parts.
    fn chosen_with(part: &str, source: &str, at: &str) -> String {
        let source_of = |name: &str| {
            let kind = if name == part { source } else { "parent" };
            format!(r#"{{"kind":"{kind}"}}"#)
        };
        format!(
            r#"{{"kind":"chosen","harness":"claude-code","node":"{at}","workspace":"{at}","tier":"deep","model":"claude-opus-4-5","effort":null,"account":null,"reason":{{"harness":{},"tier":{{"kind":"default"}},"downgraded_from":null,"account":{},"node":{},"workspace":{}}}}}"#,
            source_of("harness"),
            source_of("account"),
            source_of("node"),
            source_of("workspace"),
        )
    }

    const PARTS: [&str; 4] = ["harness", "account", "node", "workspace"];

    #[test]
    fn a_first_session_has_kept_nothing() {
        for part in PARTS {
            for (generation, source, read) in [
                (1, "kept", false),
                (1, "parent", true),
                (2, "kept", true),
                (2, "parent", true),
            ] {
                let chosen = chosen_with(part, source, OTHER);
                let text = json(generation, "null").replace(PLACEMENT, &chosen);
                let session = serde_json::from_str::<Session>(&text);
                assert_eq!(session.is_ok(), read, "g{generation} {part} {source}");
            }
            let mut first = fields_of(1, false);
            first.placement = serde_json::from_str(&chosen_with(part, "kept", OTHER)).unwrap();
            assert_eq!(
                Session::new(first),
                Err(SpineError::KeptOnFirst),
                "a first generation whose {part} was kept is made. The first generation has no generation before it to keep from: hold that in Session::new in src/spine/session.rs and refuse a breach with SpineError::KeptOnFirst"
            );
        }
    }

    #[test]
    fn a_kept_harness_node_or_workspace_is_the_one_of_the_generation_before() {
        let agent = AGENT.parse().unwrap();
        let first = ended(1, "rotated", RotationCause::Context);
        let at = |part: &str, place: &str, harness: &str| {
            let mut fields = fields_of(2, false);
            let chosen = chosen_with(part, "kept", place).replace("claude-code", harness);
            fields.placement = serde_json::from_str(&chosen).unwrap();
            fields.rotation = Some(RotationCause::Context);
            check_generations(agent, &[first.clone(), Session::new(fields).unwrap()])
        };
        // The first generation runs in claude-code, on the node and in the workspace of `json`.
        let node = "019af463-8f9b-7005-8203-040506070809";
        let workspace = "019af463-8f9b-7004-8203-040506070809";
        assert_eq!(first.placement.node(), node.parse().unwrap());
        assert_eq!(first.placement.workspace(), workspace.parse().unwrap());
        assert_eq!(at("harness", OTHER, "claude-code"), Ok(()));
        assert_eq!(at("harness", OTHER, "codex"), Err(SpineError::KeptMoved));
        for (part, same) in [("node", node), ("workspace", workspace)] {
            let place = |placed: &str| {
                let mut fields = fields_of(2, false);
                let chosen = chosen_with(part, "kept", OTHER).replace(
                    &format!(r#""{part}":"{OTHER}""#),
                    &format!(r#""{part}":"{placed}""#),
                );
                fields.placement = serde_json::from_str(&chosen).unwrap();
                fields.rotation = Some(RotationCause::Context);
                check_generations(agent, &[first.clone(), Session::new(fields).unwrap()])
            };
            assert_eq!(place(same), Ok(()), "{part}");
            assert_eq!(
                place(OTHER),
                Err(SpineError::KeptMoved),
                "a generation that kept its {part} names another {part} than the generation before. A kept part is the one before: hold that in check_generations in src/spine/session.rs and refuse a breach with SpineError::KeptMoved"
            );
        }
        // A part that the router chose otherwise may move, and the account is checked against the
        // list of accounts, by `check_kept`.
        for part in PARTS {
            assert_eq!(
                at(part, OTHER, "codex").map(|_| part),
                if part == "account" {
                    Ok(part)
                } else {
                    Err(SpineError::KeptMoved)
                },
                "a generation that kept its {part} on another node or harness is held as {part} says. Only the account goes with the agent; a kept node, workspace or harness is the one before: hold that in check_generations in src/spine/session.rs and refuse a breach with SpineError::KeptMoved"
            );
        }
    }

    /// A session of g1 or g2 that started at 11:00 or 12:00 and ended half an hour later, before
    /// 15:25, when the sessions of `json` start.
    fn ended(generation: u32, cause: &str, rotation: RotationCause) -> Session {
        let end = format!(
            r#"{{"at":"2026-12-06T1{generation}:30:00.000Z","cause":{{"kind":"{cause}"}}}}"#
        );
        let mut fields = session_of(generation, false).into_fields();
        fields.started_at = format!("2026-12-06T1{generation}:00:00.000Z")
            .parse()
            .unwrap();
        fields.end = Some(serde_json::from_str(&end).unwrap());
        if generation > 1 {
            fields.rotation = Some(rotation);
        }
        Session::new(fields).unwrap()
    }

    #[test]
    fn a_generation_after_a_loss_names_the_loss() {
        let agent: AgentId = AGENT.parse().unwrap();
        let next = |rotation| {
            let mut fields = fields_of(2, false);
            fields.rotation = Some(rotation);
            Session::new(fields).unwrap()
        };
        for cause in ["crashed", "killed", "lost"] {
            let g1 = ended(1, cause, RotationCause::Loss);
            let after = [g1.clone(), next(RotationCause::Loss)];
            assert_eq!(check_generations(agent, &after), Ok(()), "{cause}");
            for rotation in [
                RotationCause::Context,
                RotationCause::Cache,
                RotationCause::Tier,
            ] {
                let after = [g1.clone(), next(rotation)];
                let refused = Err(SpineError::LossNotNamed);
                assert_eq!(check_generations(agent, &after), refused, "{cause}");
            }
            let g2 = ended(2, cause, RotationCause::Context);
            let g3 = Session::new(SessionFields {
                rotation: Some(RotationCause::Context),
                ..fields_of(3, false)
            })
            .unwrap();
            let later = [ended(1, "rotated", RotationCause::Loss), g2, g3];
            let refused = Err(SpineError::LossNotNamed);
            assert_eq!(check_generations(agent, &later), refused, "g2 {cause}");
        }
        // A planned reboot ends a session to rotate, and the next names the loss.
        let rebooted = [
            ended(1, "rotated", RotationCause::Loss),
            next(RotationCause::Loss),
        ];
        assert_eq!(check_generations(agent, &rebooted), Ok(()));
    }

    #[test]
    fn a_session_closed_or_stopped_is_continued_by_a_new_generation() {
        let agent: AgentId = AGENT.parse().unwrap();
        for cause in ["closed", "stopped"] {
            for rotation in [
                RotationCause::Cache,
                RotationCause::Loss,
                RotationCause::Tier,
            ] {
                let mut fields = fields_of(2, false);
                fields.rotation = Some(rotation);
                let continued = [ended(1, cause, rotation), Session::new(fields).unwrap()];
                assert_eq!(check_generations(agent, &continued), Ok(()), "{cause}");
            }
        }
    }

    /// The session with its end set again, at a time of 2026-12-06 such as `13:00:00.000`, or
    /// taken back where `cause` is `None`, as when the session is resumed.
    fn end_again(session: &Session, cause: Option<&str>, at: &str) -> Session {
        let mut fields = session.clone().into_fields();
        fields.end = cause.map(|cause| {
            let end = format!(r#"{{"at":"2026-12-06T{at}Z","cause":{{"kind":"{cause}"}}}}"#);
            serde_json::from_str(&end).unwrap()
        });
        Session::new(fields).unwrap()
    }

    fn resumed(session: &Session) -> Session {
        end_again(session, None, "")
    }

    #[test]
    fn a_session_of_any_generation_is_resumed_and_one_at_a_time() {
        let agent: AgentId = AGENT.parse().unwrap();
        let g1 = ended(1, "rotated", RotationCause::Loss);
        let g2 = ended(2, "closed", RotationCause::Context);
        let g3 = session_of(3, false);
        // g1 resumed after g2 ended.
        assert_eq!(
            check_generations(agent, &[resumed(&g1), g2.clone()]),
            Ok(())
        );
        let line = [
            g1.clone(),
            resumed(&g2),
            end_again(&g3, Some("lost"), "16:00:00.000"),
        ];
        assert_eq!(check_generations(agent, &line), Ok(()));
        // g1 resumed while g2 is live, or while g3 is.
        let refused = Err(SpineError::TwoLiveSessions);
        assert_eq!(
            check_generations(agent, &[resumed(&g1), resumed(&g2)]),
            refused
        );
        assert_eq!(check_generations(agent, &[resumed(&g1), g2, g3]), refused);
    }

    #[test]
    fn an_end_after_the_next_generation_started_is_no_loss_of_it() {
        let agent: AgentId = AGENT.parse().unwrap();
        // g1 was closed at 11:30, and g2 started at 12:00 with the cause cache. Then g1 was
        // resumed, and crashed later.
        let g1 = ended(1, "closed", RotationCause::Loss);
        let g2 = ended(2, "closed", RotationCause::Cache);
        for (at, checked) in [
            ("13:00:00.000", Ok(())),
            ("12:00:00.001", Ok(())),
            ("12:00:00.000", Err(SpineError::LossNotNamed)),
            ("11:59:59.999", Err(SpineError::LossNotNamed)),
        ] {
            let crashed = end_again(&g1, Some("crashed"), at);
            assert_eq!(
                check_generations(agent, &[crashed, g2.clone()]),
                checked,
                "{at}"
            );
        }
    }

    #[test]
    fn the_current_session_is_the_live_one_or_the_one_that_ended_last() {
        let current = |sessions: &[Session]| current_session(sessions).map(|s| s.generation.get());
        let g1 = ended(1, "rotated", RotationCause::Loss);
        let g2 = ended(2, "closed", RotationCause::Context);
        let g3 = session_of(3, false);
        assert_eq!(current(&[]), None);
        // The live one, whichever generation it is.
        assert_eq!(current(&[g3.clone(), g1.clone(), g2.clone()]), Some(3));
        assert_eq!(current(&[g2.clone(), resumed(&g1)]), Some(1));
        // Where none is live, the one that ended last, whichever generation it is.
        assert_eq!(current(&[g2.clone(), g1.clone()]), Some(2));
        let g1_later = end_again(&g1, Some("crashed"), "13:00:00.000");
        assert_eq!(current(&[g1_later, g2.clone()]), Some(1));
        // Where two are live, or two ended at the same time, the higher generation.
        let g1_with_g2 = end_again(&g1, Some("closed"), "12:30:00.000");
        for (a, b) in [(resumed(&g1), resumed(&g2)), (g1_with_g2, g2)] {
            assert_eq!(current(&[a.clone(), b.clone()]), Some(2));
            assert_eq!(current(&[b, a]), Some(2));
        }
    }

    #[test]
    fn a_generation_follows_the_one_before_it() {
        let g1 = Generation::FIRST;
        let g2 = g1.next().unwrap();
        assert_eq!((g1.to_string(), g2.get()), ("g1".to_owned(), 2));
        assert!(g2.follows(g1));
        assert!(!g1.follows(g2));
        assert!(!g2.next().unwrap().follows(g1));
        assert_eq!(Generation::new(0), None);
        assert_eq!(Generation::try_from(0), Err(SpineError::GenerationZero));
        assert_eq!(Generation::new(u32::MAX).unwrap().next(), None);
    }

    #[test]
    fn the_sessions_of_an_agent_follow_each_other() {
        let agent: AgentId = AGENT.parse().unwrap();
        let line = [
            session_of(3, false),
            session_of(1, true),
            session_of(2, true),
        ];
        assert_eq!(check_generations(agent, &line), Ok(()));
        assert_eq!(check_generations(agent, &[]), Ok(()));
        for (sessions, error) in [
            (
                vec![session_of(1, true), session_of(3, false)],
                SpineError::GenerationGap,
            ),
            (vec![session_of(2, false)], SpineError::GenerationGap),
            (
                vec![session_of(1, false), session_of(2, false)],
                SpineError::TwoLiveSessions,
            ),
        ] {
            assert_eq!(check_generations(agent, &sessions), Err(error));
        }
        let mut again = fields_of(2, false);
        again.id = line[1].id;
        let shared = [session_of(1, true), Session::new(again).unwrap()];
        assert_eq!(
            check_generations(agent, &shared),
            Err(SpineError::Duplicate)
        );
        let mut twice = fields_of(1, true);
        twice.id = line[0].id;
        let one_generation_twice = [session_of(1, true), Session::new(twice).unwrap()];
        assert_eq!(
            check_generations(agent, &one_generation_twice),
            Err(SpineError::GenerationGap)
        );
        let other = OTHER.parse().unwrap();
        assert_eq!(
            check_generations(other, &[session_of(1, false)]),
            Err(SpineError::OtherAgent)
        );
    }

    #[test]
    fn an_end_before_the_start_is_a_finding_and_reads() {
        let end = r#"{"at":"2026-12-06T15:00:00.000Z","cause":{"kind":"lost"}}"#;
        let session: Session = serde_json::from_str(&json(1, end)).unwrap();
        assert!(session.ends_before_start());
        assert!(!session_of(1, true).ends_before_start());
    }

    proptest! {
        #![proptest_config(config())]

        #[test]
        fn reading_a_session_keeps_its_rules(fields in any_session_fields()) {
            let read = serde_json::from_str::<Session>(&serde_json::to_string(&fields).unwrap());
            match Session::new(fields) {
                Ok(session) => prop_assert_eq!(read.unwrap(), session),
                Err(_) => prop_assert!(read.is_err()),
            }
        }
    }
}
