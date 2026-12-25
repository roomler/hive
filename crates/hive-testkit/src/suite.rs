//! The conformance suite of the kit: what an adapter is held to beyond the suite of `hive-adapter`,
//! against a fake harness that runs as a program.
//!
//! The suite of `hive-adapter` (`adapter_suite!`) holds an adapter to the contract in one process.
//! This suite holds what needs a harness that really runs: that a launch starts a program with the
//! flags of its harness, that what Hive sends reaches the harness as that harness takes it, that a
//! stop leaves no process, and that the sources agree. An adapter runs both from one line each:
//!
//! ```text
//! hive_adapter::adapter_suite!(make, recording, controls);
//! hive_testkit::harness_suite!(fixture);
//! ```
//!
//! `fixture` is a function that gives a [`Fixture`], called once for each test. The kit runs both
//! against the adapter of its native dialect, and so holds the fake harness itself.
//!
//! # The tests of control
//!
//! Each makes a home of its own ([`Home`]), installs the fake harness in a folder of it
//! ([`Folder`]) at the first version that the declaration of the adapter was tested against, and
//! makes the adapter under test for that harness. It launches, steers, carries over and stops
//! sessions through the control of the adapter, so that each call starts or reaches a process of
//! the program `hive-fake-harness`, and it holds what reached the harness by its folder: the
//! journal of every call, the line of each process that runs, and the count at which each session
//! goes on. It writes the script of each session under Hive's id of the session, and gives the
//! launch that id where the declaration says that the harness takes one. The installed harness in
//! the folder speaks the dialect that the fixture names ([`Fixture::installed`]), the native one
//! unless it says otherwise ([`Fixture::new`]), and takes the brief of a launch as the fixture says
//! ([`Fixture::brief`]): where a session takes it as its first prompt, its script waits for that
//! prompt. An adapter whose control learns from the stream of a session reads it in the folder
//! ([`Installed::stream`](crate::fake::install::Installed::stream)). The adapter of a further
//! harness passes these tests once the program speaks its dialect: a change to the kit that the
//! block of that adapter asks for with a contract change, made in the name of B06.
//!
//! The fixture says whether its adapter controls ([`Fixture::controls`]), as `Controls` says it in
//! the fixture of `hive-adapter`, where `Controls::Yes` also gives the stand-in harness that the
//! control reaches: here the suite installs the harness itself. Each test of control holds the
//! adapter to that word as it takes the adapter's control, and fails, with a message that names
//! `Fixture::controls`, where the adapter gives a control and its fixture says that it only
//! observes, or gives none and its fixture says that it controls, as
//! `an_adapter_controls_as_its_fixture_says` of `hive-adapter` holds it. Where the fixture says
//! that its adapter only observes, the tests of control have nothing to hold and pass at once, as
//! those of `hive-adapter` do for `Controls::No`.
//!
//! # The tests of observing
//!
//! The installed harness in a folder starts the program with no surface but the stream, and reads
//! the stream to its end, and keeps it for the adapter alone. So [`the_sources_agree_on_the_tree`] and
//! [`every_step_of_the_script_gives_an_event_or_a_skip`] play the script of the suite
//! ([`suite_script`]) on the engine in this process, through the dialect of the fixture, on one
//! hook, the status line, the stream, the transcript and telemetry. The adapter observes each thing
//! said as one input of its source, and each line of the transcript as the next part of one
//! import. The engine says what the program carries over the wire, byte for byte, as the tests of
//! the program hold.
//!
//! [`LINES`] names, for every capability that an adapter can declare, the tests of the two suites
//! that hold it. A capability with no line fails the test `every_capability_has_a_line`, so a
//! capability added to the contract gets its test or its reason here. A line whose tests a later
//! block brings waits for it ([`Line::Waits`]): it names those tests, the block, and what rests
//! until then, and it holds them as [`Line::Tests`] once they are there.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use hive_adapter::suite::{StandIn, Take};
use hive_adapter::{
    Adapter, Capability, CarryOver, Control, ControlError, Cx, Declaration, HarnessVersion, Input,
    Known, Launch, Launched, Observed, Reach, Resume, Sink, Steer, Tested, Tree,
};
use hive_core::account::Limit;
use hive_core::clock::{SeededEntropy, SimulatedClock};
use hive_core::event::permission::PermissionVerdict;
use hive_core::event::{Data, Kind, KindName, Source, session};
use hive_core::id::{
    AccountFingerprint, AgentId, ExternalId, NodeId, RANDOM_BYTES, RunId, SessionId, WorkspaceId,
};
use hive_core::name::RuleName;
use hive_core::placement::{AccountRef, DialSetting, Placement, PlacementFields};
use hive_core::spine::EndCause;
use hive_core::time::Timestamp;
use hive_rules::contract::{Answer, Go, Point};
use serde_json::value::RawValue;

use crate::fake::adapter::suite_script;
use crate::fake::args::{self, NotBuilt};
use crate::fake::dialect::{Dialect, Started, Verdict};
use crate::fake::engine::{Came, Emitted, Engine, Next, Surface, Surfaces};
use crate::fake::install::{Folder, Install, Memory, Reached};
use crate::fake::script::{Awaited, SCRIPT, Script, Step, Timed};
use crate::runner::home::Home;
use crate::runner::process::until;

/// Makes a new adapter for an installed fake harness: one that controls it, or one that only
/// observes.
pub type MakeAdapter = dyn Fn(Arc<dyn Install>) -> Arc<dyn Adapter> + Send + Sync;

/// How a session of the harness of an adapter takes the brief of its launch.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Brief {
    /// As a flag of its start.
    Flag,
    /// As the first prompt on its standard input, as a headless session of Claude Code does.
    FirstPrompt,
}

/// The name under which the suite installs the fake harness in the native dialect, in which every
/// fixture installs it whose harness speaks no dialect of its own.
pub const NATIVE: &str = "native";

/// What the suite needs of an adapter under test. Each test takes a new one, and makes as many
/// adapters with it as it needs.
pub struct Fixture {
    /// The dialect of the adapter's harness.
    pub dialect: Box<dyn Dialect>,
    /// The maker of the adapter.
    pub adapter: Box<MakeAdapter>,
    /// Whether each adapter that the maker gives controls the installed harness that it is given,
    /// as `Controls` of `hive-adapter` says it. Each test of control holds the adapter to it.
    pub controls: bool,
    /// The dialect in which the suite installs the fake harness, by the name that
    /// [`Folder::with_dialect`] takes.
    pub installed: &'static str,
    /// How a session of the installed harness takes the brief of its launch.
    pub brief: Brief,
}

impl Fixture {
    /// The fixture of an adapter whose installed harness speaks the native dialect ([`NATIVE`]) and
    /// takes the brief of a launch as a flag.
    pub fn new(dialect: Box<dyn Dialect>, adapter: Box<MakeAdapter>, controls: bool) -> Self {
        Self {
            dialect,
            adapter,
            controls,
            installed: NATIVE,
            brief: Brief::Flag,
        }
    }

    /// This fixture, whose installed harness speaks the dialect of this name and takes the brief of
    /// a launch so.
    #[must_use]
    pub fn speaking(mut self, installed: &'static str, brief: Brief) -> Self {
        self.installed = installed;
        self.brief = brief;
        self
    }
}

/// The tests that hold a capability, the reason why no test of the kit can, or the tests that a
/// later block brings.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Line {
    /// Held by these tests, each by its name in `hive_adapter::suite` or in this module.
    Tests(&'static [&'static str]),
    /// Held by no test of the two suites, for this reason, by the block named.
    Elsewhere(&'static str),
    /// To be held by tests that a later block brings to the two suites, none of which is there
    /// yet. Once the block brings them, the line holds them as [`Line::Tests`].
    Waits {
        /// The tests that will hold the capability, each by the name that it will have in
        /// `hive_adapter::suite` or in this module.
        tests: &'static [&'static str],
        /// The block that brings them, by its id: `B` and two digits, as `B32`.
        block: &'static str,
        /// What holds the capability, or what stays open, until then.
        rest: &'static str,
    },
}

/// The line of every capability, in the order of [`Capability::ALL`].
pub const LINES: &[(Capability, Line)] = &[
    (
        Capability::EventStream,
        Line::Tests(&[
            "every_step_of_the_script_gives_an_event_or_a_skip",
            "the_sources_agree_on_the_tree",
            "one_input_observed_twice_gives_the_same_events",
        ]),
    ),
    (
        Capability::FollowUp,
        Line::Tests(&[
            "a_follow_up_reaches_the_harness_as_it_takes_one",
            "a_steer_the_harness_cannot_do_sends_nothing",
        ]),
    ),
    (
        Capability::SteerMidTurn,
        Line::Elsewhere(
            "B32 confirms against the live harness that a turn takes a steer in its middle; the fake harness takes a follow-up only where its script waits for one",
        ),
    ),
    (
        Capability::Interrupt,
        Line::Tests(&[
            "an_interrupt_ends_the_turn_and_not_the_session",
            "a_steer_the_harness_cannot_do_sends_nothing",
        ]),
    ),
    (
        Capability::AnswerPermission,
        // A declared answer is held to reach the harness as a line of the session. The native
        // dialect takes that line as the answer to the permission of its id, which its tests
        // hold; how the line of another dialect reads is held where the fake harness gets that
        // dialect (B32).
        Line::Tests(&[
            "an_answer_reaches_the_harness_as_the_answer_it_expects",
            "a_steer_the_harness_cannot_do_sends_nothing",
            "the_reply_never_grants_a_permission",
        ]),
    ),
    (
        Capability::AnswerQuestion,
        // As for the answer to a permission: how the line of a declared answer reads is held
        // where the fake harness gets a dialect that takes one (B32).
        Line::Tests(&[
            "an_answer_reaches_the_harness_as_the_answer_it_expects",
            "a_steer_the_harness_cannot_do_sends_nothing",
        ]),
    ),
    (
        Capability::BlockingHooks,
        Line::Tests(&[
            "an_answer_reaches_the_harness_as_the_answer_it_expects",
            "a_point_lets_an_answer_do_only_what_its_harness_can",
            "an_ask_is_what_the_declaration_lets_its_point_take",
        ]),
    ),
    (
        Capability::RewriteOwnToolResult,
        Line::Tests(&["a_point_lets_an_answer_do_only_what_its_harness_can"]),
    ),
    (
        Capability::SubAgentModel,
        Line::Elsewhere(
            "B12 reads the model of a worker from the hooks of its harness; the worker of the script of the suite states no model of its own",
        ),
    ),
    (
        Capability::SubAgentAttribution,
        Line::Elsewhere(
            "B09 hangs what each worker did under it in the tree, for a harness that tells its workers apart; the worker of the script of the suite does nothing of its own",
        ),
    ),
    (
        Capability::ReportsMoney,
        Line::Elsewhere(
            "B13 reads the cost that a harness reports in its telemetry; the native dialect reports tokens alone",
        ),
    ),
    (
        Capability::ReportsLimits,
        Line::Tests(&[
            "every_step_of_the_script_gives_an_event_or_a_skip",
            "an_unkeyed_kind_comes_only_from_its_declared_source",
        ]),
    ),
    (
        Capability::AccountHomePerProcess,
        Line::Elsewhere(
            "B32 starts the harness under the home of the profile of a launch; the fake harness has one home, its folder",
        ),
    ),
    (
        Capability::ReadsAgentsFile,
        Line::Elsewhere(
            "B32 confirms it in a live run of the harness; the fake harness reads no file of its workspace",
        ),
    ),
    (
        Capability::ReadsSkills,
        Line::Elsewhere(
            "B32 confirms it in a live run of the harness; the fake harness reads no skill",
        ),
    ),
    (
        Capability::McpClient,
        Line::Elsewhere(
            "B41 holds that a launched session calls the toolbelt that its configuration names; the fake harness calls no MCP server",
        ),
    ),
    (
        Capability::Resume,
        Line::Tests(&[
            "a_resumed_session_goes_on_under_its_id",
            "a_steer_the_harness_cannot_do_sends_nothing",
            "a_carry_over_runs_its_session_under_the_id_hive_gave",
        ]),
    ),
    (
        Capability::Fork,
        Line::Tests(&[
            "a_resumed_session_goes_on_under_its_id",
            "a_steer_the_harness_cannot_do_sends_nothing",
            "a_carry_over_runs_its_session_under_the_id_hive_gave",
        ]),
    ),
    (
        Capability::TakesSessionId,
        Line::Tests(&[
            "a_launch_starts_the_program_with_the_flags_of_its_harness",
            "a_launched_session_has_the_id_hive_gave",
            "a_carry_over_runs_its_session_under_the_id_hive_gave",
        ]),
    ),
    (
        Capability::StartsAlone,
        Line::Waits {
            tests: &["a_session_that_is_to_start_alone_starts_so_or_not_at_all"],
            block: "B07",
            rest: "B32 renders the mode for Claude Code first, and until then no adapter declares it: the adapter of the kit refuses such a launch",
        },
    ),
];

/// Runs the conformance suite of the kit for one adapter. `fixture` is a function that gives a
/// [`Fixture`](crate::suite::Fixture), called once for each test.
#[macro_export]
macro_rules! harness_suite {
    ($fixture:path) => {
        $crate::harness_suite! { @list @tests $fixture; }
    };
    // The one list of the tests of the suite, handed to the arm that its caller names.
    (@list $($then:tt)*) => {
        $crate::harness_suite! { $($then)*
            a_launch_starts_the_program_with_the_flags_of_its_harness,
            a_follow_up_reaches_the_harness_as_it_takes_one,
            an_interrupt_ends_the_turn_and_not_the_session,
            an_answer_reaches_the_harness_as_the_answer_it_expects,
            a_stop_leaves_no_process_on_this_system,
            a_resumed_session_goes_on_under_its_id,
            a_session_that_outlived_its_parent_is_taken_up_again,
            the_sources_agree_on_the_tree,
            every_step_of_the_script_gives_an_event_or_a_skip,
        }
    };
    (@tests $fixture:path; $($name:ident,)*) => {
        $(
            #[test]
            fn $name() {
                $crate::suite::$name($fixture());
            }
        )*
    };
    // Each test of the suite by its name, with its function, so that each name is one of a test.
    (@names; $($name:ident,)*) => {
        [$((stringify!($name), $crate::suite::$name as fn($crate::suite::Fixture)),)*]
    };
}

/// The brief of every launch of the suite. It is one word: the journal of the installed harness
/// writes the flags of a start with one space between two, and the suite reads them back by those
/// spaces.
const BRIEF: &str = "Begin.";

/// The model of the placement of every launch of the suite.
const MODEL: &str = "model-a";

/// The follow-up that the suite sends, and gives a wait for one.
const FOLLOW_UP: &str = "Go on.";

/// The reason of the refusal that the suite answers a hook with.
const REFUSAL: &str = "not in this workspace";

/// The fingerprint of the account of each session in a test of observing, invented.
const ACCOUNT: &str = "3f9a0c12b7e4d561";

/// The input that the suite rewrites a tool call to: an object, as the input of a call is in every
/// harness.
const REWRITE: &str = r#"{"command":"git status"}"#;

/// The reason of the hold that the suite answers a hook with.
const HOLD: &str = "waits for the person";

/// The context that the suite adds for the agent.
const CONTEXT: &str = "the cache of this session is cold";

/// The harness's id of the session of the script of the suite, which the person started by hand.
const BY_HAND: &str = "by-hand";

/// The time at which each script of the suite starts, in milliseconds of Unix time, as the script
/// of the suite does, and the time of the clock of the tests of observing.
const START_MS: i64 = 1_894_003_200_000;

/// How long a test waits for what a process of the program does: a line of the journal, a count.
/// It bounds a wait and sets no pace: a test that gets what it waits for goes on at once. Nothing
/// signals either, so a test looks at the folder again between pauses until a deadline read from
/// the real clock ([`until`]), and a wait that runs out has lasted this long on every system.
const WAIT: Duration = Duration::from_secs(60);

/// The pause between two looks at the folder of the installed harness while a test waits.
const LOOKED_AGAIN: Duration = Duration::from_millis(5);

/// The surfaces of the script of the suite in the tests of observing: one hook, the status line,
/// the stream, the transcript and telemetry.
const SPOKEN: [Surface; 5] = [
    Surface::HookHttp,
    Surface::StatusLine,
    Surface::Stream,
    Surface::Transcript,
    Surface::Telemetry,
];

/// The count at which a session that played these steps to their end goes on.
fn end_of(steps: &[Step]) -> u64 {
    u64::try_from(steps.len()).unwrap_or(u64::MAX)
}

/// The time at which the scripts of the suite start.
fn start() -> Timestamp {
    Timestamp::from_unix_millis(START_MS).unwrap_or_else(|error| {
        panic!("the start of the scripts of the suite is a time: {error:?}")
    })
}

/// The node of the suite.
fn node() -> NodeId {
    NodeId::new(start(), [7; RANDOM_BYTES])
}

/// An external id, from a text that is one.
fn external(text: &str) -> ExternalId {
    ExternalId::from_reported(text)
        .unwrap_or_else(|error| panic!("{text} is an external id: {error:?}"))
}

/// Hive's id of the session of this number, and its text, which is the harness's id of the
/// session in the tests of control.
fn session_of(number: u8) -> (SessionId, String) {
    let session = SessionId::new(start(), [number; RANDOM_BYTES]);
    (session, session.to_string())
}

/// The flags of a start as the journal holds them, one argument between two spaces.
fn flags_of(what: &str) -> Vec<String> {
    what.split(' ').map(str::to_owned).collect()
}

/// The first version that the declaration was tested against, which the suite installs and the
/// script of the suite reports.
fn first_tested(declaration: &Declaration) -> HarnessVersion {
    declaration
        .tested
        .first()
        .map(|range| range.first.clone())
        .unwrap_or_else(|| {
            panic!(
                "The declaration names no version that the adapter was tested against, so the suite has none to install. Next: name the tested versions in Declaration::tested"
            )
        })
}

/// Holds that a call of control was refused with `Cannot`.
fn refused<T: std::fmt::Debug>(result: Result<T, ControlError>, what: &str) {
    assert!(
        matches!(result, Err(ControlError::Cannot)),
        "{what}, which needs a capability that the declaration does not name, gave {result:?}, where it was to be refused with Cannot. Next: refuse a call whose capability the declaration does not name with ControlError::Cannot, before anything is sent"
    );
}

/// A sink that keeps what it takes.
#[derive(Default)]
struct Kept(Mutex<Vec<Observed>>);

impl Kept {
    /// What it took so far.
    fn taken(&self) -> Vec<Observed> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

impl Sink for Kept {
    fn take(&self, observed: Observed) {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(observed);
    }
}

/// What Hive knows in a test of observing: no session that it launched, none that it ended, and
/// the start of none; and the account of each session, where it is given one. An adapter whose
/// harness names no account beside its limits takes the account from there ([`Known::account`]).
struct Nothing {
    account: Option<AccountRef>,
}

impl Nothing {
    /// The world that knows an account for each session: one that nobody listed, invented.
    fn with_account() -> Self {
        let fingerprint = AccountFingerprint::try_from(ACCOUNT.to_owned())
            .unwrap_or_else(|error| panic!("{ACCOUNT} is a fingerprint: {error}"));
        Self {
            account: Some(AccountRef::Fingerprint { fingerprint }),
        }
    }
}

impl Known for Nothing {
    fn session(&self, _: &ExternalId) -> Option<Tree> {
        None
    }

    fn ended(&self, _: SessionId) -> Option<EndCause> {
        None
    }

    fn started(&self, _: SessionId) -> bool {
        false
    }

    fn account(&self, _: SessionId) -> Option<AccountRef> {
        self.account.clone()
    }
}

/// What a test of control runs on: a home of its own, the fake harness installed in a folder of
/// it, the maker of the adapter under test, and what its fixture says of the harness and of the
/// adapter. The folder is let go before the home, so that it ends any process that is left
/// before the home is removed, and the adapters of a test, which the test makes after its rig, are
/// let go before both.
struct Rig {
    folder: Arc<Folder>,
    dialect: Box<dyn Dialect>,
    brief: Brief,
    make: Box<MakeAdapter>,
    controls: bool,
    declaration: Declaration,
    version: HarnessVersion,
    home: Home,
}

impl Rig {
    /// A home with this word in its name, with the fake harness installed in it at the first
    /// version that the adapter was tested against, and the folders of a launch.
    fn new(word: &str, fixture: Fixture) -> Self {
        let Fixture {
            dialect,
            adapter: make,
            controls,
            installed,
            brief,
        } = fixture;
        let home = Home::new(word)
            .unwrap_or_else(|error| panic!("the home of the test was not made: {error}"));
        let program = args::program().unwrap_or_else(|NotBuilt(why)| {
            panic!("the program of the fake harness is not there: {why}")
        });
        let folder = Folder::with_dialect(home.folder().join("harness"), program, installed)
            .unwrap_or_else(|error| {
                panic!(
                    "the installed harness was not made in {}: {error}",
                    home.folder().display()
                )
            });
        let folder = Arc::new(folder);
        let install: Arc<dyn Install> = folder.clone();
        let declaration = make(install).declaration().clone();
        let version = first_tested(&declaration);
        folder.install(Some(version.clone()));
        for each in ["workspace", "profile"] {
            fs::create_dir_all(home.folder().join(each)).unwrap_or_else(|error| {
                panic!("the folder {each} of the test was not made: {error}")
            });
        }
        Self {
            folder,
            dialect,
            brief,
            make,
            controls,
            declaration,
            version,
            home,
        }
    }

    /// A new adapter under test, of the installed harness.
    fn adapter(&self) -> Arc<dyn Adapter> {
        let install: Arc<dyn Install> = self.folder.clone();
        (self.make)(install)
    }

    /// The control of an adapter and the token of the installed harness, where the fixture says
    /// that the adapter controls, and `None` where it says that the adapter only observes. An
    /// adapter that does otherwise than its fixture says fails the test here.
    fn controlled<'a>(&self, adapter: &'a dyn Adapter) -> Option<(&'a dyn Control, Tested)> {
        let control = adapter.control();
        assert!(
            control.is_some() == self.controls,
            "The fixture says that the adapter {}, and Adapter::control gives {}. Next: say in Fixture::controls whether each adapter that Fixture::adapter makes controls the installed harness that it is given, and give a control exactly where it does",
            if self.controls {
                "controls its harness"
            } else {
                "only observes its harness"
            },
            if control.is_some() { "one" } else { "none" }
        );
        let control = control?;
        let token = control.installed().unwrap_or_else(|error| {
            panic!(
                "The installed harness reports {}, the first version that the declaration was tested against, and gave no token: {error}. Next: give the token of a tested version in Control::installed",
                self.version.as_str()
            )
        });
        Some((control, token))
    }

    /// The step at which a session takes its brief: the prompt that it says, or its wait for it.
    fn begins(&self) -> Step {
        match self.brief {
            Brief::Flag => Step::Prompt {
                text: BRIEF.to_owned(),
                nobody: false,
            },
            Brief::FirstPrompt => Step::Await(Awaited::FollowUp),
        }
    }

    /// The steps of a launch with a brief, that waits for each of these in turn, then for its stop,
    /// and ends with it.
    fn waits_for(&self, awaited: &[Awaited]) -> Vec<Step> {
        let mut steps = vec![Step::Start { resumed_from: None }, self.begins()];
        steps.extend(awaited.iter().map(|awaited| Step::Await(*awaited)));
        if awaited.last() != Some(&Awaited::Stop) {
            steps.push(Step::Await(Awaited::Stop));
        }
        steps.push(Step::End { exit: 0 });
        steps
    }

    /// The script of the session of this id: these steps, each at a place of its own, a second
    /// after the one before.
    fn script(&self, session: &str, steps: &[Step]) -> Script {
        Script {
            script: SCRIPT,
            harness: self.declaration.harness.as_str().to_owned(),
            version: Some(self.version.as_str().to_owned()),
            session: session.to_owned(),
            parent: None,
            model: MODEL.to_owned(),
            workspace: "workspace".to_owned(),
            start_ms: START_MS,
            steps: steps
                .iter()
                .cloned()
                .zip(1..)
                .map(|(step, turn_of)| Timed {
                    at_ms: turn_of * 1000,
                    turn_of,
                    step,
                })
                .collect(),
        }
    }

    /// The placement of every launch: the harness of the declaration on the node of the suite,
    /// with the model of the suite.
    fn placement(&self) -> Placement {
        let node = node();
        let model = DialSetting::from_reported(MODEL)
            .unwrap_or_else(|error| panic!("{MODEL} is a setting of a dial: {error}"));
        Placement::new(PlacementFields::Observed {
            harness: self.declaration.harness.clone(),
            node,
            workspace: WorkspaceId::derived(node, "workspace"),
            model: Some(model),
            effort: None,
            account: None,
        })
        .unwrap_or_else(|error| panic!("an observed placement is a placement: {error:?}"))
    }

    /// The launch of a session: under Hive's id, with that id for the harness where the harness
    /// takes one from Hive, the placement of the suite, the folders of the home, and the brief.
    fn launch(&self, session: SessionId) -> Launch {
        let mut launch = Launch::new(
            session,
            self.placement(),
            self.home.folder().join("workspace"),
            self.home.folder().join("profile"),
            BRIEF.to_owned(),
        );
        if self.declaration.can(Capability::TakesSessionId) {
            launch.harness_id = Some(external(&session.to_string()));
        }
        launch
    }

    /// Gives the installed harness the script of the session of this number, of these steps, and
    /// launches it: the launch, what the launch gave, and the harness's id of the session.
    fn launched(
        &self,
        control: &dyn Control,
        token: &Tested,
        number: u8,
        steps: &[Step],
    ) -> (Launch, Launched, String) {
        let (session, text) = session_of(number);
        self.folder.script(self.script(&text, steps));
        let launch = self.launch(session);
        let launched = control
            .launch(launch.clone(), token, Arc::new(Kept::default()))
            .unwrap_or_else(|error| {
                panic!(
                    "The launch of a session that the installed harness has a script for failed: {error}. Next: start the harness in Control::launch with the flags of its dialect, under the id that Hive gave the session"
                )
            });
        let id = launched.harness_id.reported().into_owned();
        (launch, launched, id)
    }

    /// Whether a call is the brief of a launch, sent as the first prompt of its session.
    fn is_brief(&self, reached: &Reached) -> bool {
        self.brief == Brief::FirstPrompt
            && self.dialect.takes(reached.what.as_bytes()) == Some(Came::FollowUp(BRIEF.to_owned()))
    }

    /// Every call that reached the harness for the session of this id, in order, but the brief of
    /// its launch where the session takes it as its first prompt, which the test of a launch holds
    /// ([`Rig::all_reached`]).
    fn reached(&self, id: &str) -> Vec<Reached> {
        let mut reached = self.all_reached(id);
        reached.retain(|each| !self.is_brief(each));
        reached
    }

    /// Every call that reached the harness for the session of this id, in order. The last line of
    /// the journal may be in the middle of its write, and is left for the next look where it does
    /// not read yet.
    fn all_reached(&self, id: &str) -> Vec<Reached> {
        let lines = self.folder.reached();
        let last = lines.len().saturating_sub(1);
        lines
            .iter()
            .enumerate()
            .filter_map(|(at, line)| match serde_json::from_str::<Reached>(line) {
                Ok(reached) => Some(reached),
                Err(_) if at == last => None,
                Err(error) => panic!(
                    "the journal of the installed harness holds a line that does not read: {line}: {error}"
                ),
            })
            .filter(|reached| reached.session == id)
            .collect()
    }

    /// The calls that reached the harness for the session of this id, once there are at least
    /// `count`: a process journals each line of its standard input as it reads it.
    fn reached_at_least(&self, id: &str, count: usize, what: &str) -> Vec<Reached> {
        until(WAIT, LOOKED_AGAIN, || {
            let reached = self.reached(id);
            (reached.len() >= count).then_some(reached)
        })
        .unwrap_or_else(|| {
            panic!(
                "{what} did not reach the harness within {WAIT:?}: its journal holds for the session {id} only {:?}",
                self.reached(id)
            )
        })
    }

    /// Waits for the session of this id to go on at this count, as it goes past its steps.
    fn goes_on_at(&self, id: &str, count: u64, what: &str) {
        let installed = self.folder.installed();
        let at = until(WAIT, LOOKED_AGAIN, || {
            (installed.said(id) == count).then_some(())
        });
        assert!(
            at.is_some(),
            "{what}: the session {id} was to go on at the count {count} within {WAIT:?}, and it goes on at {}",
            installed.said(id)
        );
    }

    /// Whether a process of the session of this id runs, by the installed harness, and its line
    /// under `running/`.
    fn process_of(&self, id: &str) -> (bool, Option<String>) {
        let line = self
            .folder
            .running()
            .into_iter()
            .find(|line| line.split(' ').next() == Some(id));
        (self.folder.runs(id), line)
    }

    /// Holds that a process of the session of this id runs. A process that was just started writes its
    /// line a moment later, so the line is waited for while the process runs.
    fn runs(&self, id: &str, what: &str) {
        let (runs, line) = until(WAIT, LOOKED_AGAIN, || {
            let (runs, line) = self.process_of(id);
            (!runs || line.is_some()).then_some((runs, line))
        })
        .unwrap_or((true, None));
        assert!(
            runs && line.is_some(),
            "{what}, the process of the session {id} does not run (it runs: {runs}; its line under running/: {line:?}). Next: leave the process of a session running until it is stopped"
        );
    }

    /// Stops the session of this reach through the control, and holds that no process of it is
    /// left.
    fn stop(&self, control: &dyn Control, reach: &Reach, token: &Tested, id: &str) {
        control.stop(reach, token).unwrap_or_else(|error| {
            panic!(
                "The stop of the session {id} failed: {error}. Next: end the process of the session in Control::stop"
            )
        });
        let (runs, line) = self.process_of(id);
        assert!(
            !runs && line.is_none(),
            "After the stop of the session {id} its process runs: {runs}, and its line under running/ is {line:?}. Next: end every process of the session in Control::stop, and wait for its end"
        );
    }

    /// Holds that nothing but its launch, and its stop where it was stopped, reached the harness for
    /// the session of this id: one start, and after it the brief, once, where the harness takes it
    /// as the first prompt of the session.
    fn nothing_but_a_launch(&self, id: &str) {
        let reached = self.all_reached(id);
        let after: Vec<&Reached> = reached
            .iter()
            .skip(1)
            .filter(|one| self.dialect.takes(one.what.as_bytes()) != Some(Came::Stop))
            .collect();
        match self.brief {
            Brief::Flag => assert!(
                after.is_empty(),
                "The launch reached the harness for the session {id} as {reached:?}, where it was to be one start, which gives the brief, and nothing else. Next: start one process of the harness in Control::launch, and send it nothing more"
            ),
            Brief::FirstPrompt => assert!(
                matches!(after.as_slice(), [sent] if self.is_brief(sent)),
                "The launch reached the harness for the session {id} as {reached:?}, where the brief {BRIEF:?} was to come after the one start as the first prompt of the session, once, and nothing else. Next: start one process of the harness in Control::launch, and send it the brief of the launch as the first prompt"
            ),
        }
    }

    /// Holds that nothing but a stop reached the harness for the session of this id after its
    /// first `count` calls: what was refused sent nothing.
    fn nothing_but_a_stop_after(&self, dialect: &dyn Dialect, id: &str, count: usize, what: &str) {
        let reached = self.reached(id);
        let more: Vec<&Reached> = reached
            .iter()
            .skip(count)
            .filter(|one| dialect.takes(one.what.as_bytes()) != Some(Came::Stop))
            .collect();
        assert!(
            reached.len() >= count && more.is_empty(),
            "{what}, and the harness was reached for the session {id} with {reached:?}, where it was to be reached with the first {count} and a stop. Next: send nothing of a call that is refused"
        );
    }
}

/// A launch starts the program of the fake harness with the flags that the dialect reads back as
/// the launch that Hive asked for: the session under its id, as Hive gave it where the harness
/// takes one, with its model and its brief, as no resume and no fork. Where the harness takes the
/// brief as the first prompt of the session, no flag gives it, and it is the one line that the
/// launch sends after the start. The flags of the dialect's own, as those of a stream, are the
/// adapter's to choose. Its process started with
/// the version of the token, and runs until the session is stopped.
pub fn a_launch_starts_the_program_with_the_flags_of_its_harness(fixture: Fixture) {
    let rig = Rig::new("suite-launch", fixture);
    let dialect = &*rig.dialect;
    let adapter = rig.adapter();
    let Some((control, token)) = rig.controlled(&*adapter) else {
        return;
    };
    let (launch, launched, id) = rig.launched(control, &token, 1, &rig.waits_for(&[]));
    if let Some(given) = &launch.harness_id {
        assert_eq!(
            &launched.harness_id,
            given,
            "The session was launched under the harness's id {}, where Hive gave it {} and the declaration says that the harness takes an id from Hive. Next: start the session under Launch::harness_id",
            launched.harness_id.reported(),
            given.reported()
        );
    }
    // What follows the start may be there already, or come later: it is judged below, in one place.
    let reached = rig.all_reached(&id);
    let Some(start) = reached.first() else {
        panic!(
            "The launch did not reach the harness for the session {id}, where it was to be one start. Next: start one process of the harness in Control::launch"
        );
    };
    let started = dialect.started(&flags_of(&start.what)).unwrap_or_else(|why| {
        panic!(
            "The launch started the harness with `{}`, which its dialect does not read: {why}. Next: start the harness with the flags of its dialect",
            start.what
        )
    });
    let session = if launch.harness_id.is_some() {
        Some(id.clone())
    } else {
        started.session.clone()
    };
    let asked = |started: &Started| {
        (
            started.session.clone(),
            started.model.clone(),
            started.prompt.clone(),
            started.resume.clone(),
            started.fork,
            started.version_only,
        )
    };
    let prompt = (rig.brief == Brief::Flag).then(|| BRIEF.to_owned());
    assert_eq!(
        asked(&started),
        (session, Some(MODEL.to_owned()), prompt, None, false, false),
        "The launch started the harness with `{}`, which its dialect reads as another launch than the one that Hive asked for. Next: give the harness the id, the model and the brief of the launch in Control::launch, as the flags of its dialect",
        start.what
    );
    assert_eq!(
        start.version.as_deref(),
        Some(rig.version.as_str()),
        "The process of the session started with another version than the token's. Next: start a session only where the installed harness reports the version of the token"
    );
    if rig.brief == Brief::FirstPrompt {
        // A brief that does not come is told by what follows.
        let _ = until(WAIT, LOOKED_AGAIN, || {
            (rig.all_reached(&id).len() > 1).then_some(())
        });
        rig.nothing_but_a_launch(&id);
        rig.goes_on_at(&id, 2, "The session did not take its brief");
    }
    rig.runs(&id, "After its launch");
    rig.stop(control, &launched.reach, &token, &id);
    // Once more, for what came late: the harness reads the stop after every line sent before it.
    rig.nothing_but_a_launch(&id);
}

/// A follow-up is in the journal of the harness as the line that its dialect takes as that
/// follow-up, and the session takes it at its wait for one: it goes on to its next step, and its
/// process still runs. A harness whose declaration names no follow-up has it refused with
/// `Cannot`, and nothing of it reaches the harness. What the session says as it takes the
/// follow-up, the prompt of the turn that it begins, is held by the tests of the engine.
pub fn a_follow_up_reaches_the_harness_as_it_takes_one(fixture: Fixture) {
    let rig = Rig::new("suite-follow-up", fixture);
    let dialect = &*rig.dialect;
    let adapter = rig.adapter();
    let Some((control, token)) = rig.controlled(&*adapter) else {
        return;
    };
    let (_, launched, id) = rig.launched(control, &token, 1, &rig.waits_for(&[Awaited::FollowUp]));
    rig.goes_on_at(
        &id,
        2,
        "The session did not come to its wait for a follow-up",
    );
    let follow_up = Steer::FollowUp(FOLLOW_UP.to_owned());
    if !rig.declaration.can(Capability::FollowUp) {
        refused(
            control.steer(&launched.reach, follow_up, &token),
            "A follow-up",
        );
        rig.stop(control, &launched.reach, &token, &id);
        rig.nothing_but_a_stop_after(dialect, &id, 1, "A follow-up was refused");
        return;
    }
    control
        .steer(&launched.reach, follow_up, &token)
        .unwrap_or_else(|error| {
            panic!(
                "A follow-up to a session that waits for one failed: {error}. Next: send the session a follow-up that the declaration names"
            )
        });
    let reached = rig.reached_at_least(&id, 2, "The follow-up");
    let sent = &reached[1];
    assert_eq!(
        dialect.takes(sent.what.as_bytes()),
        Some(Came::FollowUp(FOLLOW_UP.to_owned())),
        "The follow-up {FOLLOW_UP:?} reached the harness as `{}`, which its dialect does not take as that follow-up. Next: send a follow-up as the dialect of the harness takes one",
        sent.what
    );
    rig.goes_on_at(
        &id,
        3,
        "The session did not take the follow-up at its wait for one",
    );
    rig.runs(&id, "After a follow-up");
    rig.stop(control, &launched.reach, &token, &id);
}

/// After an interrupt the process of the session still runs, and takes the next follow-up where
/// the harness takes one. The interrupt is in the journal as the line that the dialect takes as
/// one, and the session takes it at its wait for one and goes on to its next step. Where the
/// harness takes a follow-up, the follow-up that comes next is in the journal as the line that
/// the dialect takes as that follow-up, and the same process takes it at its wait for one. A
/// harness whose declaration names no interrupt has it refused with `Cannot`, and nothing of it
/// reaches the harness. What the session says as it takes each, the end of its turn and the
/// prompt of the next, is held by the tests of the engine.
pub fn an_interrupt_ends_the_turn_and_not_the_session(fixture: Fixture) {
    let rig = Rig::new("suite-interrupt", fixture);
    let dialect = &*rig.dialect;
    let adapter = rig.adapter();
    let Some((control, token)) = rig.controlled(&*adapter) else {
        return;
    };
    let steps = rig.waits_for(&[Awaited::Interrupt, Awaited::FollowUp]);
    let (_, launched, id) = rig.launched(control, &token, 1, &steps);
    rig.goes_on_at(
        &id,
        2,
        "The session did not come to its wait for an interrupt",
    );
    if !rig.declaration.can(Capability::Interrupt) {
        refused(
            control.steer(&launched.reach, Steer::Interrupt, &token),
            "An interrupt",
        );
        rig.stop(control, &launched.reach, &token, &id);
        rig.nothing_but_a_stop_after(dialect, &id, 1, "An interrupt was refused");
        return;
    }
    control
        .steer(&launched.reach, Steer::Interrupt, &token)
        .unwrap_or_else(|error| {
            panic!(
                "An interrupt of a session that waits for one failed: {error}. Next: send the session an interrupt that the declaration names"
            )
        });
    let reached = rig.reached_at_least(&id, 2, "The interrupt");
    let sent = &reached[1];
    assert_eq!(
        dialect.takes(sent.what.as_bytes()),
        Some(Came::Interrupt),
        "The interrupt reached the harness as `{}`, which its dialect does not take as an interrupt. Next: send an interrupt as the dialect of the harness takes one",
        sent.what
    );
    rig.goes_on_at(
        &id,
        3,
        "The session did not take the interrupt at its wait for one, which ends its turn",
    );
    rig.runs(
        &id,
        "After an interrupt, which ends the turn and not the session",
    );
    if rig.declaration.can(Capability::FollowUp) {
        control
            .steer(
                &launched.reach,
                Steer::FollowUp(FOLLOW_UP.to_owned()),
                &token,
            )
            .unwrap_or_else(|error| {
                panic!(
                    "A follow-up after an interrupt failed: {error}. Next: leave a session that was interrupted open to its next turn"
                )
            });
        let reached = rig.reached_at_least(&id, 3, "The follow-up after the interrupt");
        let sent = &reached[2];
        assert_eq!(
            dialect.takes(sent.what.as_bytes()),
            Some(Came::FollowUp(FOLLOW_UP.to_owned())),
            "The follow-up {FOLLOW_UP:?} after the interrupt reached the harness as `{}`, which its dialect does not take as that follow-up. Next: send a follow-up after an interrupt as the dialect of the harness takes one",
            sent.what
        );
        rig.goes_on_at(
            &id,
            4,
            "After the interrupt, the session did not take a follow-up, which begins its next turn",
        );
        rig.runs(&id, "After the turn that followed an interrupt");
    }
    rig.stop(control, &launched.reach, &token, &id);
}

/// The answer to a permission and to a question reaches the harness as its dialect reads it.
///
/// The answer of the rule list to a hook goes back as the adapter's reply: at each point that the
/// declaration names, the dialect reads the reply to an answer that goes on, one that refuses
/// with a reason, one that holds with a reason, one that rewrites the input of a tool and one that
/// adds context, under the token of a tested version, as what the point can take of it (by the
/// declaration and by [`Point::most`]), and under no token as the answer that goes on. A hold
/// reads as a hold with its reason, or as a refusal with it where the harness's form of a hold at
/// that point is its refusal; and at [`Point::PermissionRequested`] also as going on, where the
/// harness's form of a hold is to ask the person, which grants nothing. A hold never reads as a
/// rewrite or as context, and a refusal reads as nothing but itself. Where the declaration says that the harness has hooks that
/// can block or rewrite, it names a point at which an answer can refuse, hold or rewrite what
/// passes, and a declaration of such hooks at no point fails.
///
/// The person's answer to a permission that the session asked for, and to a question of its
/// agent, goes to the running session through the control: it reaches the harness as a line of
/// the session where the declaration names it, and is refused with `Cannot`, with nothing sent,
/// where it does not. It is sent again while the control says `Gone` ([`answered`]). An answer to a
/// permission that the session did not ask for is sent once: it reaches the session, or is refused
/// with `Gone` and sends nothing. How the line of an answer reads is held by the tests of each
/// dialect that takes one, and each further action of the rules is added here with it (B28).
pub fn an_answer_reaches_the_harness_as_the_answer_it_expects(fixture: Fixture) {
    let rig = Rig::new("suite-answer", fixture);
    let dialect = &*rig.dialect;
    let adapter = rig.adapter();
    let declaration = adapter.declaration();
    let tested = declaration.tested(&rig.version).unwrap_or_else(|untested| {
        panic!("the first tested version of the declaration gave no token: {untested:?}")
    });
    let rule: RuleName = "suite-refuses"
        .parse()
        .unwrap_or_else(|error| panic!("suite-refuses is the name of a rule: {error:?}"));
    let refusal = Answer {
        go: Go::Refused {
            by: rule,
            reason: REFUSAL.to_owned(),
        },
        ..Answer::go_on()
    };
    let hold = Answer {
        go: Go::Held {
            by: "suite-holds"
                .parse()
                .unwrap_or_else(|error| panic!("suite-holds is the name of a rule: {error:?}")),
            reason: HOLD.to_owned(),
            item: None,
        },
        ..Answer::go_on()
    };
    let context = Answer {
        context: vec![CONTEXT.to_owned()],
        ..Answer::go_on()
    };
    let rewrite = Answer {
        rewritten: Some(
            RawValue::from_string(REWRITE.to_owned())
                .unwrap_or_else(|error| panic!("the rewrite of the suite is JSON: {error}")),
        ),
        ..Answer::go_on()
    };
    if declaration.can(Capability::BlockingHooks) {
        let blocking = declaration.points.iter().any(|(point, can)| {
            let can = can.and(point.most());
            can.refuse || can.hold || can.rewrite
        });
        assert!(
            blocking,
            "The declaration says that the harness has hooks that can block or rewrite, and names no point at which an answer can refuse, hold or rewrite what passes: {:?}. Next: name in Declaration::points each point whose hook waits for its answer, with what an answer can do there",
            declaration.points
        );
    }
    for (point, can) in &declaration.points {
        let can = can.and(point.most());
        let or_on = |taken: bool, verdicts: Vec<Verdict>| {
            if taken { verdicts } else { vec![Verdict::GoOn] }
        };
        let mut held = vec![
            Verdict::Held(HOLD.to_owned()),
            Verdict::Refused(HOLD.to_owned()),
        ];
        if *point == Point::PermissionRequested {
            held.push(Verdict::GoOn);
        }
        let answers = [
            (
                "an answer that goes on",
                Answer::go_on(),
                vec![Verdict::GoOn],
            ),
            (
                "a refusal",
                refusal.clone(),
                or_on(can.refuse, vec![Verdict::Refused(REFUSAL.to_owned())]),
            ),
            ("a hold", hold.clone(), or_on(can.hold, held)),
            (
                "a rewrite",
                rewrite.clone(),
                or_on(can.rewrite, vec![Verdict::Rewritten(REWRITE.to_owned())]),
            ),
            (
                "context",
                context.clone(),
                or_on(
                    can.add_context,
                    vec![Verdict::Context(vec![CONTEXT.to_owned()])],
                ),
            ),
        ];
        for (what, answer, expected) in answers {
            for (token, expected, under) in [
                (
                    Some(&tested),
                    expected,
                    "under the token of a tested version",
                ),
                (None, vec![Verdict::GoOn], "under no token"),
            ] {
                let reply = adapter.reply(*point, &answer, token);
                for surface in [Surface::HookHttp, Surface::HookCommand] {
                    let read = dialect.reads(surface, &reply);
                    assert!(
                        expected.contains(&read),
                        "The reply to {what} at {point:?}, {under}, reads in the dialect of the harness on {surface:?} as {read:?}, where the point can take {can:?} of it and the harness reads it as one of {expected:?}. Next: give in Adapter::reply what the point can take of the answer, in the harness's own form"
                    );
                }
            }
        }
    }
    let Some((control, token)) = rig.controlled(&*adapter) else {
        return;
    };
    let steps = [
        Step::Start { resumed_from: None },
        rig.begins(),
        Step::Permission {
            id: "ask-1".to_owned(),
            tool: "Bash".to_owned(),
            input: "git push".to_owned(),
        },
        Step::Question {
            id: "question-1".to_owned(),
            text: "Which branch?".to_owned(),
        },
        Step::Await(Awaited::Stop),
        Step::End { exit: 0 },
    ];
    let (_, launched, id) = rig.launched(control, &token, 1, &steps);
    rig.goes_on_at(
        &id,
        4,
        "The session did not come to its wait for the stop after it asked for a permission and asked a question",
    );
    let answers = [
        Steer::AnswerPermission {
            request: external("ask-1"),
            verdict: PermissionVerdict::Allow,
        },
        Steer::AnswerQuestion {
            question: external("question-1"),
            text: "main".to_owned(),
        },
    ];
    let mut sent = 1;
    for answer in answers {
        let what = format!("{answer:?}");
        if declaration.can(answer.needs()) {
            answered(WAIT, || {
                control.steer(&launched.reach, answer.clone(), &token)
            })
            .unwrap_or_else(|error| {
                panic!(
                    "{what}, which the declaration names, failed: {error}. Next: send the answer to the session that asked"
                )
            });
            sent += 1;
            rig.reached_at_least(&id, sent, &what);
        } else {
            refused(control.steer(&launched.reach, answer, &token), &what);
        }
    }
    // An answer to what no session asked is sent once, and where it is refused, it sent nothing.
    let unasked = Steer::AnswerPermission {
        request: external("ask-2"),
        verdict: PermissionVerdict::Allow,
    };
    if declaration.can(unasked.needs()) {
        match control.steer(&launched.reach, unasked, &token) {
            Ok(()) => {
                sent += 1;
                rig.reached_at_least(&id, sent, "An answer to what the session did not ask");
            }
            Err(ControlError::Gone) => {}
            Err(error) => panic!(
                "An answer to a permission that the session did not ask for failed: {error}. Next: send it to the session, or refuse it with ControlError::Gone"
            ),
        }
    }
    rig.stop(control, &launched.reach, &token, &id);
    rig.nothing_but_a_stop_after(
        dialect,
        &id,
        sent,
        "An answer that the declaration does not name, or that no session asked for, was refused",
    );
}

/// Sends an answer to what a session did ask, and again after each pause while the control says
/// that nothing waits for it ([`ControlError::Gone`]), for up to `wait`: a control that learns of a
/// request from the stream of its session may read it after the session went on. What the control
/// said last.
fn answered(
    wait: Duration,
    mut send: impl FnMut() -> Result<(), ControlError>,
) -> Result<(), ControlError> {
    until(wait, LOOKED_AGAIN, || match send() {
        Err(ControlError::Gone) => None,
        said => Some(said),
    })
    .unwrap_or(Err(ControlError::Gone))
}

/// After a stop the process of the session has ended, and no process of the installed harness is
/// left.
///
/// A session that waits for its stop ends with its script, and one stopped where it waits for
/// something else ends at once, while a session beside it runs on: after each stop through the
/// control, the process of the session ended and its line under `running/` is gone. A session of
/// the installed harness in a folder has no hook, so it starts no process of its own: that a
/// command hook ends with its session is held by the tests of the program, and that a stop ends
/// the whole tree of processes of a real harness on each system by the block that launches one
/// (B32).
pub fn a_stop_leaves_no_process_on_this_system(fixture: Fixture) {
    let rig = Rig::new("suite-stop", fixture);
    let adapter = rig.adapter();
    let Some((control, token)) = rig.controlled(&*adapter) else {
        return;
    };
    let steps = rig.waits_for(&[]);
    let (_, waiting, waiting_id) = rig.launched(control, &token, 1, &steps);
    let (_, busy, busy_id) = rig.launched(control, &token, 2, &rig.waits_for(&[Awaited::FollowUp]));
    rig.goes_on_at(
        &waiting_id,
        2,
        "The session did not come to its wait for a stop",
    );
    rig.goes_on_at(
        &busy_id,
        2,
        "The session did not come to its wait for a follow-up",
    );
    rig.runs(&waiting_id, "After its launch");
    rig.runs(&busy_id, "After its launch");
    rig.stop(control, &waiting.reach, &token, &waiting_id);
    rig.goes_on_at(
        &waiting_id,
        end_of(&steps),
        "The session that was stopped at its wait for a stop did not end with its script",
    );
    rig.runs(&busy_id, "After the stop of another session");
    rig.stop(control, &busy.reach, &token, &busy_id);
    rig.goes_on_at(
        &busy_id,
        2,
        "The session that was stopped at its wait for a follow-up did not end at once",
    );
    let running = rig.folder.running();
    assert!(
        running.is_empty(),
        "After the stops of its sessions the installed harness has the processes {running:?}. Next: end every process of a session in Control::stop"
    );
}

/// A session that is taken up again says what it says under the id of the session before.
///
/// The session is stopped at the first of two waits for a stop: it takes the stop, goes on to the
/// second wait, and ends there as its input ends. A resume through the control starts the harness
/// with the flags that its dialect reads as a resume of that session under its own id, and the
/// process that takes it up goes on under that id where the stop left it, at the second wait, so
/// that a stop then plays the script to its end. A process that played the session again from its
/// start would end at the second wait instead. Where the declaration names a fork, a fork of the
/// session starts under the id that Hive gave its launch, with the flags of a fork of the session.
/// A carry-over that the declaration does not name is refused with `Cannot`, and nothing of it
/// reaches the harness.
pub fn a_resumed_session_goes_on_under_its_id(fixture: Fixture) {
    let rig = Rig::new("suite-resume", fixture);
    let dialect = &*rig.dialect;
    let adapter = rig.adapter();
    let Some((control, token)) = rig.controlled(&*adapter) else {
        return;
    };
    let steps = rig.waits_for(&[Awaited::Stop, Awaited::Stop]);
    let (launch, launched, id) = rig.launched(control, &token, 1, &steps);
    rig.goes_on_at(
        &id,
        2,
        "The session did not come to its first wait for a stop",
    );
    rig.stop(control, &launched.reach, &token, &id);
    rig.goes_on_at(
        &id,
        3,
        "The session that was stopped at its first wait for a stop did not take it and end at its second wait",
    );
    let before = rig.reached(&id).len();
    let resume = CarryOver::Resume {
        launch,
        from: launched.harness_id.clone(),
        fork: false,
    };
    if rig.declaration.can(Capability::Resume) {
        let resumed = control
            .carry(resume, &token, Arc::new(Kept::default()))
            .unwrap_or_else(|error| {
                panic!(
                    "The resume of a session that ended failed: {error}. Next: start the harness with the flags of a resume in Control::carry"
                )
            });
        assert_eq!(
            resumed.harness_id, launched.harness_id,
            "The resume started the session under another id. Next: resume a session under the harness's id of the session that it takes up"
        );
        let reached = rig.reached(&id);
        let Some(start) = reached.get(before) else {
            panic!(
                "The resume did not reach the harness for the session {id}: its journal holds {reached:?}"
            );
        };
        let started = dialect.started(&flags_of(&start.what)).unwrap_or_else(|why| {
            panic!(
                "The resume started the harness with `{}`, which its dialect does not read: {why}. Next: start the harness with the flags of its dialect",
                start.what
            )
        });
        assert!(
            started.goes_on() && started.id().as_deref() == Ok(id.as_str()),
            "The resume started the harness with `{}`, which its dialect reads as {started:?}, and not as the session {id} taken up again. Next: give the harness the flags of a resume of the session in Control::carry",
            start.what
        );
        rig.runs(&id, "After its resume");
        rig.stop(control, &resumed.reach, &token, &id);
        rig.goes_on_at(
            &id,
            end_of(&steps),
            "The resumed session did not go on at its second wait for a stop, where the stop before left it, and play its script to its end: a process that took it up from its start ends at that wait",
        );
    } else {
        refused(
            control.carry(resume, &token, Arc::new(Kept::default())),
            "A resume",
        );
        assert_eq!(
            rig.reached(&id).len(),
            before,
            "A resume was refused, and still reached the harness. Next: send nothing of a call that is refused"
        );
    }
    let (session, fork_id) = session_of(2);
    rig.folder.script(rig.script(&fork_id, &steps));
    let fork = CarryOver::Resume {
        launch: rig.launch(session),
        from: launched.harness_id.clone(),
        fork: true,
    };
    if !rig.declaration.can(Capability::Fork) {
        refused(
            control.carry(fork, &token, Arc::new(Kept::default())),
            "A fork",
        );
        let reached = rig.reached(&fork_id);
        assert!(
            reached.is_empty(),
            "A fork was refused, and still reached the harness as {reached:?}. Next: send nothing of a call that is refused"
        );
        return;
    }
    let forked = control
        .carry(fork, &token, Arc::new(Kept::default()))
        .unwrap_or_else(|error| {
            panic!(
                "The fork of a session failed: {error}. Next: start the harness with the flags of a fork in Control::carry"
            )
        });
    assert_eq!(
        forked.harness_id.reported().as_ref(),
        fork_id.as_str(),
        "The fork started under another id than the one that Hive gave its launch. Next: start a fork under the id of its launch"
    );
    let reached = rig.reached(&fork_id);
    let [start] = reached.as_slice() else {
        panic!(
            "The fork reached the harness for the session {fork_id} as {reached:?}, where it was to be one start. Next: start one process of the harness for a fork in Control::carry"
        );
    };
    let started = dialect.started(&flags_of(&start.what)).unwrap_or_else(|why| {
        panic!(
            "The fork started the harness with `{}`, which its dialect does not read: {why}. Next: start the harness with the flags of its dialect",
            start.what
        )
    });
    assert!(
        started.fork
            && started.resume.as_deref() == Some(id.as_str())
            && started.id().as_deref() == Ok(fork_id.as_str()),
        "The fork started the harness with `{}`, which its dialect reads as {started:?}, and not as a fork of the session {id} under {fork_id}. Next: give the harness the flags of a fork in Control::carry",
        start.what
    );
    rig.runs(&fork_id, "After its fork");
    rig.stop(control, &forked.reach, &token, &fork_id);
}

/// A new adapter reattaches to a session that still runs, sends nothing as it does, and steers and
/// stops the session where it is.
///
/// A session is launched by one adapter, which then goes, as a daemon goes that ends while its
/// sessions run on, and the reach of the session is kept as its text, as a daemon keeps it on the
/// node. A new adapter of the same installed harness takes the session up again from that text:
/// nothing reaches the harness, the process runs on as it was, and the sink of the new adapter
/// takes no start of the session, which came before. The new adapter steers the session where it
/// is, at its wait for a follow-up, where the harness takes one, and stops it, and no process is
/// left. What the sink takes after a reattach, all that the session says from there on, is held
/// by B32: the control of the kit's adapter gives its sink nothing, as the installed harness in a
/// folder reads the stream and gives it to no adapter. The new adapter is held to the fixture as the
/// first one is, by `Rig::controlled`: where the first adapter controls, a new one that gives no
/// control fails the test there, naming `Fixture::controls`.
pub fn a_session_that_outlived_its_parent_is_taken_up_again(fixture: Fixture) {
    let rig = Rig::new("suite-outlived", fixture);
    let dialect = &*rig.dialect;
    let steps = rig.waits_for(&[Awaited::FollowUp]);
    let (kept, id) = {
        let first = rig.adapter();
        let Some((control, token)) = rig.controlled(&*first) else {
            return;
        };
        let (_, launched, id) = rig.launched(control, &token, 1, &steps);
        rig.goes_on_at(
            &id,
            2,
            "The session did not come to its wait for a follow-up",
        );
        (launched.reach.as_str().to_owned(), id)
    };
    let second = rig.adapter();
    if let Some((control, token)) = rig.controlled(&*second) {
        let before = rig.reached(&id);
        let running = rig.folder.running();
        let sink = Arc::new(Kept::default());
        let reach = Reach::new(kept);
        control
            .reattach(&reach, sink.clone())
            .unwrap_or_else(|error| {
                panic!(
                    "A new adapter did not take up again a session that runs: {error}. Next: take a session up again from the text of its reach in Control::reattach"
                )
            });
        assert_eq!(
            rig.folder.running(),
            running,
            "Taking the session up again changed its process. Next: take a session up again without a change to it"
        );
        let mut sent = before.len();
        if rig.declaration.can(Capability::FollowUp) {
            control
                .steer(&reach, Steer::FollowUp(FOLLOW_UP.to_owned()), &token)
                .unwrap_or_else(|error| {
                    panic!(
                        "A follow-up through the new adapter failed: {error}. Next: steer a session that was taken up again as one that was launched"
                    )
                });
            let reached = rig.reached_at_least(&id, sent + 1, "The follow-up of the new adapter");
            assert_eq!(
                dialect.takes(reached[sent].what.as_bytes()),
                Some(Came::FollowUp(FOLLOW_UP.to_owned())),
                "After the session was taken up again, the harness was reached with `{}` where the follow-up was to come. Next: send nothing as a session is taken up again",
                reached[sent].what
            );
            sent += 1;
            rig.goes_on_at(
                &id,
                3,
                "The session that the new adapter steered did not take the follow-up at its wait, where it was",
            );
        }
        rig.stop(control, &reach, &token, &id);
        rig.nothing_but_a_stop_after(
            dialect,
            &id,
            sent,
            "The session was taken up again and stopped",
        );
        let starts: Vec<Observed> = sink
            .taken()
            .into_iter()
            .filter(|observed| {
                observed
                    .events
                    .iter()
                    .any(|event| event.data.name() == <session::Started as Kind>::NAME)
            })
            .collect();
        assert!(
            starts.is_empty(),
            "The sink of the new adapter took the start of the session, which came before the session was taken up again: {starts:?}. Next: observe a session that is taken up again from where it is"
        );
    }
}

/// What the dialect of the fixture says of a script, played on the engine in this process on the
/// surfaces of the suite: each thing said with the count of its step, in order. Each thing that
/// waits for an answer gets this one, and each wait what it waits for.
fn spoken(dialect: Box<dyn Dialect>, script: Script, answer: &[u8]) -> Vec<(u64, Emitted)> {
    let turns = script.steps.len().saturating_mul(3).saturating_add(3);
    let mut engine = Engine::new(script, dialect, Surfaces(SPOKEN.to_vec()));
    let mut said = Vec::new();
    for _ in 0..turns {
        let count = engine.next_count();
        match engine.step() {
            Next::Say(emitted) => {
                for one in emitted {
                    if one.answered {
                        engine.answered(one.surface, answer);
                    }
                    said.push((count, one));
                }
            }
            Next::Wait(awaited) => engine.came(match awaited {
                Awaited::FollowUp => Came::FollowUp(FOLLOW_UP.to_owned()),
                Awaited::Interrupt => Came::Interrupt,
                Awaited::Workers => Came::WorkersEnded,
                Awaited::Stop => Came::Stop,
                Awaited::Answer => panic!("the scripts of the suite play no wait for an answer"),
            }),
            Next::Done(_) => return said,
        }
    }
    panic!("the script of the suite did not end within {turns} turns of its engine")
}

/// What one thing said gave, with the count of its step and its surface.
type Gave = (u64, Surface, Observed);

/// Each thing said, observed by the adapter in a world where Hive launched nothing: each as one
/// input of its source, and each line of the transcript as the next part of one import, which
/// goes on from where the part before left it. It gives what each gave, with the count of its
/// step and its surface.
fn observed_each(adapter: &dyn Adapter, said: &[(u64, Emitted)], known: &dyn Known) -> Vec<Gave> {
    let clock = SimulatedClock::new(start());
    let entropy = SeededEntropy::new(7);
    let cx = Cx::new(node(), &clock, &entropy, known);
    let mut resume: Option<Resume> = None;
    let mut observed = Vec::new();
    for (count, one) in said {
        let source = one.surface.source();
        let input = match (&resume, one.surface) {
            (Some(resume), Surface::Transcript) => Input::resumed(&source, &one.bytes, resume),
            _ => Input::new(&source, &one.bytes),
        };
        let taken = adapter.observe(input, &cx).unwrap_or_else(|error| {
            panic!(
                "The adapter did not observe what its harness said of the step {count} of the script of the suite on {:?}: {error}. Next: observe every input of each source of the harness",
                one.surface
            )
        });
        if one.surface == Surface::Transcript {
            resume.clone_from(&taken.resume);
        }
        observed.push((*count, one.surface, taken));
    }
    observed
}

/// The script of the suite as the adapter of the fixture observes it: the script reports the first
/// version that the declaration was tested against, and plays through the dialect of the fixture
/// with the reply of the adapter to an answer that goes on, under the token of that version. It
/// gives the declaration, the script, and for each world what each thing said gave, with the count
/// of its step and its surface. The adapter is made for a harness kept in memory, which these tests never
/// control.
fn observed_suite<const N: usize>(
    fixture: Fixture,
    worlds: [Nothing; N],
) -> (Declaration, Script, [Vec<Gave>; N]) {
    let Fixture {
        dialect,
        adapter: make,
        ..
    } = fixture;
    let install: Arc<dyn Install> = Arc::new(Memory::waiting());
    let adapter = make(install);
    let declaration = adapter.declaration().clone();
    let version = first_tested(&declaration);
    let mut script = suite_script(&Take::new(Some(version.clone()), BY_HAND.to_owned()));
    declaration.harness.as_str().clone_into(&mut script.harness);
    let tested = declaration.tested(&version).ok();
    let answer = adapter.reply(Point::ToolAboutToRun, &Answer::go_on(), tested.as_ref());
    let said = spoken(dialect, script.clone(), &answer);
    let observed = worlds.map(|known| observed_each(&*adapter, &said, &known));
    (declaration, script, observed)
}

/// The places of the tree that the sources put one session or one agent at, each with the names
/// of the sources that put it there.
type Places<K> = BTreeMap<K, BTreeSet<String>>;

/// The script of the suite, observed through each source alone, gives the tree that all sources
/// together give, wherever that source states the tree: the sources put each session in one run
/// under one agent, and each agent in one run, and a worker in the run of the agent that started
/// it.
pub fn the_sources_agree_on_the_tree(fixture: Fixture) {
    let (_, _, [observed]) = observed_suite(fixture, [Nothing::with_account()]);
    let mut sessions: BTreeMap<SessionId, Places<(RunId, AgentId)>> = BTreeMap::new();
    let mut agents: BTreeMap<AgentId, Places<RunId>> = BTreeMap::new();
    for (_, surface, observed) in &observed {
        let source = surface.source().as_str().to_owned();
        for event in &observed.events {
            let (Some(run), Some(agent)) = (event.run, event.agent) else {
                continue;
            };
            agents
                .entry(agent)
                .or_default()
                .entry(run)
                .or_default()
                .insert(source.clone());
            if let Some(session) = event.session {
                sessions
                    .entry(session)
                    .or_default()
                    .entry((run, agent))
                    .or_default()
                    .insert(source.clone());
            }
        }
    }
    assert!(
        !sessions.is_empty(),
        "No source gave an event of a session of the script of the suite. Next: observe the sources that the harness has"
    );
    for (session, places) in &sessions {
        assert_eq!(
            places.len(),
            1,
            "The sources put the session {session} at {} places of the tree, each a run and an agent with the sources that put it there: {places:?}. Next: derive the tree of a session from what each source states of it, alike in every source",
            places.len()
        );
    }
    for (agent, runs) in &agents {
        assert_eq!(
            runs.len(),
            1,
            "The sources put the agent {agent} in {} runs, each with the sources that put it there: {runs:?}. Next: derive the run of an agent alike in every source",
            runs.len()
        );
    }
    for (_, _, observed) in &observed {
        for event in &observed.events {
            if let Data::AgentStarted(started) = &event.data
                && let (Some(parent), Some(run)) = (started.parent, event.run)
            {
                let theirs: Vec<RunId> = agents
                    .get(&parent)
                    .map(|runs| runs.keys().copied().collect())
                    .unwrap_or_default();
                assert!(
                    theirs.contains(&run),
                    "A worker of the agent {parent} started in the run {run}, and the sources put that agent in the runs {theirs:?}. Next: hang a worker in the run of the agent that started it"
                );
            }
        }
    }
}

/// Whether an event holds a limit, for the events of one kind.
type HoldsLimit = fn(&Data) -> bool;

/// Every step of the script of the suite gives an event, or is named as skipped, from the surfaces
/// that state it.
///
/// A source that states a step whose event another source writes gives nothing of it, as the
/// contract of an adapter says (`an_unkeyed_kind_comes_only_from_its_declared_source`), so a step
/// is held to give, from all the surfaces that state it, at least one event or one reading named
/// as skipped: no step that the harness states is lost without a word. Each source reads each
/// thing said on it without an error.
///
/// Where the declaration says that the harness reports its limits, it names the source that writes
/// them: a limit of the account, or a status that holds the readings of them. The limit of the
/// script, which the dialect states on that source, gives an event of that kind there. What
/// another source states of a limit is that writer's, and is named as skipped. Hive knows the
/// account of the session, as of one that it launched, so that a harness which names none beside
/// its limits has one. Where Hive knows none, the limit is read without an error, and is an event
/// of the harness's own account or named as skipped.
///
/// Where the declaration says that the harness has a structured event stream, and the dialect
/// says the script on the stream, the stream gives at least one event of it: a skip counts as a
/// word on its step, so a stream that names all that it reads as skipped would pass otherwise.
pub fn every_step_of_the_script_gives_an_event_or_a_skip(fixture: Fixture) {
    let worlds = [Nothing::with_account(), Nothing { account: None }];
    let (declaration, script, [observed, unplaced]) = observed_suite(fixture, worlds);
    let step_of = |count: u64| {
        usize::try_from(count)
            .ok()
            .and_then(|at| script.steps.get(at))
            .map(|timed| &timed.step)
    };
    let homes: Vec<(&Source, HoldsLimit)> = [
        (
            KindName::of::<Limit>(),
            (|data| data.name() == <Limit as Kind>::NAME) as HoldsLimit,
        ),
        (
            KindName::of::<session::StatusRead>(),
            |data| matches!(data, Data::SessionStatusRead(status) if !status.limits.is_empty()),
        ),
    ]
    .into_iter()
    .filter_map(|(kind, holds)| Some((declaration.writers.unkeyed.get(&kind)?, holds)))
    .collect();
    let mut stated: BTreeMap<u64, (BTreeSet<Surface>, usize)> = BTreeMap::new();
    let mut without: BTreeMap<u64, usize> = BTreeMap::new();
    for (count, _, observed) in &unplaced {
        *without.entry(*count).or_default() += observed.events.len() + observed.skipped.len();
    }
    let mut limits = (0, 0);
    let mut streamed = (0, 0);
    for (count, surface, observed) in &observed {
        let (surfaces, given) = stated.entry(*count).or_default();
        surfaces.insert(*surface);
        *given += observed.events.len() + observed.skipped.len();
        if *surface == Surface::Stream {
            streamed.0 += 1;
            streamed.1 += observed.events.len();
        }
        let written: Vec<HoldsLimit> = homes
            .iter()
            .filter(|(writer, _)| **writer == surface.source())
            .map(|(_, holds)| *holds)
            .collect();
        if matches!(step_of(*count), Some(Step::Limit { .. })) && !written.is_empty() {
            limits.0 += 1;
            limits.1 += observed
                .events
                .iter()
                .filter(|event| written.iter().any(|holds| holds(&event.data)))
                .count();
        }
    }
    assert!(
        !stated.is_empty(),
        "The dialect of the harness said nothing of the script of the suite. Next: give the fixture the dialect of the harness of the adapter"
    );
    let lost: Vec<String> = stated
        .iter()
        .filter(|(count, (_, given))| *given == 0 || without.get(count) == Some(&0))
        .map(|(count, (surfaces, _))| {
            format!("the step {count}, {:?}, on {surfaces:?}", step_of(*count))
        })
        .collect();
    assert!(
        lost.is_empty(),
        "Of {}, the surfaces that state it gave no event and named nothing as skipped, so it is lost without a word. Next: write the event of each step from the source that the declaration names for it, or name the reading in Observed::skipped",
        lost.join("; and of ")
    );
    assert!(
        !declaration.can(Capability::ReportsLimits) || !homes.is_empty(),
        "The declaration says that the harness reports its limits, and names no source that writes a limit of the account or a status that holds one. Next: name the one source of it in Writers::unkeyed"
    );
    if declaration.can(Capability::ReportsLimits) && limits.0 > 0 {
        assert!(
            limits.1 > 0,
            "The declaration says that the harness reports its limits, and the limit of the script of the suite, which its dialect states on {} surfaces of the source that the declaration names as its writer, gave no event of a limit. Next: write the limit from the source that the declaration names for it",
            limits.0
        );
    }
    if declaration.can(Capability::EventStream) && streamed.0 > 0 {
        assert!(
            streamed.1 > 0,
            "The declaration says that the harness has a structured event stream, and the {} things that its dialect said of the script of the suite on the stream gave no event. Next: write the events of the steps that the stream states from the stream, and name as skipped only what it cannot read",
            streamed.0
        );
    }
}

#[cfg(test)]
mod tests {
    use hive_adapter::{ObserveError, Skipped};

    use super::*;
    use crate::fake::adapter::{NativeAdapter, declaration, kit_harness};
    use crate::fake::native::Native;

    /// The fixture of the kit: the native dialect, and its adapter, which controls the installed
    /// harness, as the fixture says.
    fn fixture() -> Fixture {
        Fixture::new(
            Box::new(Native),
            Box::new(|install: Arc<dyn Install>| -> Arc<dyn Adapter> {
                Arc::new(NativeAdapter::controlling(kit_harness(), install))
            }),
            true,
        )
    }

    crate::harness_suite!(fixture);

    /// An answer to what a session did ask is sent again while the control says that nothing waits
    /// for it, and once the control took it no more; one that is still gone at the end of the wait
    /// is gone, and any other error is given at once.
    #[test]
    fn an_answer_is_sent_again_while_its_request_is_gone_and_for_no_longer_than_the_wait() {
        let mut sent = 0;
        let taken = answered(WAIT, || {
            sent += 1;
            if sent < 3 {
                Err(ControlError::Gone)
            } else {
                Ok(())
            }
        });
        assert!(taken.is_ok(), "{taken:?}");
        assert_eq!(sent, 3, "an answer was not sent until the control took it");
        let gone = answered(Duration::ZERO, || Err(ControlError::Gone));
        assert!(matches!(gone, Err(ControlError::Gone)), "{gone:?}");
        let mut sent = 0;
        let cannot = answered(WAIT, || {
            sent += 1;
            Err(ControlError::Cannot)
        });
        assert!(matches!(cannot, Err(ControlError::Cannot)), "{cannot:?}");
        assert_eq!(sent, 1, "an answer that was refused was sent again");
    }

    /// How often each answer to a permission was sent, by the id of its request.
    type Sent = Arc<Mutex<BTreeMap<String, usize>>>;

    /// The adapter of the kit, whose control learns late what a session asks, as one that reads it
    /// from the stream does: it says that nothing waits for the answer to the request of the
    /// session the first two times, and of a request that no session made each time.
    struct Late {
        native: NativeAdapter,
        sent: Sent,
    }

    impl Adapter for Late {
        fn declaration(&self) -> &Declaration {
            self.native.declaration()
        }

        fn observe(&self, input: Input<'_>, cx: &Cx<'_>) -> Result<Observed, ObserveError> {
            self.native.observe(input, cx)
        }

        fn reply(&self, point: Point, answer: &Answer, tested: Option<&Tested>) -> Vec<u8> {
            self.native.reply(point, answer, tested)
        }

        fn control(&self) -> Option<&dyn Control> {
            Some(self)
        }
    }

    impl Late {
        /// The control of the adapter of the kit.
        fn kit(&self) -> &dyn Control {
            self.native
                .control()
                .expect("the adapter of the kit controls")
        }
    }

    impl Control for Late {
        fn installed(&self) -> Result<Tested, ControlError> {
            self.kit().installed()
        }

        fn launch(
            &self,
            launch: Launch,
            tested: &Tested,
            sink: Arc<dyn Sink>,
        ) -> Result<Launched, ControlError> {
            self.kit().launch(launch, tested, sink)
        }

        fn steer(&self, reach: &Reach, steer: Steer, tested: &Tested) -> Result<(), ControlError> {
            if let Steer::AnswerPermission { request, .. } = &steer {
                let mut sent = self.sent.lock().unwrap_or_else(PoisonError::into_inner);
                let times = sent.entry(request.reported().into_owned()).or_default();
                *times += 1;
                if request.reported() != "ask-1" || *times < 3 {
                    return Err(ControlError::Gone);
                }
            }
            self.kit().steer(reach, steer, tested)
        }

        fn carry(
            &self,
            carry: CarryOver,
            tested: &Tested,
            sink: Arc<dyn Sink>,
        ) -> Result<Launched, ControlError> {
            self.kit().carry(carry, tested, sink)
        }

        fn stop(&self, reach: &Reach, tested: &Tested) -> Result<(), ControlError> {
            self.kit().stop(reach, tested)
        }

        fn reattach(&self, reach: &Reach, sink: Arc<dyn Sink>) -> Result<(), ControlError> {
            self.kit().reattach(reach, sink)
        }
    }

    /// The test of an answer passes for a control that learns late what a session asks. It sends
    /// the answer to what the session asked until the control takes it, and an answer to what no
    /// session asked once.
    #[test]
    fn only_an_answer_to_what_a_session_asked_is_sent_again() {
        let sent = Sent::default();
        let kept = Arc::clone(&sent);
        super::an_answer_reaches_the_harness_as_the_answer_it_expects(Fixture::new(
            Box::new(Native),
            Box::new(move |install: Arc<dyn Install>| -> Arc<dyn Adapter> {
                Arc::new(Late {
                    native: NativeAdapter::controlling(kit_harness(), install),
                    sent: Arc::clone(&kept),
                })
            }),
            true,
        ));
        let sent = sent.lock().unwrap_or_else(PoisonError::into_inner);
        assert_eq!(
            *sent,
            BTreeMap::from([("ask-1".to_owned(), 3), ("ask-2".to_owned(), 1)]),
            "how often the test of an answer sent each answer"
        );
    }

    /// A fixture of the native dialect whose adapter only observes, which says that the adapter
    /// controls, or that it only observes.
    fn observing(controls: bool) -> Fixture {
        Fixture::new(
            Box::new(Native),
            Box::new(|_: Arc<dyn Install>| -> Arc<dyn Adapter> {
                Arc::new(NativeAdapter::observing(kit_harness()))
            }),
            controls,
        )
    }

    /// The installed harness, whose starts give no brief: each sends the brief that its flags hold
    /// as the first prompt of the session, as the launch of a harness does whose session takes it
    /// there.
    struct Prompting {
        install: Arc<dyn Install>,
        /// The prompts that it sends for the brief: the brief, once, where it is right.
        sent: fn(String) -> Vec<String>,
        comes: Comes,
        /// The sessions with a prompt that waits for their stop, each with its line.
        late: Mutex<Vec<(String, String)>>,
    }

    /// When the prompts of a launch are in the journal of the harness.
    #[derive(Clone, Copy, Debug)]
    enum Comes {
        /// As the harness reads them, while the launch returns.
        AsItReads,
        /// Before the launch returns.
        BeforeTheLaunchReturns,
        /// The first as the harness reads it, and each other one as the session is stopped.
        WithTheStop,
    }

    /// A stand-in that sends the brief once.
    fn prompting(install: Arc<dyn Install>) -> Prompting {
        Prompting {
            install,
            sent: |brief| vec![brief],
            comes: Comes::AsItReads,
            late: Mutex::default(),
        }
    }

    impl StandIn for Prompting {
        fn install(&self, version: Option<HarnessVersion>) {
            self.install.install(version);
        }

        fn reached(&self) -> Vec<String> {
            self.install.reached()
        }

        fn running(&self) -> Vec<String> {
            self.install.running()
        }
    }

    impl Install for Prompting {
        fn script(&self, script: Script) {
            self.install.script(script);
        }

        fn folder(&self) -> Option<&std::path::Path> {
            self.install.folder()
        }

        fn version(&self) -> std::io::Result<Option<String>> {
            self.install.version()
        }

        fn start(&self, flags: &[String]) -> std::io::Result<Reached> {
            let mut started = Native.started(flags).map_err(std::io::Error::other)?;
            let brief = started.prompt.take();
            let reached = self.install.start(&crate::fake::native::flags(&started))?;
            let session = &reached.session;
            let mut lines: Vec<String> = brief
                .map(self.sent)
                .into_iter()
                .flatten()
                .map(|prompt| crate::fake::native::input_of(&Came::FollowUp(prompt)))
                .collect();
            if matches!(self.comes, Comes::WithTheStop) {
                let late = lines.drain(1..).map(|line| (session.clone(), line));
                self.late
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .extend(late);
            }
            let before = self.install.reached().len();
            for line in &lines {
                self.install.send(session, line)?;
            }
            if matches!(self.comes, Comes::BeforeTheLaunchReturns) {
                until(WAIT, LOOKED_AGAIN, || {
                    (self.install.reached().len() >= before + lines.len()).then_some(())
                })
                .ok_or_else(|| std::io::Error::other("the harness did not read its prompts"))?;
            }
            Ok(reached)
        }

        fn send(&self, session: &str, line: &str) -> std::io::Result<()> {
            self.install.send(session, line)
        }

        fn end(&self, session: &str) -> std::io::Result<()> {
            let late =
                std::mem::take(&mut *self.late.lock().unwrap_or_else(PoisonError::into_inner));
            for (to, line) in late {
                self.install.send(&to, &line)?;
            }
            self.install.end(session)
        }

        fn runs(&self, session: &str) -> bool {
            self.install.runs(session)
        }
    }

    /// The suite for an adapter whose sessions take the brief of a launch as their first prompt,
    /// under a fixture that says so.
    mod an_adapter_whose_sessions_take_the_brief_as_their_first_prompt {
        use super::*;

        fn fixture() -> Fixture {
            Fixture::new(
                Box::new(Native),
                Box::new(|install: Arc<dyn Install>| -> Arc<dyn Adapter> {
                    Arc::new(NativeAdapter::controlling(
                        kit_harness(),
                        Arc::new(prompting(install)),
                    ))
                }),
                true,
            )
            .speaking(NATIVE, Brief::FirstPrompt)
        }

        crate::harness_suite!(fixture);
    }

    /// An adapter whose launch gives the brief as the harness does not take it fails the test of a
    /// launch, in both directions.
    #[test]
    fn a_brief_given_otherwise_than_the_fixture_says_fails_the_test_of_a_launch() {
        let as_a_flag = failure(
            super::a_launch_starts_the_program_with_the_flags_of_its_harness,
            fixture().speaking(NATIVE, Brief::FirstPrompt),
        );
        // A prompt that is there before the test looks at the start hides nothing of the start.
        let [as_a_prompt, as_a_prompt_at_once] = [Comes::AsItReads, Comes::BeforeTheLaunchReturns]
            .map(|comes| {
                failure(
                    super::a_launch_starts_the_program_with_the_flags_of_its_harness,
                    Fixture::new(
                        Box::new(Native),
                        Box::new(move |install: Arc<dyn Install>| -> Arc<dyn Adapter> {
                            Arc::new(NativeAdapter::controlling(
                                kit_harness(),
                                Arc::new(Prompting {
                                    comes,
                                    ..prompting(install)
                                }),
                            ))
                        }),
                        true,
                    ),
                )
            });
        for failed in [as_a_flag, as_a_prompt, as_a_prompt_at_once] {
            assert!(
                failed
                    .as_deref()
                    .is_some_and(|message| message.contains("another launch than the one")),
                "The test of a launch gave {failed:?} for a brief that its harness does not take"
            );
        }
    }

    /// An adapter whose launch sends its session another text than the brief, or the brief twice,
    /// fails the test of a launch with the words of the first prompt, whenever each prompt comes.
    #[test]
    fn a_brief_sent_in_other_words_or_twice_fails_the_test_of_a_launch() {
        let other: fn(String) -> Vec<String> = |_| vec!["Count the pears.".to_owned()];
        let twice: fn(String) -> Vec<String> = |brief| vec![brief.clone(), brief];
        for (what, sent, comes) in [
            ("other words", other, Comes::AsItReads),
            ("other words", other, Comes::BeforeTheLaunchReturns),
            ("the brief twice", twice, Comes::AsItReads),
            ("the brief twice", twice, Comes::BeforeTheLaunchReturns),
            ("the brief twice", twice, Comes::WithTheStop),
        ] {
            let failed = failure(
                super::a_launch_starts_the_program_with_the_flags_of_its_harness,
                Fixture::new(
                    Box::new(Native),
                    Box::new(move |install: Arc<dyn Install>| -> Arc<dyn Adapter> {
                        Arc::new(NativeAdapter::controlling(
                            kit_harness(),
                            Arc::new(Prompting {
                                sent,
                                comes,
                                ..prompting(install)
                            }),
                        ))
                    }),
                    true,
                )
                .speaking(NATIVE, Brief::FirstPrompt),
            );
            assert!(
                failed
                    .as_deref()
                    .is_some_and(|message| message.contains("as the first prompt of the session")),
                "The test of a launch gave {failed:?} for {what}, which came {comes:?}"
            );
        }
    }

    /// The suite for an adapter that only observes, under a fixture that says so: the tests of
    /// control have nothing to hold and pass, and the tests of observing hold the adapter.
    mod an_adapter_that_only_observes {
        /// The fixture of an adapter that only observes, which says so.
        fn fixture() -> super::Fixture {
            super::observing(false)
        }

        crate::harness_suite!(fixture);
    }

    /// The tests of the suite that observe on the engine in this process and control nothing.
    const OBSERVING: [&str; 2] = [
        "the_sources_agree_on_the_tree",
        "every_step_of_the_script_gives_an_event_or_a_skip",
    ];

    /// What a test of the suite says as it fails for this fixture, or `None` where it passes.
    fn failure(test: fn(Fixture), fixture: Fixture) -> Option<String> {
        let failed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| test(fixture)));
        let payload = failed.err()?;
        Some(
            payload
                .downcast_ref::<String>()
                .cloned()
                .or_else(|| {
                    payload
                        .downcast_ref::<&str>()
                        .map(|text| (*text).to_owned())
                })
                .unwrap_or_default(),
        )
    }

    /// A fixture that says otherwise than its adapter does: an adapter that only observes under a
    /// fixture that says that it controls, or one that controls under a fixture that says that it
    /// only observes.
    fn misstated(says_it_controls: bool) -> Fixture {
        if says_it_controls {
            observing(true)
        } else {
            Fixture {
                controls: false,
                ..fixture()
            }
        }
    }

    /// A fixture that says otherwise than its adapter does fails each test of control with a
    /// message that names the word of the fixture: one that says that an adapter that only
    /// observes controls, and one that says that an adapter that controls only observes.
    #[test]
    fn a_test_of_control_fails_an_adapter_that_does_otherwise_than_its_fixture_says() {
        for says_it_controls in [true, false] {
            for (name, test) in crate::harness_suite!(@list @names;) {
                if OBSERVING.contains(&name) {
                    continue;
                }
                let failed = failure(test, misstated(says_it_controls));
                assert!(
                    failed
                        .as_deref()
                        .is_some_and(|message| message.contains("Fixture::controls")),
                    "The test of control {name} gave {failed:?} for an adapter that does otherwise than its fixture, which says that it controls: {says_it_controls}. It was to fail with a message that names Fixture::controls"
                );
            }
        }
    }

    /// A fixture that says that its adapters control, whose maker gives a control to the adapters
    /// of a launch and none to the new adapter that takes the session up again, fails the test of
    /// a session taken up again at that new adapter, with a message that names the word of the
    /// fixture: `Rig::controlled` holds each adapter of the test to it.
    #[test]
    fn a_new_adapter_that_gives_no_control_fails_the_test_of_a_session_taken_up_again() {
        use std::sync::atomic::{AtomicUsize, Ordering};

        let made = AtomicUsize::new(0);
        let fixture = Fixture::new(
            Box::new(Native),
            // The rig makes an adapter for the declaration, the test one for the launch, and then
            // the new one.
            Box::new(move |install: Arc<dyn Install>| -> Arc<dyn Adapter> {
                if made.fetch_add(1, Ordering::SeqCst) < 2 {
                    Arc::new(NativeAdapter::controlling(kit_harness(), install))
                } else {
                    Arc::new(NativeAdapter::observing(kit_harness()))
                }
            }),
            true,
        );
        let failed = failure(
            super::a_session_that_outlived_its_parent_is_taken_up_again,
            fixture,
        );
        assert!(
            failed
                .as_deref()
                .is_some_and(|message| message.contains("Fixture::controls")),
            "The test of a session taken up again gave {failed:?} for a new adapter that gives no control under a fixture that says that its adapters control. It was to fail with a message that names Fixture::controls"
        );
    }

    /// The adapter of the kit with a declaration of its own, and a stream that names each event
    /// that it reads as skipped, where `skips` says so.
    struct Otherwise {
        native: NativeAdapter,
        declaration: Declaration,
        skips: bool,
    }

    impl Adapter for Otherwise {
        fn declaration(&self) -> &Declaration {
            &self.declaration
        }

        fn observe(&self, input: Input<'_>, cx: &Cx<'_>) -> Result<Observed, ObserveError> {
            let mut observed = self.native.observe(input, cx)?;
            if self.skips && *input.source == Source::LaunchStream {
                let read = std::mem::take(&mut observed.events);
                observed
                    .skipped
                    .extend(read.iter().map(|_| Skipped::Unreadable {
                        what: "a line of the stream",
                    }));
            }
            Ok(observed)
        }

        fn reply(&self, point: Point, answer: &Answer, tested: Option<&Tested>) -> Vec<u8> {
            self.native.reply(point, answer, tested)
        }

        fn control(&self) -> Option<&dyn Control> {
            self.native.control()
        }
    }

    /// The fixture of the kit's adapter, with the kit's declaration as `declared` changes it, and a
    /// stream that names each event that it reads as skipped where `skips` says so.
    fn otherwise(declared: fn(&mut Declaration), skips: bool) -> Fixture {
        Fixture {
            adapter: Box::new(move |install: Arc<dyn Install>| -> Arc<dyn Adapter> {
                let mut declaration = declaration(kit_harness());
                declared(&mut declaration);
                Arc::new(Otherwise {
                    native: NativeAdapter::controlling(kit_harness(), install),
                    declaration,
                    skips,
                })
            }),
            ..fixture()
        }
    }

    /// A stream that names each event that it reads as skipped fails the test of the event stream,
    /// though every step of the script still gives an event or a skip.
    #[test]
    fn a_stream_of_skips_fails_the_line_of_the_event_stream() {
        let failed = failure(
            super::every_step_of_the_script_gives_an_event_or_a_skip,
            otherwise(|_| {}, true),
        );
        assert!(
            failed
                .as_deref()
                .is_some_and(|message| message.contains("structured event stream")),
            "every_step_of_the_script_gives_an_event_or_a_skip gave {failed:?} for a declared stream that names each event that it reads as skipped, where it was to fail with a message that names the stream"
        );
    }

    /// A declaration that says that the harness reports its limits, and names no source that writes
    /// them, fails the test of the limits: nobody would read them. So does one that names a source
    /// which states the limit of the script and gives no event of it.
    #[test]
    fn a_limit_that_nobody_writes_fails_the_line_of_the_limits() {
        let unwritten: fn(&mut Declaration) = |declared| {
            declared.writers.unkeyed.remove(&KindName::of::<Limit>());
        };
        let silent: fn(&mut Declaration) = |declared| {
            let writers = &mut declared.writers.unkeyed;
            writers.remove(&KindName::of::<Limit>());
            writers.insert(KindName::of::<session::StatusRead>(), Source::StatusLine);
        };
        for (declared, named) in [
            (unwritten, "Writers::unkeyed"),
            (silent, "gave no event of a limit"),
        ] {
            let failed = failure(
                super::every_step_of_the_script_gives_an_event_or_a_skip,
                otherwise(declared, false),
            );
            assert!(
                failed
                    .as_deref()
                    .is_some_and(|message| message.contains(named)),
                "every_step_of_the_script_gives_an_event_or_a_skip gave {failed:?}, where it was to fail with a message that says {named:?}"
            );
        }
    }

    /// The adapter of the kit as one whose harness names no account beside its limits: it takes the
    /// account from Hive, and names a limit as skipped where Hive knows none, or passes it over
    /// without a word where `silent` says so.
    struct Unnamed {
        native: NativeAdapter,
        silent: bool,
    }

    impl Adapter for Unnamed {
        fn declaration(&self) -> &Declaration {
            self.native.declaration()
        }

        fn observe(&self, input: Input<'_>, cx: &Cx<'_>) -> Result<Observed, ObserveError> {
            let mut observed = self.native.observe(input, cx)?;
            let id = ExternalId::from_reported(BY_HAND).expect("the id of the session");
            let session = SessionId::derived(&kit_harness(), Some(node()), &id);
            if cx.known.account(session).is_none() {
                let all = observed.events.len();
                observed
                    .events
                    .retain(|event| event.data.name() != <Limit as Kind>::NAME);
                if observed.events.len() < all && !self.silent {
                    observed.skipped.push(Skipped::Unreadable {
                        what: "a limit of an account that Hive does not know",
                    });
                }
            }
            Ok(observed)
        }

        fn reply(&self, point: Point, answer: &Answer, tested: Option<&Tested>) -> Vec<u8> {
            self.native.reply(point, answer, tested)
        }

        fn control(&self) -> Option<&dyn Control> {
            self.native.control()
        }
    }

    /// An adapter whose harness names no account beside its limits passes: it gives the limit of
    /// the account that Hive knows, and names it as skipped where Hive knows none. One that says
    /// nothing there fails.
    #[test]
    fn a_limit_takes_the_account_that_hive_knows_and_is_skipped_where_it_knows_none() {
        let unnamed = |silent: bool| Fixture {
            adapter: Box::new(move |install: Arc<dyn Install>| -> Arc<dyn Adapter> {
                Arc::new(Unnamed {
                    native: NativeAdapter::controlling(kit_harness(), install),
                    silent,
                })
            }),
            ..fixture()
        };
        let test = super::every_step_of_the_script_gives_an_event_or_a_skip;
        assert_eq!(failure(test, unnamed(false)), None);
        let failed = failure(test, unnamed(true));
        assert!(
            failed
                .as_deref()
                .is_some_and(|message| message.contains("lost without a word")),
            "{failed:?}"
        );
    }

    /// The event of a limit is asked of the source that the declaration names as its writer, and
    /// of no other that states the limit.
    #[test]
    fn a_limit_is_asked_of_its_declared_writer_alone() {
        let failed = failure(
            super::every_step_of_the_script_gives_an_event_or_a_skip,
            otherwise(
                |declared| {
                    let writers = &mut declared.writers.unkeyed;
                    writers.remove(&KindName::of::<Limit>());
                    writers.insert(KindName::of::<session::StatusRead>(), Source::Hook);
                },
                false,
            ),
        );
        assert_eq!(
            failed, None,
            "a limit was asked of a source that is not its writer"
        );
    }

    /// A declaration of hooks that can block or rewrite, at no point, fails the test of an answer.
    #[test]
    fn blocking_hooks_at_no_point_fail_the_line_of_the_hooks() {
        let failed = failure(
            super::an_answer_reaches_the_harness_as_the_answer_it_expects,
            otherwise(|declared| declared.points.clear(), false),
        );
        assert!(
            failed
                .as_deref()
                .is_some_and(|message| message.contains("Declaration::points")),
            "an_answer_reaches_the_harness_as_the_answer_it_expects gave {failed:?} for a declaration of hooks that can block or rewrite at no point, where it was to fail with a message that names Declaration::points"
        );
    }

    /// Whether a reason names a block by a word of the form of its id ([`is_a_block`]).
    fn names_a_block(reason: &str) -> bool {
        reason
            .split(|each: char| !each.is_ascii_alphanumeric())
            .any(is_a_block)
    }

    /// Whether a text has the form of the id of a block: `B` and two digits. The form alone: a
    /// block that the plan does not have, as `B99`, has it too.
    fn is_a_block(text: &str) -> bool {
        text.len() == 3
            && text.starts_with('B')
            && text.bytes().skip(1).all(|each| each.is_ascii_digit())
    }

    /// What is wrong with the form of a line, if anything: tests that it names, none or one twice;
    /// a reason that names no block by the form of its id; or a wait for what has not that form,
    /// or with nothing that rests.
    fn fault_of_form(capability: Capability, line: &Line) -> Option<String> {
        let twice = |tests: &[&str]| {
            let different: BTreeSet<&&str> = tests.iter().collect();
            tests.is_empty() || different.len() != tests.len()
        };
        match *line {
            Line::Tests(tests) => twice(tests).then(|| {
                format!("the line of {capability:?} names no test, or one test twice: {tests:?}")
            }),
            Line::Elsewhere(reason) => (!names_a_block(reason)).then(|| {
                format!(
                    "the reason of {capability:?}, {reason:?}, holds no word of the form of the id of a block, as B32 is, to name the block that holds the capability"
                )
            }),
            Line::Waits { tests, block, rest } => {
                if twice(tests) {
                    Some(format!(
                        "the line of {capability:?} waits for no test, or for one test twice: {tests:?}"
                    ))
                } else if !is_a_block(block) {
                    Some(format!(
                        "the line of {capability:?} waits for {block:?}, which is not of the form of the id of a block, as B32 is"
                    ))
                } else {
                    rest.trim().is_empty().then(|| {
                        format!(
                            "the line of {capability:?} waits for {block} and says nothing of what rests until then"
                        )
                    })
                }
            }
        }
    }

    /// What is wrong with the tests that a line names, if anything, where `exists` says whether a
    /// test is one of the two suites: a test that it holds the capability by that is not there,
    /// or a test that it waits for that is there already.
    fn fault_of_tests(
        capability: Capability,
        line: &Line,
        exists: impl Fn(&str) -> bool,
    ) -> Option<String> {
        match *line {
            Line::Tests(tests) => tests.iter().find(|test| !exists(test)).map(|test| {
                format!(
                    "the line of {capability:?} names {test}, which is no test of the suite of hive-adapter or of this suite"
                )
            }),
            Line::Elsewhere(_) => None,
            Line::Waits { tests, block, .. } => {
                tests.iter().find(|test| exists(test)).map(|test| {
                    format!(
                        "the line of {capability:?} waits for {block} to bring {test}, which is a test of the suites already: the line holds it as Line::Tests"
                    )
                })
            }
        }
    }

    /// Whether a test is one of the suite of `hive-adapter` or of this suite.
    fn a_test_of_the_suites(test: &str) -> bool {
        let ours = crate::harness_suite!(@list @names;);
        let theirs = hive_adapter::adapter_suite!(@names);
        ours.iter().any(|(name, _)| *name == test) || theirs.contains(&test)
    }

    /// Every capability that an adapter can declare has one line, in the order of
    /// `Capability::ALL`: tests that hold it, the reason why no test of the two suites does, with
    /// the block that holds it, or the tests that a later block brings, with that block.
    #[test]
    fn every_capability_has_a_line() {
        let named: Vec<Capability> = LINES.iter().map(|(capability, _)| *capability).collect();
        assert_eq!(
            named,
            Capability::ALL,
            "suite::LINES does not give every capability of Capability::ALL one line, in its order: a capability added to the contract gets its line there"
        );
        for (capability, line) in LINES {
            if let Some(fault) = fault_of_form(*capability, line) {
                panic!("{fault}");
            }
        }
    }

    /// Every test that a line names is a test of the suite of `hive-adapter` or of this suite,
    /// and no test that a line waits for is one yet.
    #[test]
    fn every_line_names_a_test_that_exists() {
        for (capability, line) in LINES {
            if let Some(fault) = fault_of_tests(*capability, line, a_test_of_the_suites) {
                panic!("{fault}");
            }
        }
    }

    /// A line that waits names the tests to come, none of which is there yet, the block that
    /// brings them, by its id, and what rests until then.
    #[test]
    fn a_line_that_waits_names_its_tests_its_block_and_what_rests() {
        let waits = |tests, block, rest| Line::Waits { tests, block, rest };
        let to_come: &[&str] = &["a_steer_mid_turn_reaches_the_harness_in_its_turn"];
        let held = waits(
            to_come,
            "B32",
            "B32 confirms against the live harness that a turn takes a steer in its middle",
        );
        let form = |line: &Line| fault_of_form(Capability::SteerMidTurn, line);
        let tests =
            |line: &Line| fault_of_tests(Capability::SteerMidTurn, line, a_test_of_the_suites);
        assert_eq!(
            (form(&held), tests(&held)),
            (None, None),
            "a line that waits for B32 to bring a test that is not there yet, and says what rests until then, gives a fault of its form or of its tests, where it was to give none"
        );
        let not_a_block = "which is not of the form of the id of a block";
        for (line, fault) in [
            (waits(&[], "B32", "a rest"), "waits for no test"),
            (
                waits(&["one", "one"], "B32", "a rest"),
                "or for one test twice",
            ),
            (waits(to_come, "B321", "a rest"), not_a_block),
            (waits(to_come, "the next", "a rest"), not_a_block),
            (waits(to_come, "b32", "a rest"), not_a_block),
            (waits(to_come, "B32", " "), "says nothing of what rests"),
        ] {
            assert!(
                form(&line).is_some_and(|said| said.contains(fault)),
                "{line:?} gives {:?}, where it was to give a fault that says {fault:?}",
                form(&line)
            );
        }
        // A test that is there already is held as a test, and no longer waited for.
        let there = waits(
            &["a_follow_up_reaches_the_harness_as_it_takes_one"],
            "B32",
            "a rest",
        );
        assert!(
            tests(&there).is_some_and(|said| said.contains("the line holds it as Line::Tests")),
            "a line that waits for a test that is there already gives {:?}, where it was to give a fault that says that the line holds it as Line::Tests",
            tests(&there)
        );
        assert_eq!(
            tests(&Line::Tests(&[
                "a_follow_up_reaches_the_harness_as_it_takes_one"
            ])),
            None,
            "a line of a test that is there gives a fault of its tests, where it was to give none"
        );
        assert!(
            tests(&Line::Tests(to_come)).is_some_and(|said| said.contains("which is no test")),
            "a line of a test that is not there yet, held as Line::Tests, gives {:?}, where it was to give a fault that says that it names what is no test",
            tests(&Line::Tests(to_come))
        );
    }
}
