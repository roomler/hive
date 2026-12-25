//! Launching, steering, carrying over and stopping a session.

use core::fmt;
use std::path::PathBuf;
use std::sync::Arc;

use hive_core::cost::Money;
use hive_core::event::permission::PermissionVerdict;
use hive_core::event::session::CarryHow;
use hive_core::id::{ExternalId, SessionId};
use hive_core::name::RoleName;
use hive_core::placement::Placement;

use super::declare::{Capability, Tested, Untested};
use super::observe::Observed;

/// Launching, steering, carrying over and stopping. Every call that changes a session takes the
/// token of a tested version, so an untested version is never steered. The daemon takes the token
/// from [`Control::installed`] for a launch, and from what the adapter made of the session's input
/// ([`crate::Observed::tested`]) or kept from the launch for a session that runs.
///
/// Every call that changes a session checks, in this order, before it sends anything:
///
/// 1. A token that the adapter's own declaration does not give ([`crate::Declaration::gives`]) is
///    refused with [`ControlError::Untested`].
/// 2. A steer and a stop compare the token's version with the version that the session's harness
///    reported, and refuse another with [`ControlError::Untested`]. So a session of an untested
///    version is never steered, whoever made the token.
/// 3. A steer or a carry-over that needs a capability that the declaration does not name
///    ([`Steer::needs`], [`CarryOver::needs`]) is refused with [`ControlError::Cannot`].
/// 4. A launch or a carry-over whose launch names a cap ([`Launch::cap`]) is refused with
///    [`ControlError::Cannot`] by an adapter whose harness holds a session to none. A session that
///    a budget holds never starts without its cap.
/// 5. A launch or a carry-over whose launch starts alone ([`Launch::alone`]) is refused with
///    [`ControlError::Cannot`] by an adapter whose declaration does not name
///    [`Capability::StartsAlone`]. A session that is to start alone never starts otherwise.
///
/// A refused call sends nothing. A launch and a carry-over compare the token with the version that
/// the harness reports as it starts, and where the two differ they refuse with
/// [`ControlError::Untested`] and leave no process of the session. A harness that reports no
/// version as it starts, or none that reads as one, is refused with [`ControlError::Harness`] and
/// leaves no process either.
///
/// A session's process outlives the daemon: a restart of the daemon never ends a session, and the
/// daemon takes it up again with [`Control::reattach`], which changes nothing of it. A stop leaves
/// no process of the session behind.
///
/// The calls block until the harness has taken what was sent. The daemon makes them on a thread
/// that may wait, and what a session emits goes to its [`Sink`] from a thread of the adapter's.
pub trait Control: Send + Sync {
    /// Asks the harness installed on this node for its version, and gives the token of that
    /// version where the adapter was tested against it ([`crate::Declaration::tested`]). A launch
    /// takes this token. It changes no session.
    ///
    /// A version that the adapter was not tested against gives [`ControlError::Untested`], and a
    /// harness that reports no version, or none that reads as one, gives
    /// [`ControlError::Harness`]. The daemon names no version here: the harness does.
    ///
    /// ```
    /// use hive_adapter::{Control, ControlError, HarnessVersion, Tested};
    ///
    /// fn of_my_choosing(control: &dyn Control, version: &HarnessVersion) -> Result<Tested, ControlError> {
    ///     control.installed()
    /// }
    /// ```
    ///
    /// The same with a version of the daemon's choosing does not compile (E0061, an argument too
    /// many):
    ///
    /// ```compile_fail
    /// use hive_adapter::{Control, ControlError, HarnessVersion, Tested};
    ///
    /// fn of_my_choosing(control: &dyn Control, version: &HarnessVersion) -> Result<Tested, ControlError> {
    ///     control.installed(version)
    /// }
    /// ```
    fn installed(&self) -> Result<Tested, ControlError>;

    /// Starts a session from a placement and a brief, rendering Hive's definitions into the
    /// harness's own flags and files. What the session emits goes to the sink. Where the version
    /// that the harness reports as it starts is not the token's, it leaves no process and gives
    /// [`ControlError::Untested`].
    fn launch(
        &self,
        launch: Launch,
        tested: &Tested,
        sink: Arc<dyn Sink>,
    ) -> Result<Launched, ControlError>;

    /// Sends a live session something: a follow-up, an interrupt, or the answer to a permission or
    /// a question.
    fn steer(&self, reach: &Reach, steer: Steer, tested: &Tested) -> Result<(), ControlError>;

    /// Resumes a session, forks it, or starts a fresh one from a handoff or a pack. Where the
    /// version that the harness reports as it starts is not the token's, it leaves no process and
    /// gives [`ControlError::Untested`].
    fn carry(
        &self,
        carry: CarryOver,
        tested: &Tested,
        sink: Arc<dyn Sink>,
    ) -> Result<Launched, ControlError>;

    /// Stops a session, and leaves no process of it. The daemon has recorded what it means by the
    /// end ([`crate::Known::ended`]) before it calls this, and writes the end itself, so the
    /// adapter writes none.
    fn stop(&self, reach: &Reach, tested: &Tested) -> Result<(), ControlError>;

    /// Takes up a session again after the daemon restarted, from the reach it kept, and changes
    /// nothing of it. What the session emits from now goes to the sink.
    fn reattach(&self, reach: &Reach, sink: Arc<dyn Sink>) -> Result<(), ControlError>;
}

/// What a launch needs.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct Launch {
    /// The id Hive made for the session.
    pub session: SessionId,
    /// The id to give the harness for the session, where it takes one
    /// ([`crate::Capability::TakesSessionId`]).
    pub harness_id: Option<ExternalId>,
    /// Where the session runs, its model, effort and account.
    pub placement: Placement,
    /// The folder of the workspace on this node, as the node resolved it. It goes into no event.
    pub workspace: PathBuf,
    /// The home of the account's profile on this node, as the node resolved it. It goes into no
    /// event.
    pub profile: PathBuf,
    /// The role, where the session has one.
    pub role: Option<RoleName>,
    /// The brief. It has passed the door `composed`, where the sanitizer checks what Hive sends
    /// into a harness.
    pub brief: String,
    /// The id that Hive gives the harness for the brief, the first prompt of the session, where
    /// the harness takes one. The harness reports the turn that the prompt starts under it, so
    /// that `session.prompted` is joined to that turn by id and not by its place.
    pub prompt: Option<ExternalId>,
    /// The most that the harness lets the session spend from this start on, its sub-agents with it, where
    /// a budget holds the session: what the tightest budget has left as it starts. A session that goes on
    /// from another has what is left then, and not what the first one was given.
    ///
    /// The harness counts by its own estimate and stops after the request that reaches the cap, so the
    /// session may spend a little more. A cap of nothing starts nothing. An adapter whose harness holds a
    /// session to no cap refuses the launch ([`ControlError::Cannot`]).
    pub cap: Option<Money>,
    /// Where the session starts alone, how: the harness then loads nothing by itself that a session could
    /// have written ([`Alone`]). An agent that judges the work of a session starts so. `None` for every
    /// other session, which reads the files of its workspace and its profile as the harness does.
    ///
    /// An adapter whose harness has no such mode refuses the launch ([`ControlError::Cannot`]) and never
    /// starts the session without it, and one whose harness has it from a release on refuses an earlier
    /// release before anything of the session starts.
    pub alone: Option<Alone>,
}

impl Launch {
    /// A launch of a session with no harness id given, no role, no id of its first prompt and no cap, which
    /// does not start alone.
    pub fn new(
        session: SessionId,
        placement: Placement,
        workspace: PathBuf,
        profile: PathBuf,
        brief: String,
    ) -> Self {
        Self {
            session,
            harness_id: None,
            placement,
            workspace,
            profile,
            role: None,
            brief,
            prompt: None,
            cap: None,
            alone: None,
        }
    }
}

/// How a session starts that loads nothing by itself ([`Launch::alone`]).
///
/// The harness loads no file of instructions, no memory, and no skill, role, hook or connector of a file,
/// wherever it stands: in the workspace, in a folder above it, in the folder that the session reads, or in
/// the profile. What tells the session what to do is its brief and its role, which Hive gives it, and
/// nothing else. The session is given the tools for reading alone, and none where it reads no folder.
///
/// It is the harness that keeps this, so whoever launches such a session starts it in an empty folder that
/// Hive made, and does not count on the mode alone. What an administrator of the machine sets for the
/// harness may still act in the session.
#[derive(Clone, PartialEq, Eq, Default, Debug)]
#[non_exhaustive]
pub struct Alone {
    /// The folder beside the workspace that the session may read, such as the work that it judges. It is
    /// read and never written, and what it holds is loaded by nothing but a call of a tool. It goes into no
    /// event.
    pub reads: Option<PathBuf>,
}

impl Alone {
    /// A session that has no tool: all that it knows stands in its brief.
    pub fn with_no_tool() -> Self {
        Self::default()
    }

    /// A session that has the tools for reading alone, and may read this folder beside its workspace.
    pub fn reading(folder: PathBuf) -> Self {
        Self {
            reads: Some(folder),
        }
    }
}

/// A session launched: the harness's own id of it, and how to reach it.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct Launched {
    /// The harness's own id of the session.
    pub harness_id: ExternalId,
    /// How to reach it.
    pub reach: Reach,
}

impl Launched {
    /// A session launched under this id of the harness, reached so.
    pub fn new(harness_id: ExternalId, reach: Reach) -> Self {
        Self { harness_id, reach }
    }
}

/// How to reach a live session on this node: opaque to everyone but the adapter that gave it.
///
/// It is kept on the node, so that the daemon reaches the session again after a restart, and it
/// goes into no event: it may name what only this machine knows, such as a process or a socket.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Reach(String);

impl Reach {
    /// A reach, from its text.
    pub fn new(text: String) -> Self {
        Self(text)
    }

    /// Its text.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// What Hive sends a live session.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub enum Steer {
    /// A follow-up prompt. It has passed the door `composed`, where the sanitizer checks what Hive
    /// sends into a harness, or the person typed it.
    FollowUp(String),
    /// A follow-up prompt under the id that Hive gives it, which the harness takes and reports
    /// again for the turn that the prompt starts, so that `session.prompted` is joined to that
    /// turn by id. The text has passed the door `composed`, or the person typed it. It needs what
    /// a follow-up needs.
    Prompt {
        /// The prompt.
        text: String,
        /// The id that Hive gives the prompt.
        prompt: ExternalId,
    },
    /// Interrupt the turn.
    Interrupt,
    /// Answer a permission that the harness asked for, by the harness's id of the request.
    ///
    /// It names the request alone, so a yes goes to whatever call waits under that id. Where a
    /// person decided on the words of a call, their yes never goes this way: it goes by a way of the
    /// adapter that compares the call which waits with the one that they were shown, and that gives
    /// the session nothing where the two differ.
    ///
    /// The rule list never grants a permission: at the hook of a permission, an answer that goes on
    /// lets the harness ask as it would without Hive ([`crate::Adapter::reply`]). A yes is the
    /// answer to the needs-you item that a rule raised, given by the person or by a standing rule.
    AnswerPermission {
        /// The request.
        request: ExternalId,
        /// The answer to the item.
        verdict: PermissionVerdict,
    },
    /// Answer a question the agent asked.
    AnswerQuestion {
        /// The question, by the harness's id of it.
        question: ExternalId,
        /// The answer. It has passed the door `composed`, or the person typed it.
        text: String,
    },
}

impl Steer {
    /// The capability that the harness needs for this steer. A steer whose capability the
    /// declaration does not name is refused with [`ControlError::Cannot`].
    pub const fn needs(&self) -> Capability {
        match self {
            Self::FollowUp(_) | Self::Prompt { .. } => Capability::FollowUp,
            Self::Interrupt => Capability::Interrupt,
            Self::AnswerPermission { .. } => Capability::AnswerPermission,
            Self::AnswerQuestion { .. } => Capability::AnswerQuestion,
        }
    }
}

/// How a session is carried over.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub enum CarryOver {
    /// Resume a session of the harness, as itself or as a fork.
    Resume {
        /// The launch of the new session, which keeps the placement of the old.
        launch: Launch,
        /// The harness's own id of the session resumed.
        from: ExternalId,
        /// Whether the resumed session is a fork, a new session that keeps the old.
        fork: bool,
    },
    /// Start a fresh session from a handoff or a pack, which is its brief.
    Fresh {
        /// The launch of the new session.
        launch: Launch,
        /// Whether the brief is a handoff or a pack.
        how: CarryHow,
    },
}

impl CarryOver {
    /// The capability that the harness needs for this carry-over: a resume needs
    /// [`Capability::Resume`] and a fork [`Capability::Fork`], and a fresh session from a handoff
    /// or a pack needs none. One whose capability the declaration does not name is refused with
    /// [`ControlError::Cannot`].
    pub const fn needs(&self) -> Option<Capability> {
        match self {
            Self::Resume { fork: false, .. } => Some(Capability::Resume),
            Self::Resume { fork: true, .. } => Some(Capability::Fork),
            Self::Fresh { .. } => None,
        }
    }
}

/// Where what a launched session emits goes: the daemon's way in to its store.
pub trait Sink: Send + Sync {
    /// Takes what the adapter made of one input of the session, in the order the inputs came.
    fn take(&self, observed: Observed);
}

/// Why a call of control failed. Nothing was sent where it failed, but in one case, which the doc
/// of [`Control`] states: a launch or a carry-over that started the harness and found that it
/// reports another version than the token's, or none, ended the harness and left no process of the
/// session. Its cause, where it has one, is its [`source`](std::error::Error::source) as well as a
/// part of its text.
#[derive(Debug)]
#[non_exhaustive]
pub enum ControlError {
    /// The harness cannot do this: the declaration does not name the capability that it needs.
    Cannot,
    /// The version is not one to act on with this token: the token is not one this adapter's
    /// declaration gives (another harness, or a version it was not tested against), or the
    /// harness reported another version than the token's, for the session or as it started. It
    /// names the version that the token does not cover: the token's own where the declaration
    /// does not give it, and otherwise the version that the harness reported.
    Untested(Untested),
    /// The session is not reached: it ended, or its reach is no longer valid.
    Gone,
    /// The harness failed to start or to answer.
    Harness(Box<dyn std::error::Error + Send + Sync>),
}

impl fmt::Display for ControlError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Cannot => f.write_str("the harness cannot do this"),
            Self::Untested(untested) => fmt::Display::fmt(untested, f),
            Self::Gone => f.write_str("the session is not reached"),
            Self::Harness(error) => write!(f, "the harness failed: {error}"),
        }
    }
}

impl std::error::Error for ControlError {
    /// The cause: the version that is not tested, or the harness's own error.
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Untested(untested) => Some(untested),
            Self::Harness(error) => Some(&**error),
            Self::Cannot | Self::Gone => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use hive_core::strategy as generate;
    use proptest::strategy::{Strategy, ValueTree};

    use super::*;
    use crate::declare::{AdapterLevel, Declaration, HarnessVersion, IdScope};

    /// A launch made by its constructor gives the harness no id of its own, names no role and no cap and does
    /// not start alone, and what was launched keeps the harness's id and the reach as given. A reach is the text the
    /// adapter gave it.
    #[test]
    fn a_launch_names_what_it_was_given() {
        let mut runner = generate::runner_of("a launch");
        let placement = generate::placement()
            .new_tree(&mut runner)
            .unwrap_or_else(|error| panic!("{error}"))
            .current();
        let session = SessionId::new(hive_core::time::Timestamp::MIN, [1; 10]);
        let launch = Launch::new(
            session,
            placement,
            PathBuf::from("workspace"),
            PathBuf::from("profile"),
            String::from("the brief"),
        );
        assert_eq!(launch.session, session);
        assert_eq!(launch.harness_id, None);
        assert_eq!(launch.role, None);
        assert_eq!(launch.brief, "the brief");
        assert_eq!(launch.prompt, None);
        assert_eq!(launch.cap, None);
        assert_eq!(launch.alone, None);
        let id = ExternalId::from_reported("s-1").unwrap_or_else(|error| panic!("{error:?}"));
        let launched = Launched::new(id.clone(), Reach::new(String::from("pid:7")));
        assert_eq!(launched.harness_id, id);
        assert_eq!(launched.reach.as_str(), "pid:7");
    }

    /// A session that starts alone reads the one folder that it was given, or has none and so no tool.
    #[test]
    fn a_session_that_starts_alone_reads_the_folder_given_and_no_other() {
        let work = PathBuf::from("work");
        assert_eq!(Alone::reading(work.clone()).reads, Some(work));
        assert_eq!(Alone::with_no_tool().reads, None);
    }

    /// Every error of control, with its text and the text of its cause, where it has one.
    fn errors() -> [(ControlError, &'static str, Option<String>); 4] {
        let harness = "some-harness"
            .parse()
            .unwrap_or_else(|error| panic!("{error:?}"));
        let declaration =
            Declaration::new(harness, BTreeSet::from([AdapterLevel::Exec]), IdScope::Node);
        let version =
            HarnessVersion::from_reported("2.0").unwrap_or_else(|error| panic!("{error}"));
        let untested = declaration
            .tested(&version)
            .expect_err("a declaration with no range tested no version");
        let harness_failed: Box<dyn std::error::Error + Send + Sync> = "no answer".into();
        let untested_text = untested.to_string();
        [
            (ControlError::Cannot, "the harness cannot do this", None),
            (
                ControlError::Untested(untested),
                "some-harness 2.0 is not a version its adapter was tested against: it is observed and not steered",
                Some(untested_text),
            ),
            (ControlError::Gone, "the session is not reached", None),
            (
                ControlError::Harness(harness_failed),
                "the harness failed: no answer",
                Some(String::from("no answer")),
            ),
        ]
    }

    /// Each error of control says what failed, and an untested token says which version.
    #[test]
    fn an_error_of_control_says_what_failed() {
        for (error, text, _) in errors() {
            assert_eq!(
                error.to_string(),
                text,
                "{error:?} says another thing: look at Display for ControlError in crates/hive-adapter/src/control.rs"
            );
        }
    }

    /// An error of control that keeps a cause gives it as its source, so that a chain of errors
    /// reads on: the version that is not tested, or the harness's own error. One without a cause
    /// gives none.
    #[test]
    fn an_error_of_control_gives_its_cause_as_its_source() {
        for (error, _, cause) in errors() {
            assert_eq!(
                std::error::Error::source(&error).map(ToString::to_string),
                cause,
                "{error:?} gives another cause as its source(). Next: give the error that it keeps, in the Error impl of ControlError in crates/hive-adapter/src/control.rs"
            );
        }
    }

    /// The words of the page of the harness for a steer: its item of the job Steer.
    fn words_of_steer(steer: &Steer) -> &'static str {
        match steer {
            Steer::FollowUp(_) | Steer::Prompt { .. } => "send a follow-up prompt",
            Steer::Interrupt => "interrupt",
            Steer::AnswerPermission { .. } => "answer a permission",
            Steer::AnswerQuestion { .. } => "answer a question",
        }
    }

    /// A prompt under an id that Hive gives it is a follow-up prompt: it needs what a follow-up
    /// needs, and the page names it as one.
    #[test]
    fn a_prompt_under_an_id_needs_what_a_follow_up_needs() {
        let prompt = Steer::Prompt {
            text: String::from("go on"),
            prompt: ExternalId::from_reported("prompt-1")
                .unwrap_or_else(|error| panic!("{error:?}")),
        };
        assert_eq!(prompt.needs(), Capability::FollowUp);
        assert_eq!(
            prompt.needs(),
            Steer::FollowUp(String::from("go on")).needs()
        );
        assert_eq!(words_of_steer(&prompt), "send a follow-up prompt");
    }

    /// The steers, with a stop, are the items of the job Steer of the page of the harness, in both
    /// directions and in its order.
    #[test]
    fn the_steers_are_the_items_of_the_page() {
        let id = |text: &str| {
            ExternalId::from_reported(text).unwrap_or_else(|error| panic!("{text}: {error:?}"))
        };
        let steers = [
            Steer::FollowUp(String::from("go on")),
            Steer::Interrupt,
            Steer::AnswerPermission {
                request: id("request-1"),
                verdict: PermissionVerdict::Deny,
            },
            Steer::AnswerQuestion {
                question: id("question-1"),
                text: String::from("yes"),
            },
        ];
        let named: Vec<&str> = steers.iter().map(words_of_steer).chain(["stop"]).collect();
        let rows = crate::page::rows("What it is");
        let items: Vec<&str> = rows
            .iter()
            .find(|cells| cells.first().is_some_and(|cell| cell == "**Steer**"))
            .and_then(|cells| cells.get(1))
            .map(|cell| cell.split(", ").collect())
            .unwrap_or_else(|| {
                panic!("the table of jobs of docs/concepts/harness.md has no row Steer")
            });
        assert_eq!(
            items, named,
            "The items of the job Steer of docs/concepts/harness.md are not the steers of Steer and a stop, each once, in the same order. Next: give each item of the page a steer, in Steer and in words_of_steer in crates/hive-adapter/src/control.rs, or take the item out of the page"
        );
    }
}
