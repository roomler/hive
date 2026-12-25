//! The tests every adapter passes, written once.
//!
//! An adapter's crate runs them with one line in a test module, given a function that makes the
//! adapter, one that records its harness, and one that says whether the adapter controls its
//! harness: `hive_adapter::adapter_suite!(make, recording, controls);`, where `make` is a
//! `fn() -> A` of an adapter type `A`, `recording` a `fn(&Take) -> Recording` and `controls` a
//! `fn() -> Controls<A>`. It names this crate with the feature under its `[dev-dependencies]`
//! alone, `hive-adapter = { path = "../hive-adapter", features = ["suite"] }`, so the binary holds
//! no code of the suite and no generator. Each test of the suite becomes a test of that crate by
//! its name, and a test added here later runs there without a change.
//!
//! A crate that names tests of the suite, as a table of what holds each capability does, reads
//! their names from the same macro: `hive_adapter::adapter_suite!(@names)` is an array of the name
//! of each test that the line above makes, in its order, such as `"an_id_is_never_cut"`. The macro
//! holds one list of the tests, which makes the tests and gives the names, so the two cannot
//! differ. The array holds the names alone, since a test is generic over the adapter and is a value
//! only for an adapter type. The compiler still holds each name to the function of its test, a
//! function of this module that takes a `make`, a `recording` and a `controls` of any adapter type,
//! so a name that is no test does not compile.
//!
//! The suite asks the recording function for a session of its own choosing ([`Take`]): a version
//! the harness reports, or none, and the harness's own id of the session, which is now and then too
//! long to keep. Where the adapter controls, its fixture gives an
//! adapter whose control reaches a stand-in harness ([`StandIn`]): the suite installs a version of
//! its own choosing, and sees every call that reached the harness and every process that runs.
//! Where the stand-in's sessions ask from outside ([`StandIn::asks`]), the suite has a session ask
//! before it sends an answer, and holds an answer to what no session asked to `Gone`, with
//! nothing sent; and a launch names the folders that the stand-in made ([`StandIn::folders`]),
//! and an id and a setting in the form that the harness takes ([`StandIn::harness_id`],
//! [`StandIn::dial`]).
//! The fake harness of the test kit (B06) records the conformance suite, and a toy adapter in this
//! module runs it here. The cases are drawn from the generators of `hive-core` and
//! run from its one configuration, `hive_core::strategy::config()`. A failing test says the rule
//! that the adapter broke and where it is written, what the adapter did, what to mend, and the
//! smallest case that shows it.

use core::any::type_name;
use core::fmt::Debug;
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};

use hive_core::clock::{SeededEntropy, SimulatedClock};
use hive_core::event::permission::PermissionVerdict;
use hive_core::event::session::CarryHow;
use hive_core::event::{Data, Event, Keying, KindName, Source, session};
use hive_core::id::{ExternalId, NodeId, SessionId};
use hive_core::name::RuleName;
use hive_core::placement::{DialSetting, Placement, PlacementFields};
use hive_core::spine::EndCause;
use hive_core::strategy::{self as generate, config};
use hive_core::time::Timestamp;
use hive_rules::contract::{Action, Answer, Can, Done, Go, Matched, Point, Unreachable, Verdict};
use proptest::prelude::*;
use proptest::sample::select;
use proptest::test_runner::{TestCaseError, TestError, TestRunner};
use serde_json::Value;
use serde_json::value::{RawValue, to_raw_value};

use super::control::{CarryOver, Control, ControlError, Launch, Launched, Reach, Sink, Steer};
use super::conversation::{Line, What, Whose};
use super::declare::{Capability, Declaration, HarnessVersion, IdScope, Tested, VersionRange};
use super::observe::{Adapter, Cx, Input, Known, Observed, Resume, Skipped, Tree, Warning};

/// What the suite asks a recording to be: one session that the person started by hand, of a
/// harness that reports this version, under this id of the harness.
#[derive(Clone, PartialEq, Eq, Debug)]
#[non_exhaustive]
pub struct Take {
    /// The version the harness reports, or `None` where it reports none.
    pub version: Option<HarnessVersion>,
    /// The harness's own id of the session, as the harness gives it: any text, now and then one
    /// that is no external id because it is too long to keep.
    pub session: String,
}

impl Take {
    /// A take of this version and this id of the session.
    pub fn new(version: Option<HarnessVersion>, session: String) -> Self {
        Self { version, session }
    }
}

/// What a harness emitted for the session of a [`Take`].
///
/// The session is one that the person started by hand. The harness reports the take's version in
/// every input that tells a version. Where the inputs of a source tell none, the recording may
/// state it beside them ([`Recording::stated`]), as Hive's launch does. The harness names the
/// session by the take's id in every input that names it. The session has at least one turn,
/// passes each point that the declaration names on a hook that waits, and the harness ends it by
/// itself, so that every rule of the suite has an event to hold, and under a tested version an
/// ask at each of those points.
#[derive(Clone, PartialEq, Eq, Debug)]
#[non_exhaustive]
pub struct Recording {
    /// Each input, with its source, in the order it came.
    pub inputs: Vec<(Source, Vec<u8>)>,
    /// The session's transcript, lines that end in `\n`, where the harness keeps one. It is read
    /// through [`Source::TranscriptImport`].
    pub transcript: Option<Vec<u8>>,
    /// The places of a machine that the transcript holds, each as it is written there: the
    /// folders, the hosts and the users that it names. The suite holds every resume to name none
    /// of them, and the recording of a harness that keeps a transcript names at least one.
    pub places: Vec<String>,
    /// The version that the sender of each input of these sources stated beside it, as Hive's
    /// launch states it beside a hook of a harness whose hooks report none ([`Input::stated`]),
    /// or `None` where no input came with one. The suite observes each input of those sources
    /// with that version stated, and every other input with none.
    pub stated: Option<(HarnessVersion, Vec<Source>)>,
}

impl Recording {
    /// A recording of these inputs, and of this transcript where there is one, which names no
    /// place of a machine until [`Recording::with_places`] names them.
    pub fn new(inputs: Vec<(Source, Vec<u8>)>, transcript: Option<Vec<u8>>) -> Self {
        Self {
            inputs,
            transcript,
            places: Vec::new(),
            stated: None,
        }
    }

    /// This recording, with `version` stated beside each of its inputs of the sources `sources`,
    /// or, where `version` is `None`, with nothing stated: the fixture gives the take's version,
    /// and a take of no version states none.
    #[must_use]
    pub fn with_stated(mut self, version: Option<HarnessVersion>, sources: Vec<Source>) -> Self {
        self.stated = version.map(|version| (version, sources));
        self
    }

    /// The version stated beside an input of `source`, where one is.
    fn stated_beside(&self, source: &Source) -> Option<&HarnessVersion> {
        self.stated
            .as_ref()
            .filter(|(_, sources)| sources.contains(source))
            .map(|(version, _)| version)
    }

    /// This recording, with the places of a machine that its transcript holds.
    #[must_use]
    pub fn with_places(mut self, places: Vec<String>) -> Self {
        self.places = places;
        self
    }
}

/// A harness installed on the node of a test that an adapter's control reaches in place of the
/// real one: the stand-in that a fixture gives with an adapter that controls ([`Controls::Yes`]).
///
/// It reports the version that the suite installed, when it is asked for its version and as each
/// process of it starts, and a process keeps the version it started with. It records every call
/// that reached it, so that the suite sees that a refused call sent nothing, and shows the
/// processes that run, so that the suite sees that a stop leaves none.
pub trait StandIn: Send + Sync {
    /// Installs the harness of this version, or one that reports no version. It is not a call of
    /// the adapter, and is not recorded.
    fn install(&self, version: Option<HarnessVersion>);

    /// Every call of the adapter that reached the harness so far, in order, each as the harness
    /// took it.
    fn reached(&self) -> Vec<String>;

    /// Every process of the harness that runs now, each as the harness shows it: the session it
    /// runs, the version it started with, and what it was sent.
    fn running(&self) -> Vec<String>;

    /// Whether the sessions of the harness ask from outside ([`StandIn::ask`]), so that an answer
    /// finds what it answers only where a session asked it. A stand-in whose sessions ask nothing
    /// takes an answer under any id, and the suite holds no answer to what was never asked.
    fn asks(&self) -> bool {
        false
    }

    /// Has the session that the harness runs under `session`, the harness's id of it, ask
    /// `asking` from outside, as the harness asks a permission or a question. The suite sends the
    /// answer next, so this returns once the adapter was given what the session wrote to ask. It
    /// is not a call of the adapter, and is not recorded. A stand-in whose sessions ask nothing
    /// does nothing.
    fn ask(&self, _session: &ExternalId, _asking: &Asking) {}

    /// The workspace and the profile of a launch on the stand-in's node, each a folder that the
    /// stand-in made: by default the relative names `workspace` and `profile`, the folders of no
    /// machine, for an adapter that reads neither.
    fn folders(&self) -> (PathBuf, PathBuf) {
        (PathBuf::from("workspace"), PathBuf::from("profile"))
    }

    /// The harness's id of an earlier session, in the form in which the harness gives its ids, made
    /// of `drawn`: the same for the same one, and another for another. By default `drawn`, any id
    /// that an adapter may store, for a harness whose ids have no form of their own.
    fn harness_id(&self, drawn: &ExternalId) -> ExternalId {
        drawn.clone()
    }

    /// A setting of the model or of the effort that the harness takes, made of `drawn`: the same for
    /// the same one, and another for another. By default `drawn`, any setting that a placement may
    /// hold, for a harness that takes each.
    fn dial(&self, drawn: &DialSetting) -> DialSetting {
        drawn.clone()
    }
}

/// What a session of a stand-in harness asks from outside, under the harness's id of the call that
/// asks it, which an answer names ([`Steer::AnswerPermission`], [`Steer::AnswerQuestion`]).
#[derive(Clone, PartialEq, Eq, Debug)]
#[non_exhaustive]
pub enum Asking {
    /// A permission for the call.
    Permission(ExternalId),
    /// A question of the call.
    Question(ExternalId),
}

impl Asking {
    /// What a session asks for `steer` to answer, where `steer` is an answer.
    pub fn of(steer: &Steer) -> Option<Self> {
        match steer {
            Steer::AnswerPermission { request, .. } => Some(Self::Permission(request.clone())),
            Steer::AnswerQuestion { question, .. } => Some(Self::Question(question.clone())),
            _ => None,
        }
    }
}

/// Whether the adapter of a fixture controls its harness. The suite holds the adapter to it, so
/// that no adapter passes the tests of control by giving no control.
pub enum Controls<A> {
    /// It only observes: [`Adapter::control`] gives `None`.
    No,
    /// It controls: a new adapter whose control reaches this stand-in harness, and no other.
    Yes {
        /// The adapter.
        adapter: A,
        /// The harness that its control reaches.
        harness: Arc<dyn StandIn>,
    },
}

/// Makes every test of the suite a test of the calling crate, given a function that makes the
/// adapter, one that records its harness, and one that says whether the adapter controls. Given
/// `@names` alone, it is the name of each of those tests, in their order, as the module doc says.
#[macro_export]
macro_rules! adapter_suite {
    ($make:path, $recording:path, $controls:path) => {
        $crate::adapter_suite! { @list @tests $make, $recording, $controls; }
    };
    // The name of each test that the arm above makes, in its order: an array of texts.
    (@names) => {
        $crate::adapter_suite! { @list @names; }
    };
    // The one list of the tests of the suite, handed to the arm that its caller names.
    (@list $($then:tt)*) => {
        $crate::adapter_suite! { $($then)*
            an_untested_version_is_observed_and_never_steered,
            an_untested_version_gives_no_ask_and_a_reply_that_goes_on,
            an_input_gives_only_the_token_of_the_tested_version_it_reported,
            an_adapter_controls_as_its_fixture_says,
            the_installed_harness_gives_a_token_only_for_a_tested_version,
            a_call_with_a_token_the_declaration_does_not_give_sends_nothing,
            a_call_with_a_token_of_another_version_than_the_harness_sends_nothing,
            a_steer_the_harness_cannot_do_sends_nothing,
            a_stop_leaves_no_process_of_the_session,
            a_carry_over_runs_its_session_under_the_id_hive_gave,
            taking_a_session_up_again_changes_nothing_of_it,
            the_reply_never_grants_a_permission,
            an_ask_is_what_the_declaration_lets_its_point_take,
            one_input_observed_twice_gives_the_same_events,
            an_import_resumed_at_any_line_gives_what_one_pass_gives,
            a_resume_names_no_place_of_a_machine,
            a_declaration_names_only_kinds_of_this_build_under_their_keying,
            an_unkeyed_kind_comes_only_from_its_declared_source,
            the_words_of_a_request_are_handed_over_beside_it_and_in_no_event,
            a_session_by_hand_has_its_derived_id,
            a_launched_session_has_the_id_hive_gave,
            an_end_hive_caused_is_not_written_by_the_adapter,
            a_start_hive_holds_is_not_written_again,
            an_id_is_never_cut,
            every_capability_is_reached_on_a_level_the_adapter_has,
            a_point_lets_an_answer_do_only_what_its_harness_can,
            the_adapter_reads_no_clock_but_its_own,
            every_line_of_a_recording_is_known_where_conversations_are_read,
            a_line_that_is_not_known_is_said_to_be_so,
        }
    };
    (@tests $make:path, $recording:path, $controls:path; $($test:ident),* $(,)?) => {
        $(
            #[test]
            fn $test() {
                $crate::suite::$test($make, $recording, $controls);
            }
        )*
    };
    // Each name, held to the function that its test calls: a function of the suite that takes the
    // three functions of a fixture of any adapter. A name that is no test does not compile.
    (@names; $($test:ident),* $(,)?) => {{
        fn _tests<A: $crate::Adapter>() {
            $(
                let _: fn(
                    fn() -> A,
                    fn(&$crate::suite::Take) -> $crate::suite::Recording,
                    fn() -> $crate::suite::Controls<A>,
                ) = $crate::suite::$test;
            )*
        }
        [$(stringify!($test)),*]
    }};
}

/// Where the rules of observing are written.
const OBSERVE: &str = "the doc of Adapter::observe in crates/hive-adapter/src/observe.rs";

/// Where the rules of reading a line of a conversation are written.
const READ_LINE: &str = "the doc of Adapter::read_line in crates/hive-adapter/src/observe.rs";

/// Where the rules of the reply are written.
const REPLY: &str = "the doc of Adapter::reply in crates/hive-adapter/src/observe.rs";

/// Where the rules of a declaration are written.
const DECLARATION: &str = "the doc of Declaration in crates/hive-adapter/src/declare.rs";

/// Where the rules of control are written.
const CONTROL: &str = "the doc of Control in crates/hive-adapter/src/control.rs";

// The tests.

/// A version in no tested range, or no version at all, gives no token, and the recording observed
/// under it gives its events, a warning that names it, and no ask.
pub fn an_untested_version_is_observed_and_never_steered<A: Adapter>(
    make: impl Fn() -> A,
    recording: impl Fn(&Take) -> Recording,
    _controls: impl Fn() -> Controls<A>,
) {
    hold::<A, _>(
        "an_untested_version_is_observed_and_never_steered",
        "an unknown version of a harness is observed and never steered",
        OBSERVE,
        (untested(make().declaration()), fitting_session(), scene()),
        |(version, session, scene)| {
            let adapter = make();
            let declaration = adapter.declaration();
            if let Some(version) = version
                && let Ok(token) = declaration.tested(version)
            {
                return fail(format!(
                    "Declaration::tested gave a token for {version}, which no range of the declaration holds: {token:?}. Next: give a token only for a version that a range of Declaration::tested holds"
                ));
            }
            let take = Take::new(version.clone(), session.clone());
            let seen = observe_all(&adapter, &recording(&take), scene)?;
            let events: usize = seen.iter().map(|(_, observed)| observed.events.len()).sum();
            if events == 0 {
                return fail(format!(
                    "Under the version {version:?} it observed no event of the recording. Next: observe every version alike, and only refuse to steer one that is not tested"
                ));
            }
            let expected = match version {
                Some(version) => Warning::Untested(version.clone()),
                None => Warning::NoVersion,
            };
            let warned = seen
                .iter()
                .any(|(_, observed)| observed.warnings.contains(&expected));
            if !warned {
                return fail(format!(
                    "Under the version {version:?} it gave no warning {expected:?}. Next: warn of a version that is not tested, so that the person knows it is observed and not steered"
                ));
            }
            for (input, observed) in &seen {
                if let Some(ask) = &observed.ask {
                    return fail(format!(
                        "Under the version {version:?} the input {input} gave the ask {ask:?}. Next: give no ask where the version is not tested"
                    ));
                }
            }
            Ok(())
        },
    );
}

/// Without a token that the adapter's declaration gives, the reply to every answer at every point
/// is the reply that lets everything go on: the reply of no rule matching, with or without a token.
/// A token of another harness, or of a version that another declaration of the same harness was
/// tested against, is no such token. And a hook under an untested version gives no ask, where the
/// recording of the same session gives one under a tested version wherever the declaration names a
/// point: so the absence of an ask is the version's doing, and not the adapter's silence.
pub fn an_untested_version_gives_no_ask_and_a_reply_that_goes_on<A: Adapter>(
    make: impl Fn() -> A,
    recording: impl Fn(&Take) -> Recording,
    _controls: impl Fn() -> Controls<A>,
) {
    let adapter = make();
    hold::<A, _>(
        "an_untested_version_gives_no_ask_and_a_reply_that_goes_on",
        "without a token of a tested version, the reply lets everything go on, and a hook gives no ask",
        "the doc of Adapter::reply and of Observed::ask in crates/hive-adapter/src/observe.rs",
        (
            select(Point::ALL.to_vec()),
            answer(),
            forged(adapter.declaration()),
            untested(adapter.declaration()),
            tested_version(adapter.declaration()),
            fitting_session(),
            scene(),
        ),
        |(point, answer, forged, version, against, session, scene)| {
            let adapter = make();
            let declaration = adapter.declaration();
            let goes_on = adapter.reply(*point, &Answer::go_on(), None);
            let mut tokens: Vec<(String, Option<&Tested>)> = vec![(String::from("no token"), None)];
            for token in forged {
                if !declaration.gives(token) {
                    tokens.push((
                        format!("the token {token:?}, which its declaration does not give"),
                        Some(token),
                    ));
                }
            }
            for (what, token) in tokens {
                let reply = adapter.reply(*point, answer, token);
                if reply != goes_on {
                    return fail(format!(
                        "At {point:?}, with {what}, it replied {:?} to the answer {answer:?}, and the reply that goes on is {:?}. Next: reply as to Answer::go_on() unless the declaration gives the token (Declaration::gives)",
                        String::from_utf8_lossy(&reply),
                        String::from_utf8_lossy(&goes_on)
                    ));
                }
            }
            if let Some(token) = tested(declaration) {
                let reply = adapter.reply(*point, &Answer::go_on(), Some(&token));
                if reply != goes_on {
                    return fail(format!(
                        "At {point:?} it replied {:?} to the answer of no rule with the token {token:?}, and {:?} without one. Next: reply to an answer that goes on unchanged alike with a token and without",
                        String::from_utf8_lossy(&reply),
                        String::from_utf8_lossy(&goes_on)
                    ));
                }
            }
            let take = Take::new(version.clone(), session.clone());
            for (input, observed) in observe_all(&adapter, &recording(&take), scene)? {
                if let Some(ask) = observed.ask {
                    return fail(format!(
                        "Under the version {version:?} the input {input} gave the ask {ask:?}. Next: give no ask where the version is not tested"
                    ));
                }
            }
            if declaration.points.is_empty() || declaration.tested(against).is_err() {
                return Ok(());
            }
            let take = Take::new(Some(against.clone()), session.clone());
            let asked = observe_all(&adapter, &recording(&take), scene)?
                .into_iter()
                .any(|(_, observed)| observed.ask.is_some());
            if !asked {
                return fail(format!(
                    "Under the version {version:?} its recording gave no ask, and under the tested version {against} the recording of the same session gave none either, so the absence of an ask is the adapter's silence and not the version's doing. Next: make an ask at each point of Declaration::points that a hook of a tested version passes, and give a recording whose session passes them"
                ));
            }
            Ok(())
        },
    );
}

/// The reply never grants a permission, over generated answers of every kind, those with a rewrite
/// and with context among them:
///
/// - it says nothing of the record of the rules that matched, so a rule's `Allow` is no yes;
/// - it says only what the point can take, by the declaration and by the most that the point lets
///   an answer do ([`Point::most`]): the reply to an answer is the reply to that answer with what
///   the point cannot take left out;
/// - at the point of a permission no rewrite reaches the reply, whatever the declaration says, and
///   an answer that goes on with no context is replied as the answer of no rule, without a token.
pub fn the_reply_never_grants_a_permission<A: Adapter>(
    make: impl Fn() -> A,
    _recording: impl Fn(&Take) -> Recording,
    _controls: impl Fn() -> Controls<A>,
) {
    hold::<A, _>(
        "the_reply_never_grants_a_permission",
        "the reply never grants a permission, says only what the point can take, and says nothing of what matched",
        REPLY,
        (
            select(Point::ALL.to_vec()),
            answer(),
            matched(),
            proptest::option::of(raw()),
        ),
        |(point, answer, more, rewrite)| {
            let adapter = make();
            let declaration = adapter.declaration();
            let token = tested(declaration);
            let token = token.as_ref();
            let text = |reply: &[u8]| String::from_utf8_lossy(reply).into_owned();
            let mut recorded = answer.clone();
            recorded.matched.extend(more.iter().cloned());
            let mut unrecorded = answer.clone();
            unrecorded.matched.clear();
            let (with, without) = (
                adapter.reply(*point, &recorded, token),
                adapter.reply(*point, &unrecorded, token),
            );
            if with != without {
                return fail(format!(
                    "At {point:?} it replied {:?} to the answer with the rules that matched {:?}, and {:?} to it without them. Next: reply from what goes on, the rewrite and the context, never from the record of what matched",
                    text(&with),
                    recorded.matched,
                    text(&without)
                ));
            }
            let can = declaration
                .points
                .get(point)
                .copied()
                .unwrap_or_default()
                .and(point.most());
            let taken = what_the_point_takes(answer, can);
            let reply = adapter.reply(*point, &taken, token);
            if with != reply {
                return fail(format!(
                    "At {point:?}, which can take {can:?}, it replied {:?} to the answer {answer:?}, and {:?} to it with what the point cannot take left out. Next: reply only with what the declaration and Point::most let an answer do at the point",
                    text(&with),
                    text(&reply)
                ));
            }
            let permission = Point::PermissionRequested;
            let none = adapter.reply(permission, &Answer::go_on(), None);
            let mut rewritten = recorded.clone();
            rewritten.rewritten.clone_from(rewrite);
            let mut plain = recorded.clone();
            plain.rewritten = None;
            let (one, two) = (
                adapter.reply(permission, &rewritten, token),
                adapter.reply(permission, &plain, token),
            );
            if one != two {
                return fail(format!(
                    "At {permission:?} it replied {:?} to the answer {rewritten:?}, and {:?} to it with nothing rewritten. Next: let no rewrite reach a reply at the point of a permission, whatever the declaration says: a rewritten request is a yes in the harness's own form, and a yes goes through Steer::AnswerPermission",
                    text(&one),
                    text(&two)
                ));
            }
            let mut goes_on = rewritten.clone();
            goes_on.go = Go::On;
            goes_on.context.clear();
            let yes = adapter.reply(permission, &goes_on, token);
            if yes != none {
                return fail(format!(
                    "At {permission:?} it replied {:?} to the answer {goes_on:?}, which goes on, and {:?} to the answer of no rule without a token. Next: reply to an answer that goes on as the harness's own way to go on, where it asks as it would without Hive; a yes goes through Steer::AnswerPermission",
                    text(&yes),
                    text(&none)
                ));
            }
            Ok(())
        },
    );
}

/// Every ask, under a tested version, is of a point that the declaration names, takes what the
/// declaration says that point lets an answer do, and names the harness, the node of the input and
/// the tree of its session. Under a tested version the recording gives an ask at each point that
/// the declaration names, so that an adapter that never asks does not pass.
pub fn an_ask_is_what_the_declaration_lets_its_point_take<A: Adapter>(
    make: impl Fn() -> A,
    recording: impl Fn(&Take) -> Recording,
    _controls: impl Fn() -> Controls<A>,
) {
    let adapter = make();
    hold::<A, _>(
        "an_ask_is_what_the_declaration_lets_its_point_take",
        "an ask can take what the declaration says its point lets an answer do, and each point that the declaration names gets one under a tested version",
        "the doc of Adapter::observe and of Observed::ask in crates/hive-adapter/src/observe.rs",
        (version(adapter.declaration()), fitting_session(), scene()),
        |(version, session, scene)| {
            let adapter = make();
            let declaration = adapter.declaration();
            let take = Take::new(version.clone(), session.clone());
            let tree = by_hand_tree(declaration, scene, session);
            let tested = version
                .as_ref()
                .filter(|version| declaration.tested(version).is_ok());
            let mut asked = BTreeSet::new();
            for (input, observed) in observe_all(&adapter, &recording(&take), scene)? {
                let Some(ask) = observed.ask else {
                    continue;
                };
                let can = declaration.points.get(&ask.point);
                let wrong = if tested.is_none() {
                    Some(String::from("the version is not tested"))
                } else if can != Some(&ask.can) {
                    Some(format!(
                        "the declaration says that {:?} can take {can:?}",
                        ask.point
                    ))
                } else if ask.harness.as_ref() != Some(&declaration.harness) {
                    Some(format!("the harness is {}", declaration.harness))
                } else if ask.node != scene.node {
                    Some(format!("the node of the input is {}", scene.node))
                } else if ask.session != Some(tree.session) {
                    Some(format!("its session is {}", tree.session))
                } else {
                    None
                };
                if let Some(wrong) = wrong {
                    return fail(format!(
                        "The input {input} gave the ask {ask:?}, and {wrong}. Next: make an ask only under a tested version, at a point that the declaration names, with the Can that it names for the point, the harness, the node and the tree of the session"
                    ));
                }
                asked.insert(ask.point);
            }
            if let Some(tested) = tested {
                let named: Vec<Point> = declaration.points.keys().copied().collect();
                let missing: Vec<Point> = named
                    .iter()
                    .copied()
                    .filter(|point| !asked.contains(point))
                    .collect();
                if !missing.is_empty() {
                    return fail(format!(
                        "Under the tested version {tested} its recording gave no ask at {missing:?}, of the points {named:?} that the declaration names. Next: make an ask at each point of Declaration::points that a hook of a tested version passes, and give a recording whose session passes each of them"
                    ));
                }
            }
            Ok(())
        },
    );
}

/// The recording observed twice, by two adapters, with one node, one time and one seed, gives the
/// same events, resumes, asks, skipped readings and warnings, input by input.
pub fn one_input_observed_twice_gives_the_same_events<A: Adapter>(
    make: impl Fn() -> A,
    recording: impl Fn(&Take) -> Recording,
    _controls: impl Fn() -> Controls<A>,
) {
    let adapter = make();
    hold::<A, _>(
        "one_input_observed_twice_gives_the_same_events",
        "the same input, cx and resume give the same events",
        OBSERVE,
        (version(adapter.declaration()), fitting_session(), scene()),
        |(version, session, scene)| {
            let take = Take::new(version.clone(), session.clone());
            let recording = recording(&take);
            let first = observe_all(&make(), &recording, scene)?;
            let again = observe_all(&make(), &recording, scene)?;
            for ((input, one), (_, two)) in first.iter().zip(&again) {
                if one != two {
                    return fail(format!(
                        "The input {input} gave {one:#?} first and {two:#?} again. Next: read time and randomness only through cx, and keep no state between two inputs but the resume"
                    ));
                }
            }
            Ok(())
        },
    );
}

/// A property: the transcript cut into parts at any lines, each part observed with the resume of
/// the part before, gives the events and the skipped readings of one pass over the whole.
pub fn an_import_resumed_at_any_line_gives_what_one_pass_gives<A: Adapter>(
    make: impl Fn() -> A,
    recording: impl Fn(&Take) -> Recording,
    _controls: impl Fn() -> Controls<A>,
) {
    let adapter = make();
    hold::<A, _>(
        "an_import_resumed_at_any_line_gives_what_one_pass_gives",
        "an import resumed at any line gives what one pass gives",
        "the doc of Adapter::observe and of Resume in crates/hive-adapter/src/observe.rs",
        (
            version(adapter.declaration()),
            fitting_session(),
            scene(),
            proptest::collection::vec(any::<bool>(), 64),
        ),
        |(version, session, scene, cuts)| {
            let take = Take::new(version.clone(), session.clone());
            let Some(transcript) = recording(&take).transcript else {
                return Ok(());
            };
            let source = Source::TranscriptImport;
            let adapter = make();
            let whole = scene.with(|cx| adapter.observe(Input::new(&source, &transcript), cx));
            let whole = whole.map_err(|error| {
                TestCaseError::fail(format!(
                    "It refused the transcript of its own recording: {error}. Next: read the transcripts of the harness through Source::TranscriptImport"
                ))
            })?;
            let lines: Vec<&[u8]> = transcript.split_inclusive(|byte| *byte == b'\n').collect();
            let mut parts: Vec<Vec<u8>> = vec![Vec::new()];
            for (at, line) in lines.iter().enumerate() {
                if let Some(part) = parts.last_mut() {
                    part.extend_from_slice(line);
                }
                if at + 1 < lines.len() && cuts[at % cuts.len()] {
                    parts.push(Vec::new());
                }
            }
            let adapter = make();
            let mut resume = None;
            let mut events = Vec::new();
            let mut skipped = Vec::new();
            scene.with(|cx| {
                for (at, part) in parts.iter().enumerate() {
                    let input = match &resume {
                        Some(resume) => Input::resumed(&source, part, resume),
                        None => Input::new(&source, part),
                    };
                    let observed = adapter.observe(input, cx).map_err(|error| {
                        TestCaseError::fail(format!(
                            "It refused part {at} of the transcript of its own recording: {error}. Next: read every part of a transcript that ends at the end of a line"
                        ))
                    })?;
                    events.extend(observed.events);
                    skipped.extend(observed.skipped);
                    resume = observed.resume;
                }
                Ok::<(), TestCaseError>(())
            })?;
            if events != whole.events || skipped != whole.skipped {
                return fail(format!(
                    "In {} parts the transcript gave the events {events:#?} and skipped {skipped:?}, and in one pass the events {:#?} and skipped {:?}. Next: put into the resume what a part needs from the parts before it, and go on from it",
                    parts.len(),
                    whole.events,
                    whole.skipped
                ));
            }
            Ok(())
        },
    );
}

/// No resume names a place of a machine that the transcript holds. The fixture names the places of
/// its transcript, a folder, a host and a user among them, and each is in the transcript. No resume
/// of any pass, of the whole transcript or of its parts cut at any lines, holds one of them as it
/// is written, in hexadecimal digits of its bytes, small or capital, or in base 64, standard or
/// safe for addresses, at any of the three places that its bytes can start within a group of three.
pub fn a_resume_names_no_place_of_a_machine<A: Adapter>(
    make: impl Fn() -> A,
    recording: impl Fn(&Take) -> Recording,
    _controls: impl Fn() -> Controls<A>,
) {
    let adapter = make();
    hold::<A, _>(
        "a_resume_names_no_place_of_a_machine",
        "a resume names no place of a machine",
        "the doc of Resume in crates/hive-adapter/src/observe.rs",
        (
            version(adapter.declaration()),
            fitting_session(),
            scene(),
            proptest::collection::vec(any::<bool>(), 64),
        ),
        |(version, session, scene, cuts)| {
            let take = Take::new(version.clone(), session.clone());
            let recorded = recording(&take);
            let Some(transcript) = &recorded.transcript else {
                return Ok(());
            };
            if recorded.places.is_empty() {
                return fail(String::from(
                    "The recording has a transcript and names no place of a machine in it. Next: name in Recording::places the folders, hosts and users that the transcript holds",
                ));
            }
            for place in &recorded.places {
                if !contains(transcript, place.as_bytes()) {
                    return fail(format!(
                        "The recording names the place {place:?}, which its transcript does not hold. Next: name in Recording::places only texts of the transcript"
                    ));
                }
            }
            let source = Source::TranscriptImport;
            let adapter = make();
            let mut resumes: Vec<(String, Resume)> = Vec::new();
            scene.with(|cx| {
                let whole = adapter.observe(Input::new(&source, transcript), cx);
                if let Ok(Observed {
                    resume: Some(resume),
                    ..
                }) = whole
                {
                    resumes.push((String::from("the whole transcript"), resume));
                }
                let lines: Vec<&[u8]> = transcript.split_inclusive(|byte| *byte == b'\n').collect();
                let mut resume: Option<Resume> = None;
                let mut part = Vec::new();
                for (at, line) in lines.iter().enumerate() {
                    part.extend_from_slice(line);
                    if at + 1 < lines.len() && !cuts[at % cuts.len()] {
                        continue;
                    }
                    let input = match &resume {
                        Some(resume) => Input::resumed(&source, &part, resume),
                        None => Input::new(&source, &part),
                    };
                    resume = adapter
                        .observe(input, cx)
                        .ok()
                        .and_then(|observed| observed.resume);
                    if let Some(resume) = &resume {
                        resumes.push((format!("the part that ends at line {at}"), resume.clone()));
                    }
                    part.clear();
                }
            });
            for (input, observed) in observe_all(&adapter, &recorded, scene)? {
                if let Some(resume) = observed.resume {
                    resumes.push((format!("the input {input}"), resume));
                }
            }
            for place in &recorded.places {
                for (form, written) in spellings(place) {
                    if let Some((after, resume)) = resumes
                        .iter()
                        .find(|(_, resume)| resume.as_str().contains(written.as_str()))
                    {
                        return fail(format!(
                            "The resume {:?} after {after} holds the place {place:?} {form}, as {written:?}. Next: keep in a resume only what the adapter needs to go on, such as how many lines it has read, and read a place again from the transcript",
                            resume.as_str()
                        ));
                    }
                }
            }
            Ok(())
        },
    );
}

/// A declaration names in its tables of writers only kinds of this build, each under the keying
/// that the kind declares: in `Writers::unkeyed` a kind with no key, and in `Writers::unidentified`
/// a kind keyed by its occurrence. It names no source of Hive.
pub fn a_declaration_names_only_kinds_of_this_build_under_their_keying<A: Adapter>(
    make: impl Fn() -> A,
    _recording: impl Fn(&Take) -> Recording,
    _controls: impl Fn() -> Controls<A>,
) {
    let keyings = keyings();
    hold::<A, _>(
        "a_declaration_names_only_kinds_of_this_build_under_their_keying",
        "a declaration names only kinds of this build, each under the keying that the kind declares",
        "the doc of Writers in crates/hive-adapter/src/declare.rs",
        Just(()),
        |()| {
            let adapter = make();
            let writers = &adapter.declaration().writers;
            for (table, map, wanted) in [
                ("unkeyed", &writers.unkeyed, Keying::Unkeyed),
                ("unidentified", &writers.unidentified, Keying::Occurrence),
            ] {
                for (kind, source) in map {
                    let wrong = match keyings.get(kind.as_str()) {
                        None => Some(String::from(
                            "which is no kind of this build, so no event of it is ever written",
                        )),
                        Some(keying) if *keying != wanted => Some(format!(
                            "which the kind declares as {keying:?}, and the table holds only kinds of {wanted:?}"
                        )),
                        Some(_) if *source == Source::Hive => Some(String::from(
                            "with the source hive, which is no source of an adapter",
                        )),
                        Some(_) => None,
                    };
                    if let Some(wrong) = wrong {
                        return fail(format!(
                            "Writers::{table} names {kind} for the source {source:?}, {wrong}. Next: name a kind by its type with KindName::of, in Writers::unkeyed only a kind with no key and in Writers::unidentified only a kind keyed by its occurrence, each for a source of the adapter"
                        ));
                    }
                }
            }
            Ok(())
        },
    );
}

/// Every event names the source of the input it came from, and no kind that only Hive writes. An
/// event of a kind with no key comes only from the source that the declaration names for that
/// kind, and an event of a keyed kind with a made id only from the source named for it where the
/// harness gives no id.
pub fn an_unkeyed_kind_comes_only_from_its_declared_source<A: Adapter>(
    make: impl Fn() -> A,
    recording: impl Fn(&Take) -> Recording,
    _controls: impl Fn() -> Controls<A>,
) {
    let adapter = make();
    hold::<A, _>(
        "an_unkeyed_kind_comes_only_from_its_declared_source",
        "an event of a kind with no key comes only from its declared source",
        OBSERVE,
        (version(adapter.declaration()), any_session(), scene()),
        |(version, session, scene)| {
            let adapter = make();
            let writers = &adapter.declaration().writers;
            let take = Take::new(version.clone(), session.clone());
            let recording = recording(&take);
            let sources = sources(&recording);
            let seen = observe_all(&adapter, &recording, scene)?;
            for ((input, observed), source) in seen.iter().zip(&sources) {
                for event in &observed.events {
                    let kind = event.data.name();
                    let from = match event.data.keying() {
                        Keying::Unkeyed => {
                            Some((declared(&writers.unkeyed, kind), "Writers::unkeyed"))
                        }
                        Keying::Occurrence if !event.id.is_derived() => Some((
                            declared(&writers.unidentified, kind),
                            "Writers::unidentified",
                        )),
                        _ => None,
                    };
                    let wrong = if event.source != *source {
                        Some(format!("names the source {:?}", event.source))
                    } else if generate::ONLY_HIVE.contains(&kind) {
                        Some(String::from("is of a kind that only Hive writes"))
                    } else if let Some((declared, table)) = from
                        && declared != Some(source)
                    {
                        Some(format!("is of a kind that {table} names for {declared:?}"))
                    } else {
                        None
                    };
                    if let Some(wrong) = wrong {
                        return fail(format!(
                            "The input {input} gave an event of {kind} that {wrong}: {event:?}. Next: write each event with the source of its input, never a kind that only Hive writes, and a kind with no key, or a keyed kind with a made id, only from the source that the declaration names for it"
                        ));
                    }
                }
            }
            Ok(())
        },
    );
}

/// The words that an adapter hands over of a request for a permission name a request of the same
/// observation, each request once, and say something; and no event of the observation holds them,
/// since an event takes no words past the sanitizer. A call whose words are shorter than
/// [`SHORT_WORDS`] may read as a word of an event by chance, so it is not looked for.
pub fn the_words_of_a_request_are_handed_over_beside_it_and_in_no_event<A: Adapter>(
    make: impl Fn() -> A,
    recording: impl Fn(&Take) -> Recording,
    _controls: impl Fn() -> Controls<A>,
) {
    let adapter = make();
    hold::<A, _>(
        "the_words_of_a_request_are_handed_over_beside_it_and_in_no_event",
        "the words of a request belong to a request of their observation, and stand in no event",
        OBSERVE,
        (version(adapter.declaration()), any_session(), scene()),
        |(version, session, scene)| {
            let adapter = make();
            let take = Take::new(version.clone(), session.clone());
            for (input, observed) in &observe_all(&adapter, &recording(&take), scene)? {
                let mut named = BTreeSet::new();
                for asked in &observed.asked {
                    let request = observed.events.iter().any(|event| {
                        event.id == asked.request
                            && matches!(event.data, Data::PermissionRequested(_))
                    });
                    let wrong = if !request {
                        "name no permission.requested of the same observation"
                    } else if !named.insert(asked.request) {
                        "are the second of their request"
                    } else if asked.words.trim().is_empty() {
                        "say nothing"
                    } else if asked.words.len() >= SHORT_WORDS
                        && (observed.events.iter()).any(|event| {
                            texts(event).iter().any(|text| text.contains(&asked.words))
                        })
                    {
                        "stand in an event as well"
                    } else {
                        continue;
                    };
                    return fail(format!(
                        "The input {input} gave words of a request that {wrong}: {asked:?}. Next: hand the whole input of the call over in Observed::asked, once, under the id of its permission.requested, and put nothing of it in an event"
                    ));
                }
            }
            Ok(())
        },
    );
}

/// The fewest bytes of the words of a request that are looked for in the events.
const SHORT_WORDS: usize = 8;

/// With nothing launched, every event that names a session names the session that the person
/// started, with the tree that is derived from the harness, the node where the declaration's ids
/// are unique on it only, and the harness's own id; and some event names it.
pub fn a_session_by_hand_has_its_derived_id<A: Adapter>(
    make: impl Fn() -> A,
    recording: impl Fn(&Take) -> Recording,
    _controls: impl Fn() -> Controls<A>,
) {
    let adapter = make();
    hold::<A, _>(
        "a_session_by_hand_has_its_derived_id",
        "a session that the person started has its derived id",
        OBSERVE,
        (version(adapter.declaration()), fitting_session(), scene()),
        |(version, session, scene)| {
            let adapter = make();
            let tree = by_hand_tree(adapter.declaration(), scene, session);
            let take = Take::new(version.clone(), session.clone());
            let seen = observe_all(&adapter, &recording(&take), scene)?;
            in_tree(&seen, tree, "Tree::by_hand")
        },
    );
}

/// Where Hive launched the session, every event that names a session names it with the tree that
/// Hive gave it, and some event names it.
pub fn a_launched_session_has_the_id_hive_gave<A: Adapter>(
    make: impl Fn() -> A,
    recording: impl Fn(&Take) -> Recording,
    _controls: impl Fn() -> Controls<A>,
) {
    let adapter = make();
    hold::<A, _>(
        "a_launched_session_has_the_id_hive_gave",
        "a session that Hive launched has the id Hive gave it",
        OBSERVE,
        (
            version(adapter.declaration()),
            fitting_session(),
            scene(),
            launched(),
        ),
        |(version, session, scene, tree)| {
            let adapter = make();
            let mut scene = scene.clone();
            scene.known.sessions.insert(stored(session)?, *tree);
            let take = Take::new(version.clone(), session.clone());
            let seen = observe_all(&adapter, &recording(&take), &scene)?;
            in_tree(&seen, *tree, "Known::session")
        },
    );
}

/// The recording gives an end of its session where Hive did not end it, and gives none where
/// Hive ended it: the daemon writes that end, as what it meant, whoever saw the process end. It
/// holds for a session by hand and for one that Hive launched, and for every end.
pub fn an_end_hive_caused_is_not_written_by_the_adapter<A: Adapter>(
    make: impl Fn() -> A,
    recording: impl Fn(&Take) -> Recording,
    _controls: impl Fn() -> Controls<A>,
) {
    let adapter = make();
    hold::<A, _>(
        "an_end_hive_caused_is_not_written_by_the_adapter",
        "the adapter writes no end of a session that Hive ended",
        OBSERVE,
        (
            version(adapter.declaration()),
            fitting_session(),
            scene(),
            launched(),
            any::<bool>(),
            generate::every::<EndCause>(),
        ),
        |(version, session, scene, launched, by_hand, cause)| {
            let adapter = make();
            let mut scene = scene.clone();
            let tree = if *by_hand {
                by_hand_tree(adapter.declaration(), &scene, session)
            } else {
                scene.known.sessions.insert(stored(session)?, *launched);
                *launched
            };
            let take = Take::new(version.clone(), session.clone());
            let recording = recording(&take);
            let ended = KindName::of::<session::Ended>();
            let ends = |seen: &[(String, Observed)]| -> Vec<Event> {
                seen.iter()
                    .flat_map(|(_, observed)| observed.events.iter())
                    .filter(|event| {
                        event.data.name() == ended.as_str() && event.session == Some(tree.session)
                    })
                    .cloned()
                    .collect()
            };
            if ends(&observe_all(&adapter, &recording, &scene)?).is_empty() {
                return fail(String::from(
                    "Its recording, where the harness ends the session by itself, gave no end of the session. Next: write the end that the harness reports through session::Ended::reported, under the id derived from the harness's id of the prompt at which the session ended, or under a made id from the source that Writers::unidentified names where the harness names no such prompt, and give a recording whose session ends",
                ));
            }
            scene.known.ended.insert(tree.session, *cause);
            let written = ends(&observe_all(&adapter, &recording, &scene)?);
            if !written.is_empty() {
                return fail(format!(
                    "Hive ended the session as {cause:?}, and the adapter wrote the ends {written:?}. Next: write no end of a session for which Known::ended says what Hive meant"
                ));
            }
            Ok(())
        },
    );
}

/// The recording gives no start of its session where Hive holds a start of it: a session starts
/// once, and its folder is that of the first start of it that Hive took. It holds for a session by
/// hand and for one that Hive launched.
pub fn a_start_hive_holds_is_not_written_again<A: Adapter>(
    make: impl Fn() -> A,
    recording: impl Fn(&Take) -> Recording,
    _controls: impl Fn() -> Controls<A>,
) {
    let adapter = make();
    hold::<A, _>(
        "a_start_hive_holds_is_not_written_again",
        "the adapter writes no second start of a session",
        OBSERVE,
        (
            version(adapter.declaration()),
            fitting_session(),
            scene(),
            launched(),
            any::<bool>(),
        ),
        |(version, session, scene, launched, by_hand)| {
            let adapter = make();
            let mut scene = scene.clone();
            let tree = if *by_hand {
                by_hand_tree(adapter.declaration(), &scene, session)
            } else {
                scene.known.sessions.insert(stored(session)?, *launched);
                *launched
            };
            scene.known.started.insert(tree.session);
            let take = Take::new(version.clone(), session.clone());
            let started = KindName::of::<session::Started>();
            let written: Vec<Event> = observe_all(&adapter, &recording(&take), &scene)?
                .iter()
                .flat_map(|(_, observed)| observed.events.iter())
                .filter(|event| {
                    event.data.name() == started.as_str() && event.session == Some(tree.session)
                })
                .cloned()
                .collect();
            if !written.is_empty() {
                return fail(format!(
                    "Hive held a start of the session, and the adapter wrote the starts {written:?}. Next: write no session.started of a session for which Known::started is true"
                ));
            }
            Ok(())
        },
    );
}

/// The harness's id of the session too long to keep is never cut: no event names a part of it,
/// or a session derived from a part of it, and the reading that needs it is reported as skipped,
/// or the id is left out of an event whose kind allows that.
pub fn an_id_is_never_cut<A: Adapter>(
    make: impl Fn() -> A,
    recording: impl Fn(&Take) -> Recording,
    _controls: impl Fn() -> Controls<A>,
) {
    let adapter = make();
    hold::<A, _>(
        "an_id_is_never_cut",
        "an id is never cut",
        OBSERVE,
        (version(adapter.declaration()), long_session(), scene()),
        |(version, session, scene)| {
            let adapter = make();
            let declaration = adapter.declaration();
            let take = Take::new(version.clone(), session.clone());
            let seen = observe_all(&adapter, &recording(&take), scene)?;
            let cuts = cuts_of(session);
            let stored = stored_form(session);
            let sessions: BTreeSet<SessionId> = (1..=ExternalId::MAX_LEN)
                .filter_map(|len| ExternalId::try_from(stored.get(..len)?.to_owned()).ok())
                .flat_map(|cut| {
                    [None, Some(scene.node)]
                        .map(|node| SessionId::derived(&declaration.harness, node, &cut))
                })
                .collect();
            let mut reported = false;
            for (input, observed) in &seen {
                reported |= observed
                    .skipped
                    .iter()
                    .any(|skipped| matches!(skipped, Skipped::BadId { .. }));
                for event in &observed.events {
                    reported |=
                        event.data.keying() == Keying::Occurrence && event.data.key().is_none();
                    let cut = texts(event).into_iter().find(|text| cuts.contains(text));
                    let derived = event.session.filter(|session| sessions.contains(session));
                    if cut.is_some() || derived.is_some() {
                        return fail(format!(
                            "The input {input} gave an event that names a cut of the harness's id of the session, {}: {event:?}. Next: never cut an id: leave it out where the kind allows that, and otherwise drop the reading and report it as Skipped::BadId",
                            cut.map_or_else(
                                || format!("the session {derived:?} derived from one"),
                                |cut| format!("{cut:?}")
                            )
                        ));
                    }
                }
            }
            if !reported {
                return fail(String::from(
                    "The harness's id of the session is too long to keep, and no reading was reported as Skipped::BadId, and no keyed event left its key out. Next: report the reading that needs an id that is no external id as Skipped::BadId",
                ));
            }
            Ok(())
        },
    );
}

/// The adapter reaches its harness on at least one level, every capability on at least one, and
/// each on a level that the declaration names; and each range of tested versions runs from its
/// first to its last.
pub fn every_capability_is_reached_on_a_level_the_adapter_has<A: Adapter>(
    make: impl Fn() -> A,
    _recording: impl Fn(&Take) -> Recording,
    _controls: impl Fn() -> Controls<A>,
) {
    hold::<A, _>(
        "every_capability_is_reached_on_a_level_the_adapter_has",
        "every capability is reached on a level the adapter has",
        DECLARATION,
        Just(()),
        |()| {
            let adapter = make();
            let declaration = adapter.declaration();
            if declaration.levels.is_empty() {
                return fail(String::from(
                    "It declares no level. Next: name the levels that reach the harness in Declaration::levels",
                ));
            }
            for (capability, levels) in &declaration.capabilities {
                if levels.is_empty() || !levels.is_subset(&declaration.levels) {
                    return fail(format!(
                        "It reaches {capability:?} on {levels:?}, and it has the levels {:?}. Next: name for each capability the levels of Declaration::levels that reach it, at least one",
                        declaration.levels
                    ));
                }
            }
            for range in &declaration.tested {
                if range.first > range.last {
                    return fail(format!(
                        "Its range of tested versions {range:?} runs backwards. Next: make each range with VersionRange::new"
                    ));
                }
            }
            Ok(())
        },
    );
}

/// A point lets an answer do no more than the most that the rule list lets it do there
/// ([`Point::most`]), so no rewrite at the point of a permission; start no use of a template at any
/// point, since a hook waits for its answer; more than let what passes go on
/// only where the harness has hooks that can block or rewrite; and rewrite a tool's result only
/// where a hook can change the result of the harness's own tools.
pub fn a_point_lets_an_answer_do_only_what_its_harness_can<A: Adapter>(
    make: impl Fn() -> A,
    _recording: impl Fn(&Take) -> Recording,
    _controls: impl Fn() -> Controls<A>,
) {
    hold::<A, _>(
        "a_point_lets_an_answer_do_only_what_its_harness_can",
        "a point lets an answer do only what its harness can",
        DECLARATION,
        Just(()),
        |()| {
            let adapter = make();
            let declaration = adapter.declaration();
            for (point, can) in &declaration.points {
                let more = *can != Can::default();
                let wrong = if !can.within(point.most()) {
                    Some(
                        "the most that an answer may do at the point is less (Point::most): a rewrite at the point of a permission is a yes in the harness's own form",
                    )
                } else if can.start {
                    Some("a hook waits for its answer, so it starts no template")
                } else if more && !declaration.can(Capability::BlockingHooks) {
                    Some("the harness has no hooks that can block or rewrite")
                } else if *point == Point::ToolResultBack
                    && can.rewrite
                    && !declaration.can(Capability::RewriteOwnToolResult)
                {
                    Some("a hook cannot change the result of the harness's own tools")
                } else {
                    None
                };
                if let Some(wrong) = wrong {
                    return fail(format!(
                        "It lets an answer at {point:?} do {can:?}, and {wrong}. Next: let an answer do at a point no more than Point::most and what the harness's hooks can do, and declare the capability where it can"
                    ));
                }
            }
            Ok(())
        },
    );
}

/// The recording observed under two clocks at two times, with one seed, gives one text of each
/// event once the clock's own time is marked: the time of an event and the time of a made id are
/// the harness's where it stated one, and the clock's otherwise, and never another clock's.
pub fn the_adapter_reads_no_clock_but_its_own<A: Adapter>(
    make: impl Fn() -> A,
    recording: impl Fn(&Take) -> Recording,
    _controls: impl Fn() -> Controls<A>,
) {
    let adapter = make();
    hold::<A, _>(
        "the_adapter_reads_no_clock_but_its_own",
        "the adapter reads time and randomness only through cx",
        OBSERVE,
        (
            version(adapter.declaration()),
            fitting_session(),
            scene(),
            generate::timestamp(),
        ),
        |(version, session, scene, other)| {
            let take = Take::new(version.clone(), session.clone());
            let recording = recording(&take);
            let mut later = scene.clone();
            later.at = *other;
            let marked = |scene: &Scene| -> Result<Vec<(String, Vec<Value>)>, TestCaseError> {
                Ok(observe_all(&make(), &recording, scene)?
                    .into_iter()
                    .map(|(input, observed)| {
                        let events = observed
                            .events
                            .iter()
                            .map(|event| mark(event, scene.at))
                            .collect();
                        (input, events)
                    })
                    .collect())
            };
            let (one, two) = (marked(scene)?, marked(&later)?);
            for ((input, one), (_, two)) in one.iter().zip(&two) {
                if one != two {
                    return fail(format!(
                        "The input {input} gave {one:#?} under a clock at {} and {two:#?} under one at {other}, with the clock's own time marked. Next: take the time of an event from the harness where it states one, and from cx.clock otherwise, and make ids with hive_core::clock::draw from cx",
                        scene.at
                    ));
                }
            }
            Ok(())
        },
    );
}

/// An adapter reads every line of its recording's transcript as what was said, or as a record that
/// it knows, or it reads no conversations and gives nothing for any line. What it gives of a line is
/// the same again, whichever lines came before.
pub fn every_line_of_a_recording_is_known_where_conversations_are_read<A: Adapter>(
    make: impl Fn() -> A,
    recording: impl Fn(&Take) -> Recording,
    _controls: impl Fn() -> Controls<A>,
) {
    let adapter = make();
    hold::<A, _>(
        "every_line_of_a_recording_is_known_where_conversations_are_read",
        "each line of a transcript is read as what was said or as a record that the adapter knows",
        READ_LINE,
        (version(adapter.declaration()), fitting_session()),
        |(version, session)| {
            let take = Take::new(version.clone(), session.clone());
            let Some(transcript) = recording(&take).transcript else {
                return Ok(());
            };
            let adapter = make();
            let reads = adapter.read_line(b"", Whose::Session).is_some();
            let lines: Vec<&[u8]> = transcript.split(|byte| *byte == b'\n').collect();
            for whose in [Whose::Session, Whose::Worker] {
                let read: Vec<Option<Line>> = lines
                    .iter()
                    .map(|line| adapter.read_line(line, whose))
                    .collect();
                for (at, (line, read)) in lines.iter().zip(&read).enumerate() {
                    if read.is_some() != reads {
                        return fail(format!(
                            "It reads conversations: {reads}, and line {at} of the transcript of its own recording gave {read:?}. Next: give None for every line or for none"
                        ));
                    }
                    if let Some(Line::Unknown { .. } | Line::NoJson) = read {
                        return fail(format!(
                            "Line {at} of the transcript of its own recording gave {read:?}. Next: read the form of the line, or pass it over as a record of the harness's own"
                        ));
                    }
                    if let Some(Line::Items(items)) = read
                        && let Some(part) = items
                            .iter()
                            .find(|said| matches!(said.what, What::Unknown { .. }))
                    {
                        return fail(format!(
                            "Line {at} of the transcript of its own recording gave {part:?}. Next: read the form of this part of the line"
                        ));
                    }
                    if *read == Some(Line::Items(Vec::new())) {
                        return fail(format!(
                            "Line {at} of the transcript of its own recording gave no item. Next: give Line::Passed for a line in which nothing was said"
                        ));
                    }
                    if make().read_line(line, whose) != *read {
                        return fail(format!(
                            "Line {at} of the transcript of its own recording, read alone, gave another answer than after the lines before it. Next: keep no state between two lines"
                        ));
                    }
                }
            }
            Ok(())
        },
    );
}

/// A line that is no JSON, among them each line of the recording cut before its end, is said to be
/// none, and JSON of a form that no harness writes is said to be unknown. No bytes are refused.
pub fn a_line_that_is_not_known_is_said_to_be_so<A: Adapter>(
    make: impl Fn() -> A,
    recording: impl Fn(&Take) -> Recording,
    _controls: impl Fn() -> Controls<A>,
) {
    let adapter = make();
    if adapter.read_line(b"", Whose::Session).is_none() {
        return;
    }
    hold::<A, _>(
        "a_line_that_is_not_known_is_said_to_be_so",
        "a line that is no JSON or that the adapter does not know is said to be so and never passed over",
        READ_LINE,
        (
            version(adapter.declaration()),
            fitting_session(),
            proptest::collection::vec(any::<u8>(), 1..64),
            "[a-z]{1,12}",
            any::<proptest::sample::Index>(),
        ),
        |(version, session, bytes, word, cut)| {
            let adapter = make();
            let is_json = serde_json::from_slice::<Value>(bytes).is_ok();
            let blank = bytes.iter().all(u8::is_ascii_whitespace);
            let read = adapter.read_line(bytes, Whose::Session);
            if !is_json && !blank && read != Some(Line::NoJson) {
                return fail(format!(
                    "The bytes {bytes:?}, which are no JSON, gave {read:?}. Next: give Line::NoJson"
                ));
            }
            let form = format!("{{\"no-harness-writes\":\"{word}\"}}");
            for json in [form.as_str(), "7", "null", "[]", "{}"] {
                let read = adapter.read_line(json.as_bytes(), Whose::Session);
                if !matches!(read, Some(Line::Unknown { .. })) {
                    return fail(format!(
                        "The line {json}, which no harness writes, gave {read:?}. Next: give Line::Unknown"
                    ));
                }
            }
            let take = Take::new(version.clone(), session.clone());
            let transcript = recording(&take).transcript.unwrap_or_default();
            for line in transcript.split(|byte| *byte == b'\n') {
                // A line cut before its end is no JSON: every line of a transcript is an object.
                if line.len() < 2 {
                    continue;
                }
                let cut = &line[..1 + cut.index(line.len() - 1)];
                let read = adapter.read_line(cut, Whose::Session);
                if read != Some(Line::NoJson) {
                    return fail(format!(
                        "A line of its own recording, cut after {} of its {} bytes, gave {read:?}. Next: give Line::NoJson",
                        cut.len(),
                        line.len()
                    ));
                }
            }
            Ok(())
        },
    );
}

/// An input gives a token only where it reported a version of its harness that the adapter was
/// tested against, and then the token of that version, which the declaration gives; under a
/// version that is not tested, or none, no input gives one. Every ask comes with a token.
pub fn an_input_gives_only_the_token_of_the_tested_version_it_reported<A: Adapter>(
    make: impl Fn() -> A,
    recording: impl Fn(&Take) -> Recording,
    _controls: impl Fn() -> Controls<A>,
) {
    let adapter = make();
    hold::<A, _>(
        "an_input_gives_only_the_token_of_the_tested_version_it_reported",
        "an input gives only the token of the tested version it reported, and an ask comes with it",
        "the doc of Observed::tested in crates/hive-adapter/src/observe.rs",
        (version(adapter.declaration()), any_session(), scene()),
        |(version, session, scene)| {
            let adapter = make();
            let declaration = adapter.declaration();
            let take = Take::new(version.clone(), session.clone());
            let expected = version
                .as_ref()
                .and_then(|version| declaration.tested(version).ok());
            for (input, observed) in observe_all(&adapter, &recording(&take), scene)? {
                if observed.ask.is_some() && observed.tested.is_none() {
                    return fail(format!(
                        "The input {input} gave an ask and no token. Next: give an ask only with the token of the tested version that the input reported, in Observed::tested"
                    ));
                }
                let Some(token) = &observed.tested else {
                    continue;
                };
                if Some(token) != expected.as_ref() || !declaration.gives(token) {
                    return fail(format!(
                        "The input {input}, of a harness that reports the version {version:?}, gave the token {token:?}, and the token of that version is {expected:?}. Next: give in Observed::tested only the token that Declaration::tested gives for the version that the input reported, and none where that version is not tested or none was reported"
                    ));
                }
            }
            Ok(())
        },
    );
}

/// The fixture says whether the adapter controls, and the adapter does as it says: an adapter that
/// only observes gives no control, and one that controls gives one, in every adapter that the
/// fixture makes.
pub fn an_adapter_controls_as_its_fixture_says<A: Adapter>(
    make: impl Fn() -> A,
    _recording: impl Fn(&Take) -> Recording,
    controls: impl Fn() -> Controls<A>,
) {
    hold::<A, _>(
        "an_adapter_controls_as_its_fixture_says",
        "an adapter controls as its fixture says",
        CONTROL,
        Just(()),
        |()| {
            let (says, given) = match controls() {
                Controls::No => (false, false),
                Controls::Yes { adapter, .. } => (true, adapter.control().is_some()),
            };
            let made = make().control().is_some();
            if made != says || given != says {
                return fail(format!(
                    "The fixture says that the adapter {} its harness, and Adapter::control gives {} of the adapter that make gives and {} of the adapter of the fixture. Next: give the suite Controls::Yes, with the stand-in harness that the control reaches, exactly where the adapter controls",
                    if says { "controls" } else { "does not control" },
                    if made { "one" } else { "none" },
                    if given { "one" } else { "none" }
                ));
            }
            Ok(())
        },
    );
}

/// The call that asks the installed harness for its version gives the token of that version where
/// the declaration tested it, `Untested` naming it where it did not, and an error of the harness
/// where the harness reports no version. It starts no process.
pub fn the_installed_harness_gives_a_token_only_for_a_tested_version<A: Adapter>(
    make: impl Fn() -> A,
    _recording: impl Fn(&Take) -> Recording,
    controls: impl Fn() -> Controls<A>,
) {
    let declared = make().declaration().clone();
    hold::<A, _>(
        "the_installed_harness_gives_a_token_only_for_a_tested_version",
        "the installed harness gives a token for a tested version and for no other",
        CONTROL,
        version(&declared),
        |installed| {
            let Some((adapter, harness)) = controlled(&controls) else {
                return Ok(());
            };
            let control = control_of(&adapter)?;
            let declaration = adapter.declaration();
            harness.install(installed.clone());
            let given = control.installed();
            let right = match (installed, &given) {
                (Some(version), Ok(token)) => {
                    declaration.tested(version).as_ref() == Ok(token) && declaration.gives(token)
                }
                (Some(version), Err(ControlError::Untested(untested))) => {
                    declaration.tested(version).is_err() && untested.version == *version
                }
                (None, Err(ControlError::Harness(_))) => true,
                _ => false,
            };
            if !right {
                return fail(format!(
                    "With the version {installed:?} installed, Control::installed gave {given:?}. Next: ask the harness for its version, and give the token that Declaration::tested gives for it, ControlError::Untested where it is not tested, and ControlError::Harness where the harness reports none"
                ));
            }
            if !harness.running().is_empty() {
                return fail(format!(
                    "Control::installed left the processes {:?}. Next: ask for the version without starting a session",
                    harness.running()
                ));
            }
            Ok(())
        },
    );
}

/// Every call that changes a session, with a token that the declaration does not give, is refused
/// with `Untested` and sends nothing: a launch, each carry-over, each steer and a stop of a session
/// that runs under a tested version.
pub fn a_call_with_a_token_the_declaration_does_not_give_sends_nothing<A: Adapter>(
    make: impl Fn() -> A,
    _recording: impl Fn(&Take) -> Recording,
    controls: impl Fn() -> Controls<A>,
) {
    let declared = make().declaration().clone();
    hold::<A, _>(
        "a_call_with_a_token_the_declaration_does_not_give_sends_nothing",
        "a call with a token that the declaration does not give is refused and sends nothing",
        CONTROL,
        (tested_version(&declared), forged(&declared), calls()),
        |(installed, forged, calls)| {
            let Some((adapter, harness)) = controlled(&controls) else {
                return Ok(());
            };
            let calls = &calls.at(harness.as_ref());
            let control = control_of(&adapter)?;
            let declaration = adapter.declaration();
            let (_, launched) = launched_at(control, harness.as_ref(), installed, calls)?;
            for token in forged.iter().filter(|token| !declaration.gives(token)) {
                for call in calls.all() {
                    refused(
                        harness.as_ref(),
                        || calls.send(control, &launched.reach, token, call),
                        |error| matches!(error, ControlError::Untested(_)),
                    )
                    .map_err(|what| {
                        TestCaseError::fail(format!(
                            "{} with the token {token:?}, which its declaration does not give, {what}. Next: refuse a token that Declaration::gives does not give with ControlError::Untested, before anything is sent",
                            calls.describe(call)
                        ))
                    })?;
                }
            }
            Ok(())
        },
    );
}

/// A token of another version than the harness reported is refused with `Untested`, naming the
/// harness's version: a launch and a carry-over where the installed harness reports another
/// version leave no process, and one that reports none is refused as an error of the harness; a
/// steer and a stop of a session that runs under another tested version send nothing.
pub fn a_call_with_a_token_of_another_version_than_the_harness_sends_nothing<A: Adapter>(
    make: impl Fn() -> A,
    _recording: impl Fn(&Take) -> Recording,
    controls: impl Fn() -> Controls<A>,
) {
    let declared = make().declaration().clone();
    hold::<A, _>(
        "a_call_with_a_token_of_another_version_than_the_harness_sends_nothing",
        "a call with a token of another version than the harness reported is refused",
        CONTROL,
        (
            tested_version(&declared),
            version(&declared),
            tested_version(&declared),
            calls(),
        ),
        |(token_of, other, session_of, calls)| {
            let Some((adapter, harness)) = controlled(&controls) else {
                return Ok(());
            };
            let calls = &calls.at(harness.as_ref());
            let control = control_of(&adapter)?;
            let declaration = adapter.declaration();
            if other.as_ref() != Some(token_of) {
                harness.install(Some(token_of.clone()));
                let token = installed_token(control)?;
                harness.install(other.clone());
                let reach = Reach::new(String::new());
                for call in calls.all() {
                    if !matches!(call, Call::Launch | Call::Carry(_)) {
                        continue;
                    }
                    let running = harness.running();
                    let error = calls.send(control, &reach, &token, call).err();
                    let right = match (&error, other) {
                        (Some(ControlError::Untested(untested)), Some(other)) => {
                            untested.version == *other
                        }
                        (Some(ControlError::Harness(_)), None) => true,
                        (Some(ControlError::Cannot), _) => calls
                            .needs(call)
                            .is_some_and(|needs| !declaration.can(needs)),
                        _ => false,
                    };
                    if !right || harness.running() != running {
                        return fail(format!(
                            "{} with a token of {token_of}, where the installed harness reports {other:?}, gave {error:?} and left the processes {:?}, where {running:?} ran before. Next: compare the token with the version that the harness reports as it starts, refuse another with ControlError::Untested naming it, and none with ControlError::Harness, and leave no process",
                            calls.describe(call),
                            harness.running()
                        ));
                    }
                }
            }
            if session_of != token_of {
                let (_, launched) = launched_at(control, harness.as_ref(), session_of, calls)?;
                harness.install(Some(token_of.clone()));
                let token = installed_token(control)?;
                for call in calls.all() {
                    if !matches!(call, Call::Steer(_) | Call::Stop) {
                        continue;
                    }
                    refused(
                        harness.as_ref(),
                        || calls.send(control, &launched.reach, &token, call),
                        |error| {
                            matches!(error, ControlError::Untested(untested) if untested.version == *session_of)
                        },
                    )
                    .map_err(|what| {
                        TestCaseError::fail(format!(
                            "{} of a session whose harness reported {session_of}, with the token of {token_of}, {what}. Next: compare the token's version with the version that the session's harness reported, and refuse another with ControlError::Untested naming the session's version, before anything is sent",
                            calls.describe(call)
                        ))
                    })?;
                }
            }
            Ok(())
        },
    );
}

/// A steer or a carry-over that needs a capability that the declaration does not name is refused
/// with `Cannot` and sends nothing, and a steer that the harness can do, with the token of the
/// session, reaches the harness. Where the sessions of the stand-in ask, an answer to what the
/// session did not ask, and a second answer to what it asked, are refused with `Gone` and send
/// nothing.
pub fn a_steer_the_harness_cannot_do_sends_nothing<A: Adapter>(
    make: impl Fn() -> A,
    _recording: impl Fn(&Take) -> Recording,
    controls: impl Fn() -> Controls<A>,
) {
    let declared = make().declaration().clone();
    hold::<A, _>(
        "a_steer_the_harness_cannot_do_sends_nothing",
        "a steer that the harness cannot do is refused and sends nothing",
        CONTROL,
        (tested_version(&declared), calls()),
        |(installed, calls)| {
            let Some((adapter, harness)) = controlled(&controls) else {
                return Ok(());
            };
            let calls = &calls.at(harness.as_ref());
            let control = control_of(&adapter)?;
            let declaration = adapter.declaration();
            let (token, launched) = launched_at(control, harness.as_ref(), installed, calls)?;
            for call in calls.all() {
                let send = || calls.send(control, &launched.reach, &token, call);
                match (call, calls.needs(call)) {
                    (_, Some(needs)) if !declaration.can(needs) => {
                        refused(harness.as_ref(), send, |error| {
                            matches!(error, ControlError::Cannot)
                        })
                        .map_err(|what| {
                            TestCaseError::fail(format!(
                                "{}, which needs {needs:?}, a capability that its declaration does not name, {what}. Next: refuse a call whose capability the declaration does not name with ControlError::Cannot, before anything is sent",
                                calls.describe(call)
                            ))
                        })?;
                    }
                    (Call::Steer(at), _) => {
                        let asking = calls
                            .steers
                            .get(at)
                            .and_then(Asking::of)
                            .filter(|_| harness.asks());
                        let gone = |of: &str| {
                            refused(harness.as_ref(), send, |error| {
                                matches!(error, ControlError::Gone)
                            })
                            .map_err(|what| {
                                TestCaseError::fail(format!(
                                    "{}, an answer to what {of}, {what}. Next: refuse an answer whose request the session did not ask, or that was answered, with ControlError::Gone, before anything is sent",
                                    calls.describe(call)
                                ))
                            })
                        };
                        if let Some(asking) = &asking {
                            gone("the session did not ask")?;
                            harness.ask(&launched.harness_id, asking);
                        }
                        let before = harness.reached();
                        let sent = send();
                        let after = harness.reached();
                        if sent.is_err() || after.len() <= before.len() {
                            return fail(format!(
                                "{}, which its harness can do, with the token of the session, gave {:?} and reached the harness with {:?}. Next: send the session a steer that the declaration names",
                                calls.describe(call),
                                sent.err(),
                                after.get(before.len()..).unwrap_or_default()
                            ));
                        }
                        if asking.is_some() {
                            gone("was answered")?;
                        }
                    }
                    _ => {}
                }
            }
            Ok(())
        },
    );
}

/// A launch leaves a process of its session, and a stop of the session leaves none.
pub fn a_stop_leaves_no_process_of_the_session<A: Adapter>(
    make: impl Fn() -> A,
    _recording: impl Fn(&Take) -> Recording,
    controls: impl Fn() -> Controls<A>,
) {
    let declared = make().declaration().clone();
    hold::<A, _>(
        "a_stop_leaves_no_process_of_the_session",
        "a stop leaves no process of the session",
        CONTROL,
        (tested_version(&declared), calls()),
        |(installed, calls)| {
            let Some((adapter, harness)) = controlled(&controls) else {
                return Ok(());
            };
            let calls = &calls.at(harness.as_ref());
            let control = control_of(&adapter)?;
            let (token, launched) = launched_at(control, harness.as_ref(), installed, calls)?;
            if harness.running().is_empty() {
                return fail(String::from(
                    "A launch that succeeded left no process of the session. Next: start the harness in Control::launch, and give the suite a stand-in that shows its processes",
                ));
            }
            let stopped = control.stop(&launched.reach, &token);
            if stopped.is_err() || !harness.running().is_empty() {
                return fail(format!(
                    "The stop of the session gave {:?} and left the processes {:?}. Next: end every process of the session in Control::stop",
                    stopped.err(),
                    harness.running()
                ));
            }
            Ok(())
        },
    );
}

/// A carry-over of each kind that the declaration grants goes through with the token of the
/// installed tested version: a resume where it names `Resume`, a fork where it names `Fork`, and a
/// fresh session from a handoff and from a pack always. Each carries over a session that Hive
/// launched and stopped, and runs its session under the id that Hive gave: a resume under the
/// harness's id of the session that it takes up again, and a fork or a fresh session under the id
/// that its launch gives the harness, where the harness takes one, and under an id of its own
/// otherwise. Each reaches the harness, and a stop of its session leaves no process of it.
///
/// A fresh session is given a brief that is not empty, since the brief is what it carries over. One
/// with an empty brief carries nothing over, so an adapter may refuse it: then nothing reaches the
/// harness and no process of it runs. An adapter that takes it is held to the rest as well.
pub fn a_carry_over_runs_its_session_under_the_id_hive_gave<A: Adapter>(
    make: impl Fn() -> A,
    _recording: impl Fn(&Take) -> Recording,
    controls: impl Fn() -> Controls<A>,
) {
    let declared = make().declaration().clone();
    hold::<A, _>(
        "a_carry_over_runs_its_session_under_the_id_hive_gave",
        "a carry-over that the declaration grants runs its session under the id that Hive gave, and a stop leaves no process of it",
        "the doc of Control, of CarryOver and of Launch in crates/hive-adapter/src/control.rs",
        (tested_version(&declared), carried_over()),
        |(installed, (calls, [fork, handoff, pack, empty]))| {
            let Some((adapter, harness)) = controlled(&controls) else {
                return Ok(());
            };
            let calls = &calls.at(harness.as_ref());
            let control = control_of(&adapter)?;
            let declaration = adapter.declaration();
            harness.install(Some(installed.clone()));
            let token = installed_token(control)?;
            let launched = control
                .launch(
                    calls.launch_given(calls.session, declaration),
                    &token,
                    Arc::new(Collected::default()),
                )
                .map_err(|error| {
                    TestCaseError::fail(format!(
                        "A launch with the token of the installed harness, of the tested version {installed}, gave {error:?}. Next: launch a session where the token is the installed harness's"
                    ))
                })?;
            let stopped = control.stop(&launched.reach, &token);
            if stopped.is_err() || !harness.running().is_empty() {
                return fail(format!(
                    "The stop of the session that Hive launched, before it was carried over, gave {stopped:?} and left the processes {:?}. Next: end every process of the session in Control::stop",
                    harness.running()
                ));
            }
            let from = launched.harness_id;
            let mut carries = Vec::new();
            if declaration.can(Capability::Resume) {
                carries.push(CarryOver::Resume {
                    launch: calls.launch(calls.session),
                    from: from.clone(),
                    fork: false,
                });
            }
            if declaration.can(Capability::Fork) {
                carries.push(CarryOver::Resume {
                    launch: calls.launch_given(*fork, declaration),
                    from: from.clone(),
                    fork: true,
                });
            }
            for (how, session) in [(CarryHow::Handoff, handoff), (CarryHow::Pack, pack)] {
                carries.push(fresh(calls.launch_given(*session, declaration), how));
            }
            let mut launch = calls.launch_given(*empty, declaration);
            launch.brief.clear();
            carries.push(CarryOver::Fresh {
                launch,
                how: CarryHow::Handoff,
            });
            let mut ids = BTreeSet::from([from]);
            for carry in carries {
                let what = told(&carry);
                let given = under(&carry).cloned();
                let new = !matches!(carry, CarryOver::Resume { fork: false, .. });
                let may_be_refused =
                    matches!(&carry, CarryOver::Fresh { launch, .. } if launch.brief.is_empty());
                let (running, reached) = (harness.running(), harness.reached());
                let carried = match control.carry(carry, &token, Arc::new(Collected::default())) {
                    Ok(carried) => carried,
                    Err(error) if may_be_refused => {
                        let (now, runs) = (harness.reached(), harness.running());
                        if now.len() != reached.len() || runs != running {
                            return fail(format!(
                                "{what}, whose brief is empty, was refused with {error:?}, and reached the harness with {:?} and left the processes {runs:?}, where {running:?} ran before. Next: refuse a carry-over before anything of it reaches the harness",
                                now.get(reached.len()..).unwrap_or_default()
                            ));
                        }
                        continue;
                    }
                    Err(error) => {
                        return fail(format!(
                            "{what}, which the declaration grants, with the token of the installed harness, of the tested version {installed}, gave {error:?}. Next: carry a session over by every kind that the declaration grants, where the token is the installed harness's"
                        ));
                    }
                };
                let id = &carried.harness_id;
                let wrong = match &given {
                    Some(given) if id != given => Some(format!("Hive gave it {given:?}")),
                    None if new && ids.contains(id) => {
                        Some(String::from("an earlier session of the case had that id"))
                    }
                    _ => None,
                };
                if let Some(wrong) = wrong {
                    return fail(format!(
                        "{what} runs its session under the harness's id {id:?}, and {wrong}. Next: take a resumed session up again under the harness's id of the session that it resumes (CarryOver::Resume::from), and start a fork or a fresh session as a session of its own, under the id that its launch gives the harness where the harness takes one (Launch::harness_id)"
                    ));
                }
                if harness.reached().len() <= reached.len() {
                    return fail(format!(
                        "{what} runs its session under the harness's id {id:?} and reached the harness with nothing. Next: start the session in Control::carry, as a launch starts one"
                    ));
                }
                let stopped = control.stop(&carried.reach, &token);
                if stopped.is_err() || harness.running() != running {
                    return fail(format!(
                        "{what} gave a session whose stop, with its reach and its token, gave {stopped:?} and left the processes {:?}, where {running:?} ran before the carry-over. Next: give from Control::carry the reach of the session that it started, and end every process of the session in Control::stop",
                        harness.running()
                    ));
                }
                ids.insert(carried.harness_id);
            }
            Ok(())
        },
    );
}

/// Taking a session up again changes nothing of it: its processes stay as they were, and it is
/// stopped with its token as before.
pub fn taking_a_session_up_again_changes_nothing_of_it<A: Adapter>(
    make: impl Fn() -> A,
    _recording: impl Fn(&Take) -> Recording,
    controls: impl Fn() -> Controls<A>,
) {
    let declared = make().declaration().clone();
    hold::<A, _>(
        "taking_a_session_up_again_changes_nothing_of_it",
        "taking a session up again changes nothing of it",
        CONTROL,
        (tested_version(&declared), calls()),
        |(installed, calls)| {
            let Some((adapter, harness)) = controlled(&controls) else {
                return Ok(());
            };
            let calls = &calls.at(harness.as_ref());
            let control = control_of(&adapter)?;
            let (token, launched) = launched_at(control, harness.as_ref(), installed, calls)?;
            let running = harness.running();
            let again = control.reattach(&launched.reach, Arc::new(Collected::default()));
            if again.is_err() || harness.running() != running {
                return fail(format!(
                    "Taking the session up again gave {:?}, and its processes were {running:?} before and {:?} after. Next: take a session up again from its reach without changing it",
                    again.err(),
                    harness.running()
                ));
            }
            let stopped = control.stop(&launched.reach, &token);
            if stopped.is_err() {
                return fail(format!(
                    "After the session was taken up again, its stop with its token gave {:?}. Next: keep in the reach what a session needs, so that it is steered as before",
                    stopped.err()
                ));
            }
            Ok(())
        },
    );
}

// What the tests share.

/// What Hive knows in a test: the sessions it launched, how it ended them, and the sessions whose
/// start it holds.
#[derive(Clone, Default, Debug)]
struct Facts {
    sessions: BTreeMap<ExternalId, Tree>,
    ended: BTreeMap<SessionId, EndCause>,
    started: BTreeSet<SessionId>,
}

impl Known for Facts {
    fn session(&self, harness_id: &ExternalId) -> Option<Tree> {
        self.sessions.get(harness_id).copied()
    }

    fn ended(&self, session: SessionId) -> Option<EndCause> {
        self.ended.get(&session).copied()
    }

    fn started(&self, session: SessionId) -> bool {
        self.started.contains(&session)
    }
}

/// The world of one observing: the node, the time of the clock, the seed of the source, and what
/// Hive knows.
#[derive(Clone, Debug)]
struct Scene {
    node: NodeId,
    at: Timestamp,
    seed: u64,
    known: Facts,
}

impl Scene {
    /// Runs this with a context of a fresh clock at the scene's time and a fresh source of the
    /// scene's seed, so that every run of one scene reads one time and one sequence.
    fn with<T>(&self, run: impl FnOnce(&Cx<'_>) -> T) -> T {
        let clock = SimulatedClock::new(self.at);
        let entropy = SeededEntropy::new(self.seed);
        run(&Cx::new(self.node, &clock, &entropy, &self.known))
    }
}

/// Every input of a recording observed in order, with one context, each named by its place and
/// source, and with the version that the recording states beside an input of its source
/// ([`Recording::stated`]). The transcript, where there is one, comes last, in one pass. An input
/// the adapter refuses fails the case, since it is of the adapter's own recording.
fn observe_all<A: Adapter>(
    adapter: &A,
    recording: &Recording,
    scene: &Scene,
) -> Result<Vec<(String, Observed)>, TestCaseError> {
    let transcript = recording
        .transcript
        .as_ref()
        .map(|bytes| (Source::TranscriptImport, bytes.clone()));
    let inputs: Vec<&(Source, Vec<u8>)> =
        recording.inputs.iter().chain(transcript.as_ref()).collect();
    scene.with(|cx| {
        inputs
            .into_iter()
            .enumerate()
            .map(|(at, (source, bytes))| {
                let name = format!("{at} of the source {}", source.as_str());
                let input =
                    Input::new(source, bytes).with_stated(recording.stated_beside(source));
                adapter
                    .observe(input, cx)
                    .map(|observed| (name.clone(), observed))
                    .map_err(|error| {
                        TestCaseError::fail(format!(
                            "It refused the input {name} of its own recording: {error}. Next: read every source that the harness's recording comes through"
                        ))
                    })
            })
            .collect()
    })
}

/// That every event that names a session names it with this tree, and that some event does.
fn in_tree(seen: &[(String, Observed)], tree: Tree, by: &str) -> Result<(), TestCaseError> {
    let mut named = false;
    for (input, observed) in seen {
        for event in &observed.events {
            let Some(session) = event.session else {
                continue;
            };
            named = true;
            let found = (event.run, event.agent, session);
            if found != (Some(tree.run), Some(tree.agent), tree.session) {
                return fail(format!(
                    "The input {input} gave an event in the run {:?}, the agent {:?} and the session {session}, and the session's tree is {tree:?}, which {by} gives: {event:?}. Next: name the session of an input with the tree that {by} gives",
                    event.run, event.agent
                ));
            }
        }
    }
    if named {
        Ok(())
    } else {
        fail(String::from(
            "Its recording gave no event that names the session. Next: give a recording of a whole session, and write the events of the session with the session in their envelope",
        ))
    }
}

/// The source that a table of writers names for a kind, by its stored name.
fn declared<'a>(writers: &'a BTreeMap<KindName, Source>, kind: &str) -> Option<&'a Source> {
    writers
        .iter()
        .find(|(name, _)| name.as_str() == kind)
        .map(|(_, source)| source)
}

/// The source of each input of a recording, in the order that [`observe_all`] observes them.
fn sources(recording: &Recording) -> Vec<Source> {
    let transcript = recording
        .transcript
        .as_ref()
        .map(|_| Source::TranscriptImport);
    recording
        .inputs
        .iter()
        .map(|(source, _)| source.clone())
        .chain(transcript)
        .collect()
}

/// The tree of a session by hand, for the harness's id of a take, which fits.
fn by_hand_tree(declaration: &Declaration, scene: &Scene, session: &str) -> Tree {
    let id = ExternalId::from_reported(session)
        .unwrap_or_else(|error| panic!("a fitting session is an external id: {error:?}"));
    Tree::by_hand(
        &declaration.harness,
        declaration.session_ids,
        scene.node,
        &id,
    )
}

/// The stored form of the harness's id of a take, which fits.
fn stored(session: &str) -> Result<ExternalId, TestCaseError> {
    ExternalId::from_reported(session)
        .map_err(|error| TestCaseError::fail(format!("a fitting session: {error:?}")))
}

/// A token of a version that the declaration was tested against, where it was tested at all: the
/// token that an input of that version gives the daemon in `Observed::tested`, as
/// [`an_input_gives_only_the_token_of_the_tested_version_it_reported`] holds.
fn tested(declaration: &Declaration) -> Option<Tested> {
    declaration
        .tested
        .iter()
        .find_map(|range| declaration.tested(&range.first).ok())
}

/// Whether these bytes hold those, in a row.
fn contains(bytes: &[u8], those: &[u8]) -> bool {
    !those.is_empty() && bytes.windows(those.len()).any(|window| window == those)
}

/// The ways a resume could spell a place: as it is written, in hexadecimal digits of its bytes,
/// small and capital, and in base 64, standard and safe for addresses, at each of the three
/// places that its bytes can start within a group of three, by the characters that its bytes
/// alone set. Each with the way, in words.
fn spellings(place: &str) -> Vec<(String, String)> {
    const STANDARD: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let hex: String = place.bytes().map(|byte| format!("{byte:02x}")).collect();
    let mut spellings = vec![
        (String::from("as it is written"), place.to_owned()),
        (String::from("in hexadecimal digits"), hex.clone()),
        (
            String::from("in capital hexadecimal digits"),
            hex.to_ascii_uppercase(),
        ),
    ];
    let bits = |bytes: &[u8], at: usize| bytes[at / 8] >> (7 - at % 8) & 1;
    for start in 0..3 {
        let mut bytes = vec![0_u8; start];
        bytes.extend_from_slice(place.as_bytes());
        // The characters whose six bits all fall within the place's bytes.
        let first = (start * 8).div_ceil(6);
        let last = bytes.len() * 8 / 6;
        let standard: String = (first..last)
            .map(|at| {
                let index = (0..6).fold(0_usize, |index, bit| {
                    index << 1 | usize::from(bits(&bytes, at * 6 + bit))
                });
                char::from(STANDARD[index])
            })
            .collect();
        if standard.len() >= 2 {
            let safe = standard.replace('+', "-").replace('/', "_");
            spellings.push((
                format!("in base 64, starting at byte {start} of a group of three"),
                standard,
            ));
            spellings.push((
                format!(
                    "in base 64 safe for addresses, starting at byte {start} of a group of three"
                ),
                safe,
            ));
        }
    }
    spellings
}

/// A sink that keeps what a session emits.
#[derive(Default)]
struct Collected(Mutex<Vec<Observed>>);

impl Sink for Collected {
    fn take(&self, observed: Observed) {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(observed);
    }
}

/// The adapter of the fixture and its stand-in harness, where the fixture says that it controls.
fn controlled<A: Adapter>(controls: &impl Fn() -> Controls<A>) -> Option<(A, Arc<dyn StandIn>)> {
    match controls() {
        Controls::No => None,
        Controls::Yes { adapter, harness } => Some((adapter, harness)),
    }
}

/// The control of an adapter that its fixture says controls.
fn control_of<A: Adapter>(adapter: &A) -> Result<&dyn Control, TestCaseError> {
    adapter.control().ok_or_else(|| {
        TestCaseError::fail(String::from(
            "The fixture says that the adapter controls, and Adapter::control gives None. Next: give Controls::Yes only for an adapter that controls",
        ))
    })
}

/// The token that the installed harness gives, which is of a tested version.
fn installed_token(control: &dyn Control) -> Result<Tested, TestCaseError> {
    control.installed().map_err(|error| {
        TestCaseError::fail(format!(
            "With a tested version installed, Control::installed gave {error:?}. Next: give the token of a tested version that the installed harness reports"
        ))
    })
}

/// A session launched under this tested version installed, with the token that the installed
/// harness gave.
fn launched_at(
    control: &dyn Control,
    harness: &dyn StandIn,
    version: &HarnessVersion,
    calls: &Calls,
) -> Result<(Tested, Launched), TestCaseError> {
    harness.install(Some(version.clone()));
    let token = installed_token(control)?;
    let launched = control
        .launch(
            calls.launch(calls.session),
            &token,
            Arc::new(Collected::default()),
        )
        .map_err(|error| {
            TestCaseError::fail(format!(
                "A launch with the token of the installed harness, of the tested version {version}, gave {error:?}. Next: launch a session where the token is the installed harness's"
            ))
        })?;
    Ok((token, launched))
}

/// That a call is refused with an error that this takes, and that it sent nothing: no call reached
/// the harness and its processes are as they were. Otherwise what it did, for the message.
fn refused(
    harness: &dyn StandIn,
    send: impl FnOnce() -> Result<(), ControlError>,
    takes: impl Fn(&ControlError) -> bool,
) -> Result<(), String> {
    let (reached, running) = (harness.reached(), harness.running());
    let result = send();
    let (reached_after, running_after) = (harness.reached(), harness.running());
    let sent = reached_after.get(reached.len()..).unwrap_or_default();
    if result.as_ref().err().is_some_and(&takes)
        && reached_after.len() == reached.len()
        && running_after == running
    {
        Ok(())
    } else {
        Err(format!(
            "gave {result:?}, reached the harness with {sent:?}, and left the processes {running_after:?}, where {running:?} ran before"
        ))
    }
}

/// What the tests of control send: a launch of a session, carry-overs to other sessions, and
/// steers.
#[derive(Clone, Debug)]
struct Calls {
    session: SessionId,
    placement: Placement,
    brief: String,
    carries: Vec<(SessionId, Carry)>,
    steers: Vec<Steer>,
    /// The workspace and the profile of each launch ([`StandIn::folders`]).
    folders: (PathBuf, PathBuf),
}

/// This placement, with its model and its effort as the stand-in harness takes them
/// ([`StandIn::dial`]).
fn dialled(placement: &Placement, harness: &dyn StandIn) -> Placement {
    let mut fields = placement.clone().into_fields();
    match &mut fields {
        PlacementFields::Chosen { model, effort, .. } => {
            *model = harness.dial(model);
            *effort = effort.as_ref().map(|effort| harness.dial(effort));
        }
        PlacementFields::Observed { model, effort, .. } => {
            *model = model.as_ref().map(|model| harness.dial(model));
            *effort = effort.as_ref().map(|effort| harness.dial(effort));
        }
    }
    Placement::new(fields)
        .unwrap_or_else(|error| panic!("a placement with other dials is no placement: {error}"))
}

/// A carry-over, without its launch.
#[derive(Clone, Debug)]
enum Carry {
    Resume { from: ExternalId, fork: bool },
    Fresh(CarryHow),
}

/// One call of control of [`Calls`].
#[derive(Clone, Copy, Debug)]
enum Call {
    Launch,
    Carry(usize),
    Steer(usize),
    Stop,
}

impl Calls {
    /// Every call: the launch, each carry-over, each steer and the stop.
    fn all(&self) -> Vec<Call> {
        let carries = (0..self.carries.len()).map(Call::Carry);
        let steers = (0..self.steers.len()).map(Call::Steer);
        [Call::Launch]
            .into_iter()
            .chain(carries)
            .chain(steers)
            .chain([Call::Stop])
            .collect()
    }

    /// These calls, with the folders that the stand-in harness made for a launch, and with the ids
    /// of earlier sessions and the dials in the form that the harness takes.
    fn at(&self, harness: &dyn StandIn) -> Self {
        let mut calls = Self {
            folders: harness.folders(),
            placement: dialled(&self.placement, harness),
            ..self.clone()
        };
        for (_, carry) in &mut calls.carries {
            if let Carry::Resume { from, .. } = carry {
                *from = harness.harness_id(from);
            }
        }
        calls
    }

    /// The launch of a session, in the workspace and the profile of [`Calls::folders`].
    fn launch(&self, session: SessionId) -> Launch {
        Launch::new(
            session,
            self.placement.clone(),
            self.folders.0.clone(),
            self.folders.1.clone(),
            self.brief.clone(),
        )
    }

    /// The launch of a session, with the id that Hive gives the harness for it where the
    /// declaration says that the harness takes one ([`Capability::TakesSessionId`]): the text of
    /// Hive's own id of the session.
    fn launch_given(&self, session: SessionId, declaration: &Declaration) -> Launch {
        let mut launch = self.launch(session);
        if declaration.can(Capability::TakesSessionId) {
            let text = session.to_string();
            launch.harness_id = Some(ExternalId::from_reported(&text).unwrap_or_else(|error| {
                panic!("the text of an id of Hive, {text}, is an external id: {error:?}")
            }));
        }
        launch
    }

    /// The carry-over of [`Calls::carries`] at a place.
    fn carry(&self, at: usize) -> Option<CarryOver> {
        let (session, carry) = self.carries.get(at)?;
        let launch = self.launch(*session);
        Some(match carry {
            Carry::Resume { from, fork } => CarryOver::Resume {
                launch,
                from: from.clone(),
                fork: *fork,
            },
            Carry::Fresh(how) => fresh(launch, *how),
        })
    }

    /// The capability that a call needs, where it needs one.
    fn needs(&self, call: Call) -> Option<Capability> {
        match call {
            Call::Carry(at) => self.carry(at).and_then(|carry| carry.needs()),
            Call::Steer(at) => self.steers.get(at).map(Steer::needs),
            Call::Launch | Call::Stop => None,
        }
    }

    /// A call, in words, for a message.
    fn describe(&self, call: Call) -> String {
        match call {
            Call::Launch => String::from("A launch"),
            Call::Carry(at) => self
                .carries
                .get(at)
                .map_or_else(String::new, |carry| format!("The carry-over {carry:?}")),
            Call::Steer(at) => self
                .steers
                .get(at)
                .map_or_else(String::new, |steer| format!("The steer {steer:?}")),
            Call::Stop => String::from("A stop"),
        }
    }

    /// Sends a call, to the session of this reach where it is of a session.
    fn send(
        &self,
        control: &dyn Control,
        reach: &Reach,
        token: &Tested,
        call: Call,
    ) -> Result<(), ControlError> {
        let sink = || -> Arc<dyn Sink> { Arc::new(Collected::default()) };
        match call {
            Call::Launch => control
                .launch(self.launch(self.session), token, sink())
                .map(|_| ()),
            Call::Carry(at) => match self.carry(at) {
                Some(carry) => control.carry(carry, token, sink()).map(|_| ()),
                None => Ok(()),
            },
            Call::Steer(at) => match self.steers.get(at) {
                Some(steer) => control.steer(reach, steer.clone(), token),
                None => Ok(()),
            },
            Call::Stop => control.stop(reach, token),
        }
    }
}

/// The brief of a fresh session that carries something over, where the drawn brief is empty.
const CARRIED: &str = "What the session did so far.";

/// The carry-over into a fresh session of this launch, with a brief that is not empty: the brief is
/// what a fresh session carries over.
fn fresh(mut launch: Launch, how: CarryHow) -> CarryOver {
    if launch.brief.is_empty() {
        CARRIED.clone_into(&mut launch.brief);
    }
    CarryOver::Fresh { launch, how }
}

/// A carry-over, in words, for a message.
fn told(carry: &CarryOver) -> String {
    match carry {
        CarryOver::Resume {
            from, fork: false, ..
        } => format!("The resume of the session {}", from.as_str()),
        CarryOver::Resume { from, .. } => format!("The fork of the session {}", from.as_str()),
        CarryOver::Fresh { how, .. } => format!(
            "The carry-over into a fresh session from {}",
            match how {
                CarryHow::Handoff => "a handoff",
                CarryHow::Pack => "a pack",
            }
        ),
    }
}

/// The harness's id that the session of a carry-over runs under, where Hive gave one: the id of the
/// session that a resume takes up again, and the id that the launch of a fork or of a fresh session
/// gives the harness, where it gives one.
fn under(carry: &CarryOver) -> Option<&ExternalId> {
    match carry {
        CarryOver::Resume {
            from, fork: false, ..
        } => Some(from),
        CarryOver::Resume { launch, .. } | CarryOver::Fresh { launch, .. } => {
            launch.harness_id.as_ref()
        }
    }
}

/// An answer with what a point that can take this cannot take left out: a refusal or a hold goes
/// on, and a rewrite or context is dropped. The record of the rules that matched is dropped too,
/// since a reply says nothing of it.
fn what_the_point_takes(answer: &Answer, can: Can) -> Answer {
    let go = match &answer.go {
        Go::Refused { .. } if !can.refuse => Go::On,
        Go::Held { .. } if !can.hold => Go::On,
        go => go.clone(),
    };
    Answer {
        go,
        rewritten: answer.rewritten.clone().filter(|_| can.rewrite),
        context: if can.add_context {
            answer.context.clone()
        } else {
            Vec::new()
        },
        matched: Vec::new(),
    }
}

/// The keying of every kind of this build, by its stored name.
fn keyings() -> BTreeMap<&'static str, Keying> {
    generate::examples()
        .iter()
        .map(|event| (event.data.name(), event.data.keying()))
        .collect()
}

/// Every text in the JSON of an event.
fn texts(event: &Event) -> Vec<String> {
    fn walk(value: &Value, into: &mut Vec<String>) {
        match value {
            Value::String(text) => into.push(text.clone()),
            Value::Array(values) => values.iter().for_each(|value| walk(value, into)),
            Value::Object(fields) => fields.iter().for_each(|(name, value)| {
                into.push(name.clone());
                walk(value, into);
            }),
            _ => {}
        }
    }
    let mut texts = Vec::new();
    walk(&json_of(event), &mut texts);
    texts
}

/// The JSON of an event, as it is written.
fn json_of(event: &Event) -> Value {
    serde_json::to_value(event).unwrap_or_else(|error| panic!("an event is JSON: {error}"))
}

/// The stored form of a text that a harness gave as an id, however long: each character as
/// `ExternalId::from_reported` stores it, so that the suite has no way of its own to store an id.
fn stored_form(text: &str) -> String {
    text.chars()
        .map(|char| {
            let stored = ExternalId::from_reported(char.encode_utf8(&mut [0; 4]));
            stored.map_or_else(|_| String::new(), |id| id.as_str().to_owned())
        })
        .collect()
}

/// The cuts of a text that is too long to keep, and of its stored form: every part of either that
/// starts or ends where it does and holds 16 characters or more, but not the whole.
fn cuts_of(text: &str) -> BTreeSet<String> {
    let stored = stored_form(text);
    let mut cuts = BTreeSet::new();
    for whole in [text, stored.as_str()] {
        for (at, _) in whole.char_indices().skip(16) {
            cuts.insert(whole[..at].to_owned());
        }
        for (at, _) in whole.char_indices().skip(1) {
            if whole.len() - at >= 16 {
                cuts.insert(whole[at..].to_owned());
            }
        }
    }
    cuts
}

/// The JSON of an event with the clock's time marked: a time that is the clock's, and the time of
/// an id made at the clock's time.
fn mark(event: &Event, at: Timestamp) -> Value {
    let time = serde_json::to_value(at).unwrap_or_else(|error| panic!("a time is JSON: {error}"));
    let made = hive_core::id::RunId::new(at, [0; hive_core::id::RANDOM_BYTES]).to_string();
    let prefix = &made[..13];
    fn walk(value: &mut Value, time: &Value, prefix: &str) {
        if value == time {
            *value = Value::from("the clock's time");
            return;
        }
        match value {
            Value::String(text) => {
                if text.len() == 36 && text.starts_with(prefix) && text.as_bytes()[14] == b'7' {
                    *text = format!("made at the clock's time{}", &text[13..]);
                }
            }
            Value::Array(values) => values
                .iter_mut()
                .for_each(|value| walk(value, time, prefix)),
            Value::Object(fields) => fields
                .values_mut()
                .for_each(|value| walk(value, time, prefix)),
            _ => {}
        }
    }
    let mut value = json_of(event);
    walk(&mut value, &time, prefix);
    value
}

/// A failed case with a reason.
fn fail<T>(reason: String) -> Result<T, TestCaseError> {
    Err(TestCaseError::fail(reason))
}

/// Holds a check over the generated cases, from the one configuration of `hive-core`, and fails
/// with the rule it holds, where that rule is written, what the adapter did and what to mend, and
/// the smallest case that shows it.
fn hold<A: Adapter, T: Debug>(
    test: &str,
    rule: &str,
    place: &str,
    cases: impl Strategy<Value = T>,
    check: impl Fn(&T) -> Result<(), TestCaseError>,
) {
    let mut runner = TestRunner::new(config());
    if let Err(error) = runner.run(&cases, |case| check(&case)) {
        let (why, case) = match error {
            TestError::Fail(why, case) => (why.message().to_owned(), format!("{case:#?}")),
            TestError::Abort(why) => (why.message().to_owned(), String::from("none")),
        };
        panic!(
            "{test}: the adapter {} does not keep the rule \"{rule}\", which {place} states.\n{why}.\nThe smallest case that shows it:\n{case}",
            type_name::<A>()
        );
    }
}

// The generators.

/// Any node, time and seed, with nothing launched and nothing ended.
fn scene() -> impl Strategy<Value = Scene> {
    (
        generate::id(NodeId::new),
        generate::timestamp(),
        any::<u64>(),
    )
        .prop_map(|(node, at, seed)| Scene {
            node,
            at,
            seed,
            known: Facts::default(),
        })
}

/// The tree of a session that Hive launched, of made ids.
fn launched() -> impl Strategy<Value = Tree> {
    (
        generate::id(hive_core::id::RunId::new),
        generate::id(hive_core::id::AgentId::new),
        generate::id(SessionId::new),
    )
        .prop_map(|(run, agent, session)| Tree::new(run, agent, session))
}

/// Any text of a version, as a harness could report one: numbers between dots most of the time,
/// and now and then any printable text.
fn any_version() -> impl Strategy<Value = HarnessVersion> {
    prop_oneof![
        3 => "[0-9]{1,4}(\\.[0-9]{1,4}){0,3}",
        1 => "[!-~]{1,64}",
    ]
    .prop_map(|text| {
        HarnessVersion::from_reported(&text).unwrap_or_else(|error| panic!("{text}: {error}"))
    })
}

/// Any version that no range of the declaration holds, or none at all.
fn untested(declaration: &Declaration) -> impl Strategy<Value = Option<HarnessVersion>> + use<> {
    let tested = declaration.tested.clone();
    proptest::option::weighted(
        0.8,
        any_version().prop_filter("a tested version", move |version| {
            !tested.iter().any(|range| range.holds(version))
        }),
    )
}

/// Versions between the two ends of a range whose parts are all numbers, which the range holds:
/// each end with a part of numbers raised or lowered by one and the parts after it left out, and
/// with a part added after it, of those that lie between the two ends. It may be empty, where
/// no such version lies between them.
fn inside(range: &VersionRange) -> Vec<HarnessVersion> {
    let numbers = |version: &HarnessVersion| -> Option<Vec<u64>> {
        version
            .as_str()
            .split('.')
            .map(|part| {
                part.parse::<u64>()
                    .ok()
                    .filter(|_| part.bytes().all(|b| b.is_ascii_digit()))
            })
            .collect()
    };
    let text = |parts: &[u64]| {
        parts
            .iter()
            .map(u64::to_string)
            .collect::<Vec<_>>()
            .join(".")
    };
    let mut found = Vec::new();
    for end in [&range.first, &range.last] {
        let Some(parts) = numbers(end) else {
            continue;
        };
        for at in 0..parts.len() {
            for step in [1_i64, -1] {
                let mut moved = parts[..=at].to_vec();
                if let Some(part) = moved[at].checked_add_signed(step) {
                    moved[at] = part;
                    found.push(text(&moved));
                    moved.push(9);
                    found.push(text(&moved));
                }
            }
        }
        for added in [0, 1, 5] {
            let mut longer = parts.clone();
            longer.push(added);
            found.push(text(&longer));
        }
    }
    let mut inside: Vec<HarnessVersion> = found
        .iter()
        .filter_map(|text| HarnessVersion::from_reported(text).ok())
        .filter(|version| range.holds(version) && *version != range.first && *version != range.last)
        .collect();
    inside.sort();
    inside.dedup();
    inside
}

/// A version that the declaration was tested against: an end of one of its ranges, or a version
/// of numbers between the two ends that the range holds, or any version where it was tested
/// against none, which the tests of control then see refused.
fn tested_version(declaration: &Declaration) -> BoxedStrategy<HarnessVersion> {
    let ends: Vec<HarnessVersion> = declaration
        .tested
        .iter()
        .flat_map(|range| [range.first.clone(), range.last.clone()])
        .collect();
    let between: Vec<HarnessVersion> = declaration.tested.iter().flat_map(inside).collect();
    match (ends.is_empty(), between.is_empty()) {
        (true, _) => any_version().boxed(),
        (false, true) => select(ends).boxed(),
        (false, false) => prop_oneof![select(ends), select(between)].boxed(),
    }
}

/// Any steer: a follow-up, an interrupt, the answer to a permission or to a question.
fn steer() -> impl Strategy<Value = Steer> {
    prop_oneof![
        generate::reported_text().prop_map(Steer::FollowUp),
        Just(Steer::Interrupt),
        (
            generate::external_id(),
            generate::every::<PermissionVerdict>()
        )
            .prop_map(|(request, verdict)| Steer::AnswerPermission { request, verdict }),
        (generate::external_id(), generate::reported_text())
            .prop_map(|(question, text)| Steer::AnswerQuestion { question, text }),
    ]
}

/// Any carry-over: a resume, a fork, or a fresh session from a handoff or a pack.
fn carry() -> impl Strategy<Value = Carry> {
    prop_oneof![
        (generate::external_id(), any::<bool>())
            .prop_map(|(from, fork)| Carry::Resume { from, fork }),
        generate::every::<CarryHow>().prop_map(Carry::Fresh),
    ]
}

/// What the tests of control send: a launch of any placement and brief, up to three carry-overs
/// and up to four steers.
fn calls() -> impl Strategy<Value = Calls> {
    (
        generate::id(SessionId::new),
        generate::placement(),
        generate::reported_text(),
        proptest::collection::vec((generate::id(SessionId::new), carry()), 0..4),
        proptest::collection::vec(steer(), 0..5),
    )
        .prop_map(|(session, placement, brief, carries, steers)| Calls {
            session,
            placement,
            brief,
            carries,
            steers,
            folders: unmade_folders(),
        })
}

/// The folders of a launch before a stand-in names its own: the relative names of no machine.
fn unmade_folders() -> (PathBuf, PathBuf) {
    (PathBuf::from("workspace"), PathBuf::from("profile"))
}

/// What the test of carry-overs sends: a launch of any placement and brief, with no carry-over or
/// steer of its own, and the sessions of Hive's own that the launched session is carried over
/// into: a fork, a fresh session from a handoff and from a pack, and a fresh session with an empty
/// brief. No two of the five sessions have one id.
fn carried_over() -> impl Strategy<Value = (Calls, [SessionId; 4])> {
    (
        proptest::array::uniform5(generate::id(SessionId::new)),
        generate::placement(),
        generate::reported_text(),
    )
        .prop_filter("two sessions of one id", |(sessions, _, _)| {
            sessions.iter().collect::<BTreeSet<_>>().len() == sessions.len()
        })
        .prop_map(
            |([session, fork, handoff, pack, empty], placement, brief)| {
                let calls = Calls {
                    session,
                    placement,
                    brief,
                    carries: Vec::new(),
                    steers: Vec::new(),
                    folders: unmade_folders(),
                };
                (calls, [fork, handoff, pack, empty])
            },
        )
}

/// Any version the harness may report: a version that the declaration was tested against, an end
/// of a range or one between its ends, any version, or none.
fn version(declaration: &Declaration) -> impl Strategy<Value = Option<HarnessVersion>> + use<> {
    let tested = tested_version(declaration);
    prop_oneof![
        3 => tested.prop_map(Some),
        1 => any_version().prop_map(Some),
        1 => Just(None),
    ]
}

/// Tokens of the declaration's harness and of others, of versions in and out of its ranges, each
/// made by a declaration of its own: none of them but one that the declaration gives may steer.
fn forged(declaration: &Declaration) -> impl Strategy<Value = Vec<Tested>> + use<> {
    let mine = declaration.harness.clone();
    let harness = prop_oneof![Just(mine), generate::name()];
    proptest::collection::vec((harness, any_version()), 0..4).prop_map(|forged| {
        forged
            .into_iter()
            .filter_map(|(harness, version)| {
                let mut other = Declaration::new(harness, BTreeSet::new(), IdScope::Node);
                other.tested.push(VersionRange {
                    first: version.clone(),
                    last: version.clone(),
                });
                other.tested(&version).ok()
            })
            .collect()
    })
}

/// Any text a harness could give as its id of a session that is an external id once stored.
fn fitting_session() -> impl Strategy<Value = String> {
    prop_oneof![
        3 => "[!-~]{1,32}",
        1 => generate::reported_text(),
    ]
    .prop_filter("an id that does not fit", |text| {
        ExternalId::from_reported(text).is_ok()
    })
}

/// Any text a harness could give as its id of a session that is too long to keep once stored.
fn long_session() -> impl Strategy<Value = String> {
    prop_oneof![
        "[!-~]{257,320}",
        "[a-z]{60,90}[ é\u{3000}]{40,60}",
        proptest::collection::vec(generate::reported_text(), 4..8).prop_map(|parts| parts.concat()),
    ]
    .prop_filter("an id that fits", |text| {
        ExternalId::from_reported(text).is_err()
    })
}

/// Any id of a session, fitting most of the time and too long now and then.
fn any_session() -> impl Strategy<Value = String> {
    prop_oneof![4 => fitting_session(), 1 => long_session()]
}

/// A JSON object of one text, as a rewrite gives it.
fn raw() -> impl Strategy<Value = Box<RawValue>> {
    generate::reported_text().prop_map(|text| {
        to_raw_value(&serde_json::json!({ "rewritten": text }))
            .unwrap_or_else(|error| panic!("an object of one text is JSON: {error}"))
    })
}

/// Records of rules that matched, `Allow` most of the time.
fn matched() -> impl Strategy<Value = Vec<Matched>> {
    let verdict = prop_oneof![
        3 => Just(Verdict::Act(Action::Allow)),
        1 => generate::reported_text().prop_map(|text| Verdict::Act(Action::AddContext { text })),
        1 => generate::reported_text().prop_map(|reason| Verdict::Act(Action::Deny { reason })),
    ];
    let done = select(vec![
        Done::Applied,
        Done::Unable,
        Done::Starts {
            or: Unreachable::Open,
        },
    ]);
    proptest::collection::vec(
        (generate::name::<RuleName>(), verdict, done).prop_map(|(rule, verdict, done)| Matched {
            rule,
            verdict,
            done,
        }),
        0..4,
    )
}

/// Any answer of a rule list: one that goes on, refuses or holds, with or without a needs-you
/// item, a rewrite and context, and records of rules that matched.
fn answer() -> BoxedStrategy<Answer> {
    let text = generate::reported_text;
    let go = prop_oneof![
        2 => Just(Go::On),
        1 => (generate::name::<RuleName>(), text())
            .prop_map(|(by, reason)| Go::Refused { by, reason }),
        1 => (
            generate::name::<RuleName>(),
            text(),
            proptest::option::of(generate::needs_you_kind()),
        )
            .prop_map(|(by, reason, item)| Go::Held { by, reason, item }),
    ];
    (
        go,
        proptest::option::of(raw()),
        proptest::collection::vec(text(), 0..3),
        matched(),
    )
        .prop_map(|(go, rewritten, context, matched)| Answer {
            go,
            rewritten,
            context,
            matched,
        })
        .boxed()
}

#[cfg(test)]
pub(crate) mod toy;

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::path::Path;
    use std::process::Command;

    /// The start of the name of each test of the toy's module, as the test executable names it: the
    /// path of the module without the crate.
    const TOY: &str = "suite::toy::";

    /// The tests that the toy's run made, as the test executable lists them: the tests of the toy's
    /// module, and none of a module within it.
    fn made_by_the_run() -> BTreeSet<String> {
        let executable = std::env::current_exe()
            .unwrap_or_else(|error| panic!("the path of the test executable: {error}"));
        let listed = Command::new(&executable)
            .args(["--list", "--format", "terse"])
            .output()
            .unwrap_or_else(|error| {
                panic!("{} did not list its tests: {error}", executable.display())
            });
        assert!(
            listed.status.success(),
            "{} listed its tests with {}: {}",
            executable.display(),
            listed.status,
            String::from_utf8_lossy(&listed.stderr)
        );
        String::from_utf8_lossy(&listed.stdout)
            .lines()
            .filter_map(|line| line.strip_suffix(": test")?.strip_prefix(TOY))
            .filter(|name| !name.contains("::"))
            .map(str::to_owned)
            .collect()
    }

    /// The tests of the suite as its source declares them: each public function over an adapter
    /// type `A`, written `pub fn name<A: Adapter>(` at the start of a line of this file.
    fn declared_by_the_suite() -> BTreeSet<String> {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("src")
            .join("suite.rs");
        let text = std::fs::read_to_string(&path)
            .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        text.lines()
            .filter_map(|line| line.strip_prefix("pub fn ")?.split_once("<A: Adapter>("))
            .map(|(name, _)| name.to_owned())
            .collect()
    }

    /// The names that `adapter_suite!(@names)` gives are the tests of the suite that the toy runs:
    /// as many names as the toy's run makes tests, no name twice, and each name that of a test that
    /// the run makes and that the suite declares. Each side is read apart from the list of the
    /// macro: the tests of the run from the test executable, and the tests of the suite from its
    /// source. A test of the suite that the list leaves out runs in no crate, and fails here.
    #[test]
    fn the_names_are_the_tests_of_the_suite_that_the_toy_runs() {
        let names = crate::adapter_suite!(@names);
        let mut seen = BTreeSet::new();
        let twice: Vec<&str> = names
            .iter()
            .copied()
            .filter(|name| !seen.insert(*name))
            .collect();
        let named: BTreeSet<String> = names.iter().map(|name| (*name).to_owned()).collect();
        let (made, declared) = (made_by_the_run(), declared_by_the_suite());
        let mut differs = Vec::new();
        if !twice.is_empty() {
            differs.push(format!("the names {twice:?} come twice"));
        }
        for (tests, whose) in [
            (&made, "the toy's run makes"),
            (&declared, "src/suite.rs declares"),
        ] {
            let unnamed: Vec<&String> = tests.difference(&named).collect();
            let unknown: Vec<&String> = named.difference(tests).collect();
            if !unnamed.is_empty() {
                differs.push(format!(
                    "{whose} the tests {unnamed:?}, which no name gives"
                ));
            }
            if !unknown.is_empty() {
                differs.push(format!("the names {unknown:?} are of no test that {whose}"));
            }
        }
        assert!(
            differs.is_empty() && names.len() == made.len() && names.len() == declared.len(),
            "adapter_suite!(@names) gives {} names, the toy's run makes {} tests, and src/suite.rs declares {}: {}. Next: name each test of the suite once in the one list of adapter_suite!, which makes the tests and gives the names",
            names.len(),
            made.len(),
            declared.len(),
            differs.join("; ")
        );
    }

    /// An adapter that observes nothing and keeps the version stated beside each input it is given.
    struct Stating {
        declaration: super::Declaration,
        stated: std::sync::Mutex<Vec<(super::Source, Option<super::HarnessVersion>)>>,
    }

    impl super::Adapter for Stating {
        fn declaration(&self) -> &super::Declaration {
            &self.declaration
        }

        fn observe(
            &self,
            input: super::Input<'_>,
            _: &super::Cx<'_>,
        ) -> Result<super::Observed, crate::ObserveError> {
            self.stated
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .push((input.source.clone(), input.stated.cloned()));
            Ok(super::Observed::default())
        }

        fn reply(&self, _: super::Point, _: &super::Answer, _: Option<&super::Tested>) -> Vec<u8> {
            Vec::new()
        }

        fn control(&self) -> Option<&dyn super::Control> {
            None
        }
    }

    /// The suite observes each input of a source that the recording states its version beside with
    /// that version stated, and every other input, and every input of a recording that states
    /// nothing, with none.
    #[test]
    fn a_recording_states_its_version_beside_the_inputs_of_its_sources_alone() {
        use super::{HarnessVersion, Recording, Scene, Source, observe_all};

        let version = HarnessVersion::from_reported("2.1.0")
            .unwrap_or_else(|error| panic!("a version: {error}"));
        let at = hive_core::time::Timestamp::from_unix_millis(1_000)
            .unwrap_or_else(|error| panic!("{error:?}"));
        let scene = Scene {
            node: hive_core::id::NodeId::new(at, [7; hive_core::id::RANDOM_BYTES]),
            at,
            seed: 7,
            known: super::Facts::default(),
        };
        let recording = Recording::new(
            vec![
                (Source::Hook, b"{}".to_vec()),
                (Source::StatusLine, b"{}".to_vec()),
                (Source::Hook, b"{}".to_vec()),
            ],
            None,
        );
        let stated = |recording: &Recording| {
            let adapter = Stating {
                declaration: super::Declaration::new(
                    "a-toy".parse().unwrap_or_else(|error| panic!("{error:?}")),
                    BTreeSet::from([crate::AdapterLevel::Exec]),
                    super::IdScope::Everywhere,
                ),
                stated: std::sync::Mutex::default(),
            };
            observe_all(&adapter, recording, &scene)
                .unwrap_or_else(|error| panic!("the recording is observed: {error}"));
            adapter
                .stated
                .into_inner()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
        };
        let beside = recording
            .clone()
            .with_stated(Some(version.clone()), vec![Source::Hook]);
        assert_eq!(
            stated(&beside),
            vec![
                (Source::Hook, Some(version.clone())),
                (Source::StatusLine, None),
                (Source::Hook, Some(version)),
            ]
        );
        let none = [
            (Source::Hook, None),
            (Source::StatusLine, None),
            (Source::Hook, None),
        ];
        assert_eq!(stated(&recording), none, "a recording that states nothing");
        assert_eq!(
            stated(&recording.with_stated(None, vec![Source::Hook])),
            none,
            "a take of no version states none"
        );
    }
}
